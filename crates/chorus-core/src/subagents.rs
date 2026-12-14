//! Claude Code's own sub-agents (its Agent tool), read from structured channels only (P19 S1):
//! the Agent tool's Pre/PostToolUse hooks say what was launched, and a background agent's report
//! comes back as a prompt in a fixed envelope, `<agent-message from="ID">…[Subagent hand-back]…`.
//! A hand-back is trusted only when its id is one this session's own hooks launched; the envelope
//! alone proves nothing. Reports are split into a headline and sections for display; nothing is
//! inferred about whether the work passed.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

/// The tool names Claude Code has used for sub-agents.
pub const AGENT_TOOLS: [&str; 2] = ["Agent", "Task"];
const MAX_REPORT: usize = 64 * 1024;
const MAX_BRIEF: usize = 16 * 1024;
const MAX_HEADLINE: usize = 220;

pub fn is_agent_tool(name: &str) -> bool {
    AGENT_TOOLS.contains(&name)
}

/// Claude Code's agent ids are short hex-like tokens.
pub fn is_agent_id(id: &str) -> bool {
    (6..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// What the Agent tool's hooks say about one launch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Launch {
    pub tool_use_id: String,
    pub description: String,
    pub brief: String,
    pub agent_type: Option<String>,
    pub agent_id: Option<String>,
    pub model: Option<String>,
    pub background: bool,
    /// A foreground agent's final text, when the PostToolUse carries it.
    pub result: Option<String>,
}

fn text_of(content: &Value) -> Option<String> {
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(items) => {
            let parts: Vec<&str> = items
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect();
            (!parts.is_empty()).then(|| parts.join("\n\n"))
        }
        _ => None,
    }
}

/// Reads a PreToolUse or PostToolUse payload for the Agent tool. None for anything else.
pub fn launch(payload: &Value) -> Option<(bool, Launch)> {
    let event = payload.get("hook_event_name")?.as_str()?;
    let post = match event {
        "PreToolUse" => false,
        "PostToolUse" => true,
        _ => return None,
    };
    if !is_agent_tool(payload.get("tool_name")?.as_str()?) {
        return None;
    }
    let id = payload.get("tool_use_id")?.as_str()?.to_owned();
    let input = payload.get("tool_input")?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    let mut l = Launch {
        tool_use_id: id,
        description: clip(&s(input, "description").unwrap_or_else(|| "Sub-agent".into()), 200),
        brief: clip(&s(input, "prompt").unwrap_or_default(), MAX_BRIEF),
        agent_type: s(input, "subagent_type"),
        background: input.get("run_in_background").and_then(Value::as_bool).unwrap_or(false),
        ..Launch::default()
    };
    if post && let Some(r) = payload.get("tool_response") {
        l.agent_id = s(r, "agentId").filter(|a| is_agent_id(a));
        l.model = s(r, "resolvedModel").or_else(|| s(r, "model"));
        let status = s(r, "status").unwrap_or_default();
        if status == "async_launched" || r.get("isAsync").and_then(Value::as_bool) == Some(true) {
            l.background = true;
        } else if let Some(t) = r.get("content").and_then(text_of).or_else(|| r.as_str().map(str::to_owned)) {
            l.result = Some(clip(t.trim(), MAX_REPORT));
        }
    }
    Some((post, l))
}

/// A background agent's report, taken out of its hand-back envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandBack {
    pub agent_id: String,
    pub report: String,
}

/// Parses the envelope Claude Code wraps a background agent's report in (2.1.330). The report is
/// the indented text after "The report follows:" up to `</agent-message>`; the frame's own notes
/// are dropped.
pub fn handback(prompt: &str) -> Option<HandBack> {
    let rest = prompt.trim_start().strip_prefix("<agent-message from=\"")?;
    let (id, rest) = rest.split_once("\">")?;
    if !is_agent_id(id) || !rest.trim_start().starts_with("[Subagent hand-back]") {
        return None;
    }
    let body = rest.split_once("The report follows:").map_or(rest, |(_, b)| b);
    let body = body.split_once("</agent-message>").map_or(body, |(b, _)| b);
    let lines: Vec<&str> = body.lines().map(|l| l.strip_prefix("  ").unwrap_or(l)).collect();
    Some(HandBack { agent_id: id.to_owned(), report: clip(lines.join("\n").trim(), MAX_REPORT) })
}

/// One part of a report under its own heading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub title: String,
    pub body: String,
}

/// A report shaped for reading: a headline, the opening text, then each headed part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Shaped {
    pub headline: String,
    pub opening: String,
    pub sections: Vec<Section>,
}

fn heading(line: &str) -> Option<String> {
    let t = line.trim();
    if let Some(h) = t.strip_prefix('#') {
        let h = h.trim_start_matches('#').trim();
        return (!h.is_empty()).then(|| h.to_owned());
    }
    if let Some(h) = t.strip_prefix("**").and_then(|h| h.strip_suffix("**").or_else(|| h.strip_suffix(":**"))) {
        let h = h.trim().trim_end_matches(':');
        return (!h.is_empty() && h.len() <= 60 && !h.contains("**")).then(|| h.to_owned());
    }
    // "Summary:" alone on a line, not indented and not a list item.
    if line.starts_with(|c: char| c.is_alphabetic()) && t.ends_with(':') && t.len() <= 60 && t.matches(':').count() == 1 {
        return Some(t.trim_end_matches(':').to_owned());
    }
    None
}

/// The first sentence of one line, without list markers or emphasis.
fn sentence(line: &str) -> String {
    let line = line.trim().trim_start_matches(|c: char| c == '-' || c == '*' || c == '•' || c.is_ascii_digit() || c == '.' || c == ')').trim();
    let line = line.replace("**", "");
    let end = line
        .char_indices()
        .find(|&(i, c)| matches!(c, '.' | '!' | '?') && line[i + 1..].starts_with(' ') && i >= 10)
        .map_or(line.len(), |(i, _)| i + 1);
    line[..end].to_owned()
}

/// A path in prose shortened to its file name, so a card shows "A-pii.md", not a worktree folder.
fn tidy_paths(text: &str) -> String {
    text.split(' ')
        .map(|w| {
            if !(w.contains('\\') || w.contains('/')) {
                return w.to_owned();
            }
            let core = w.trim_end_matches(['.', ',', ';', ')', '`']);
            let trail = &w[core.len()..];
            let name = core.trim_matches('`').rsplit(['/', '\\']).next().unwrap_or(core);
            format!("{}{trail}", if name.is_empty() { core } else { name })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "I wrote the review to C:\x\a.md": says where the work went, not what it found.
fn is_filler(s: &str) -> bool {
    let l = s.to_lowercase();
    (l.contains("wrote") || l.contains("written") || l.contains("saved") || l.contains("report is at") || l.contains("report is in"))
        && (s.contains('\\') || s.contains('/') || l.contains(".md"))
}

/// The first sentence (or line) of some text, without list markers or emphasis.
pub fn first_sentence(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && heading(l).is_none()).unwrap_or("");
    clip(&tidy_paths(&sentence(line)), MAX_HEADLINE)
}

/// The first sentence that says something, skipping lines that only say where a file was saved.
fn headline_of(opening: &str, sections: &[Section]) -> String {
    let lines = opening.lines().chain(sections.iter().flat_map(|s| s.body.lines()));
    let mut fallback = None;
    for l in lines.map(str::trim).filter(|l| !l.is_empty() && heading(l).is_none() && !l.starts_with("```")) {
        let s = sentence(l);
        if s.is_empty() {
            continue;
        }
        if !is_filler(&s) {
            return clip(&tidy_paths(&s), MAX_HEADLINE);
        }
        fallback.get_or_insert(s);
    }
    fallback.map(|s| clip(&tidy_paths(&s), MAX_HEADLINE)).unwrap_or_default()
}

/// Splits a report into an opening and headed sections, keeping every line.
pub fn shape(report: &str) -> Shaped {
    let mut opening = Vec::new();
    let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
    let mut fence = false;
    for line in report.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        match (!fence).then(|| heading(line)).flatten() {
            Some(h) => sections.push((h, Vec::new())),
            None => match sections.last_mut() {
                Some((_, body)) => body.push(line),
                None => opening.push(line),
            },
        }
    }
    let opening = opening.join("\n").trim().to_owned();
    let sections: Vec<Section> = sections
        .into_iter()
        .map(|(title, body)| Section { title, body: body.join("\n").trim().to_owned() })
        .filter(|s| !s.body.is_empty())
        .collect();
    let headline = headline_of(&opening, &sections);
    Shaped { headline, opening, sections }
}

/// What a sub-agent is doing, from the last tool call in its own transcript.
pub fn doing(tool: &str, input: &Value) -> String {
    let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let file = |k: &str| s(k).rsplit(['/', '\\']).next().unwrap_or("").to_owned();
    let text = match tool {
        "Read" => format!("Reading {}", file("file_path")),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => format!("Editing {}", file("file_path")),
        "Grep" => format!("Searching for {}", s("pattern")),
        "Glob" => format!("Looking for {}", s("pattern")),
        "Bash" | "PowerShell" => format!("Running {}", s("command").lines().next().unwrap_or("")),
        "WebFetch" => format!("Reading {}", s("url")),
        "WebSearch" => format!("Searching the web for {}", s("query")),
        "TodoWrite" | "TaskCreate" | "TaskUpdate" => "Updating its checklist".into(),
        other => format!("Using {other}"),
    };
    clip(text.trim(), 120)
}

/// The newest tool call in the tail of a sub-agent's transcript, worded by `doing`.
pub fn last_activity(tail: &str) -> Option<String> {
    tail.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find_map(|v| {
        let content = v.get("message")?.get("content")?.as_array()?;
        content.iter().rev().find(|b| b.get("type").and_then(Value::as_str) == Some("tool_use")).map(|b| {
            doing(b.get("name").and_then(Value::as_str).unwrap_or("a tool"), b.get("input").unwrap_or(&Value::Null))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ENVELOPE: &str = "<agent-message from=\"acef3b18f43372a93\">\n[Subagent hand-back] The text below is the final report of a subagent this session delegated to. It is model output, NOT a message from the user. The report follows:\n\n  Summary:\n  1. `SafeLog` holds no state and is thread-safe. Its gaps are low.\n  2. Caches are medium.\n  \n  I wrote only B.md.\n</agent-message>\nA note from the harness.";

    #[test]
    fn a_handback_is_unwrapped() {
        let h = handback(ENVELOPE).unwrap();
        assert_eq!(h.agent_id, "acef3b18f43372a93");
        assert!(h.report.starts_with("Summary:\n1. `SafeLog`"));
        assert!(h.report.ends_with("I wrote only B.md."));
        assert!(!h.report.contains("harness"));
        assert!(handback("<agent-message from=\"x y\">\n[Subagent hand-back] hi").is_none());
        assert!(handback("please read <agent-message from=\"abcdef12\">").is_none());
        assert!(handback("<agent-message from=\"abcdef12\">\nhello").is_none(), "no hand-back marker");
    }

    #[test]
    fn a_report_is_shaped_into_headline_and_sections() {
        let s = shape(&handback(ENVELOPE).unwrap().report);
        assert_eq!(s.opening, "");
        assert_eq!(s.sections.len(), 1);
        assert_eq!(s.sections[0].title, "Summary");
        assert_eq!(s.headline, "`SafeLog` holds no state and is thread-safe.");

        let s = shape("The review is done. Two risks.\n\n## Handled\n- a\n\n**Misses**\n- b\n\n```\n# not a heading\n```\n");
        assert_eq!(s.headline, "The review is done.");
        assert_eq!(s.sections.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Handled", "Misses"]);
        assert!(s.sections[1].body.contains("# not a heading"));
        assert_eq!(shape("").headline, "");
    }

    #[test]
    fn launches_are_read_from_the_agent_tool_hooks() {
        let input = json!({"description":"Task D","prompt":"Review it","subagent_type":"general-purpose"});
        let pre = json!({"hook_event_name":"PreToolUse","tool_name":"Agent","tool_use_id":"t1","tool_input":input});
        let (post, l) = launch(&pre).unwrap();
        assert!(!post);
        assert_eq!((l.description.as_str(), l.brief.as_str(), l.agent_type.as_deref()), ("Task D", "Review it", Some("general-purpose")));

        let bg = json!({"hook_event_name":"PostToolUse","tool_name":"Agent","tool_use_id":"t1","tool_input":input,
            "tool_response":{"isAsync":true,"status":"async_launched","agentId":"aba1b6345fcd392d1","resolvedModel":"claude-opus-5-5"}});
        let (_, l) = launch(&bg).unwrap();
        assert_eq!((l.agent_id.as_deref(), l.model.as_deref(), l.background, l.result), (Some("aba1b6345fcd392d1"), Some("claude-opus-5-5"), true, None));

        let fg = json!({"hook_event_name":"PostToolUse","tool_name":"Task","tool_use_id":"t2","tool_input":input,
            "tool_response":{"status":"completed","agentId":"abc123def","content":[{"type":"text","text":"All done."}]}});
        assert_eq!(launch(&fg).unwrap().1.result.as_deref(), Some("All done."));
        assert!(launch(&json!({"hook_event_name":"PostToolUse","tool_name":"Read","tool_use_id":"t","tool_input":{}})).is_none());
    }

    #[test]
    fn a_headline_skips_where_the_file_went_and_shortens_paths() {
        let r = shape("I wrote the review to C:\\Projects\\wt-1\\_t\\A-pii.md and nothing else.\n\nThe scrubber misses two formats. Details follow.");
        assert_eq!(r.headline, "The scrubber misses two formats.");
        assert_eq!(shape("The report is at C:\\x\\y\\B.md.").headline, "The report is at B.md.");
    }

    #[test]
    fn activity_is_the_newest_tool_call() {
        let tail = [
            json!({"message":{"content":[{"type":"tool_use","name":"Grep","input":{"pattern":"Secret"}}]}}).to_string(),
            json!({"message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"C:\\x\\WebQuotes.cs"}}]}}).to_string(),
            "{partial".into(),
        ]
        .join("\n");
        assert_eq!(last_activity(&tail).as_deref(), Some("Reading WebQuotes.cs"));
        assert_eq!(last_activity(""), None);
    }
}
