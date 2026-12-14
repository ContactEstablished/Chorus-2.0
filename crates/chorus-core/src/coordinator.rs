//! P19 (D143): coordinator first. The pure part: a session's role, the assignment state machine and
//! its limits, the coordinator's tools (their descriptions, parsing and validation), the report and
//! summary texts, progress arithmetic and the standing instructions. `src-tauri` stores assignments,
//! serves the tools on the session's MCP route and starts the workers.
//!
//! The wording follows the C0 spike (`_docs/spikes/P19.md`): `finish_turn`'s description says it
//! ends the turn, a refusal spells out each of the user's choices, reports carry the worker's
//! evidence, and worker instructions name TaskCreate and TaskUpdate.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

/// Attempts an assignment gets before it goes to the user (Matthew, 2026-12-12).
pub const ATTEMPTS: u32 = 5;
/// Agents working at once for one coordinator, by default (Q4).
pub const MAX_WORKING: u32 = 3;

pub const MAX_SUMMARY: usize = 120;
pub const MAX_BRIEF: usize = 16_000;
pub const MAX_REASONS: usize = 8_000;
pub const MAX_MESSAGE: usize = 8_000;
pub const MAX_HEADLINE: usize = 1_200;
pub const MAX_DETAILS: usize = 24_000;
pub const MAX_NOTE: usize = 2_000;
/// A coordinator's built-in tools (`--tools`): reading only (Q1, delegate only).
pub const COORDINATOR_BUILTIN_TOOLS: &str = "Read,Grep,Glob";

/// What a session is (P19). Every session before P19 is `Direct`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum SessionRole {
    Direct,
    Coordinator,
    Worker,
}

impl SessionRole {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionRole::Direct => "direct",
            SessionRole::Coordinator => "coordinator",
            SessionRole::Worker => "worker",
        }
    }
    pub fn parse(s: &str) -> Option<SessionRole> {
        match s {
            "direct" => Some(SessionRole::Direct),
            "coordinator" => Some(SessionRole::Coordinator),
            "worker" => Some(SessionRole::Worker),
            _ => None,
        }
    }
}

/// Where an assignment is (HANDOFF-P19 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// Waiting for the user's Start.
    Proposed,
    /// An agent is on it.
    Working,
    /// The agent's turn ended; its report went to the coordinator.
    Reported,
    /// The coordinator is checking it.
    Verifying,
    Accepted,
    /// Out of attempts: the user chooses Continue, Stop or I'll take it.
    NeedsYou,
    /// Stopped by the user or the coordinator, or dismissed before it started.
    Stopped,
    /// The user took it over: its agent became a direct session.
    TakenOver,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Proposed => "proposed",
            State::Working => "working",
            State::Reported => "reported",
            State::Verifying => "verifying",
            State::Accepted => "accepted",
            State::NeedsYou => "needs-you",
            State::Stopped => "stopped",
            State::TakenOver => "taken-over",
        }
    }
    pub fn parse(s: &str) -> Option<State> {
        [
            State::Proposed,
            State::Working,
            State::Reported,
            State::Verifying,
            State::Accepted,
            State::NeedsYou,
            State::Stopped,
            State::TakenOver,
        ]
        .into_iter()
        .find(|x| x.as_str() == s)
    }
    /// Finished one way or another: nothing more happens without the user.
    pub fn is_closed(self) -> bool {
        matches!(self, State::Accepted | State::Stopped | State::TakenOver)
    }
    /// An agent is (or should be) running for it.
    pub fn is_active(self) -> bool {
        matches!(self, State::Working)
    }
}

/// The part of an assignment the state machine needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub state: State,
    /// 1-based.
    pub attempt: u32,
    /// Attempts allowed so far: `ATTEMPTS`, raised by each Continue.
    pub allowed: u32,
}

/// Everything that moves an assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The user pressed Start (or ask-first is off).
    Start,
    /// The agent's turn ended and it isn't waiting on the user.
    Report,
    BeginReview,
    Accept,
    Rework,
    /// The user chose Continue at Needs you.
    Continue,
    Stop,
    TakeOver,
}

/// Why a move was refused, worded for the coordinator (or the user).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

/// The text a coordinator gets when it runs out of attempts. It spells out each choice, because in
/// the spike the coordinator otherwise described Stop wrongly.
pub fn attempts_refusal(id: &str, used: u32) -> String {
    format!(
        "Refused: {id} has used {used} of {used} attempts, so it now waits for the user. Don't retry it or work around this. \
Tell the user what is still wrong and that they can choose: Continue (the same assignment gets {ATTEMPTS} more attempts), \
Stop (the assignment ends and its work is not used), or I'll take it (its agent becomes the user's own session, to finish by hand)."
    )
}

/// The next state, or why not. `id` is only for the wording.
pub fn apply(p: Progress, e: Event, id: &str) -> Result<Progress, Refusal> {
    use State::*;
    use Event as E;
    let refuse = |what: &str| Err(Refusal(format!("{id} is {}: it can't be {what} now.", p.state.as_str())));
    match (p.state, e) {
        (Proposed, E::Start) => Ok(Progress { state: Working, ..p }),
        (Proposed, E::Stop) => Ok(Progress { state: Stopped, ..p }),
        (Working, E::Report) => Ok(Progress { state: Reported, ..p }),
        (Reported | Working, E::BeginReview) => Ok(Progress { state: Verifying, ..p }),
        (Reported | Verifying, E::Accept) => Ok(Progress { state: Accepted, ..p }),
        (Reported | Verifying, E::Rework) => {
            if p.attempt >= p.allowed {
                Ok(Progress { state: NeedsYou, ..p })
            } else {
                Ok(Progress { state: Working, attempt: p.attempt + 1, ..p })
            }
        }
        (NeedsYou, E::Continue) => Ok(Progress { state: Working, attempt: p.attempt + 1, allowed: p.allowed + ATTEMPTS }),
        (NeedsYou | Working | Reported | Verifying, E::TakeOver) => Ok(Progress { state: TakenOver, ..p }),
        (s, E::Stop) if !s.is_closed() => Ok(Progress { state: Stopped, ..p }),
        (_, E::Start) => refuse("started"),
        (_, E::Report) => refuse("reported"),
        (_, E::BeginReview) => refuse("reviewed"),
        (_, E::Accept) => refuse("accepted"),
        (_, E::Rework) => refuse("sent back"),
        (_, E::Continue) => refuse("continued"),
        (_, E::Stop) => refuse("stopped"),
        (_, E::TakeOver) => refuse("taken over"),
    }
}

/// Whether another agent may start: the coordinator's working agents against its limit.
pub fn can_start(working: u32, max_working: u32) -> Result<(), Refusal> {
    if working >= max_working {
        Err(Refusal(format!(
            "{working} agents are already working, the most this coordinator may run at once ({max_working}). It starts when one finishes."
        )))
    } else {
        Ok(())
    }
}

// ---- The tools ----

pub const TOOL_PROPOSE: &str = "propose";
pub const TOOL_STATUS: &str = "status";
pub const TOOL_READ_REPORT: &str = "read_report";
pub const TOOL_RUN_CHECKS: &str = "run_checks";
pub const TOOL_BEGIN_REVIEW: &str = "begin_review";
pub const TOOL_ACCEPT: &str = "accept";
pub const TOOL_REWORK: &str = "rework";
pub const TOOL_MESSAGE: &str = "message";
pub const TOOL_STOP: &str = "stop";
pub const TOOL_FINISH_TURN: &str = "finish_turn";

/// The coordinator's tools as Claude Code names them, for `--allowedTools`.
pub fn claude_tool_names() -> Vec<String> {
    [
        TOOL_PROPOSE,
        TOOL_STATUS,
        TOOL_READ_REPORT,
        TOOL_RUN_CHECKS,
        TOOL_BEGIN_REVIEW,
        TOOL_ACCEPT,
        TOOL_REWORK,
        TOOL_MESSAGE,
        TOOL_STOP,
        TOOL_FINISH_TURN,
    ]
    .iter()
    .map(|t| format!("mcp__chorus__{t}"))
    .collect()
}

fn id_schema() -> Value {
    json!({"type": "string", "description": "The assignment's id, such as A1."})
}

/// The coordinator's tools, as `tools/list` describes them.
pub fn tool_list() -> Value {
    json!([
        {
            "name": TOOL_PROPOSE,
            "description": "Hand a piece of work to a new agent. Creates an assignment that waits for the user's Start (they may start several at once). Use one per independent piece; keep work that touches the same files in one assignment, because each agent works in its own worktree. The agent sees only the brief.",
            "inputSchema": {"type": "object", "properties": {
                "summary": {"type": "string", "description": "One line for the board, under 120 characters."},
                "brief": {"type": "string", "description": "Everything the agent needs: the goal, the files, the constraints, and how to check the work."}
            }, "required": ["summary", "brief"]}
        },
        {
            "name": TOOL_STATUS,
            "description": "Every assignment of this session: id, summary, state, attempt, the agent's progress and the latest report's first line.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": TOOL_READ_REPORT,
            "description": "An assignment's latest report: the agent's final message, its checklist, the commands it ran and the files it changed.",
            "inputSchema": {"type": "object", "properties": {"id": id_schema()}, "required": ["id"]}
        },
        {
            "name": TOOL_RUN_CHECKS,
            "description": "Run the project's checks in the assignment's worktree. Returns pass or fail with the end of the output. Takes up to a few minutes.",
            "inputSchema": {"type": "object", "properties": {"id": id_schema()}, "required": ["id"]}
        },
        {
            "name": TOOL_BEGIN_REVIEW,
            "description": "Mark an assignment as being verified, so the user sees it. read_report and run_checks do this for you.",
            "inputSchema": {"type": "object", "properties": {"id": id_schema()}, "required": ["id"]}
        },
        {
            "name": TOOL_ACCEPT,
            "description": "Accept an assignment's work. Accept when its checks pass and its report covers each point of the brief.",
            "inputSchema": {"type": "object", "properties": {"id": id_schema(), "note": {"type": "string", "description": "Why it's accepted, in a sentence."}}, "required": ["id"]}
        },
        {
            "name": TOOL_REWORK,
            "description": "Send an assignment back for another attempt with specific reasons. It goes to the same agent, or to a new one with the brief and your reasons when new_agent is true. After 5 attempts this is refused and the user decides.",
            "inputSchema": {"type": "object", "properties": {
                "id": id_schema(),
                "reasons": {"type": "string", "description": "What is wrong and what to change, point by point."},
                "new_agent": {"type": "boolean", "description": "Start a fresh agent instead of telling the current one."}
            }, "required": ["id", "reasons"]}
        },
        {
            "name": TOOL_MESSAGE,
            "description": "Send a working agent an instruction. It's delivered at its next pause.",
            "inputSchema": {"type": "object", "properties": {"id": id_schema(), "text": {"type": "string"}}, "required": ["id", "text"]}
        },
        {
            "name": TOOL_STOP,
            "description": "Stop an assignment and its agent. Its work is not used.",
            "inputSchema": {"type": "object", "properties": {"id": id_schema(), "reason": {"type": "string"}}, "required": ["id"]}
        },
        {
            "name": TOOL_FINISH_TURN,
            "description": "End your turn with the user's summary: the headline first (2 to 4 short bullet points of outcomes), then the details. Call it once, as the last thing you do in every turn.",
            "inputSchema": {"type": "object", "properties": {
                "headline": {"type": "string", "description": "2 to 4 short bullet points, each starting with \"- \"."},
                "details": {"type": "string", "description": "The full account, in Markdown."}
            }, "required": ["headline"]}
        }
    ])
}

/// A parsed, validated tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Propose { summary: String, brief: String },
    Status,
    ReadReport { id: String },
    RunChecks { id: String },
    BeginReview { id: String },
    Accept { id: String, note: String },
    Rework { id: String, reasons: String, new_agent: bool },
    Message { id: String, text: String },
    Stop { id: String, reason: String },
    FinishTurn { headline: String, details: String },
}

fn text(args: &Value, key: &str, max: usize, required: bool) -> Result<String, String> {
    let v = args.get(key).and_then(Value::as_str).unwrap_or("").trim();
    if required && v.is_empty() {
        return Err(format!("{key} is required."));
    }
    if v.chars().count() > max {
        return Err(format!("{key} is too long: keep it under {max} characters."));
    }
    Ok(v.to_owned())
}

/// An assignment id as the coordinator writes it: `A` and a number ("a3" and " A3 " are accepted).
pub fn parse_id(s: &str) -> Option<u32> {
    let t = s.trim();
    let n = t.strip_prefix('A').or_else(|| t.strip_prefix('a'))?;
    n.parse::<u32>().ok().filter(|n| *n > 0)
}

pub fn label(n: u32) -> String {
    format!("A{n}")
}

fn id(args: &Value) -> Result<String, String> {
    let raw = args.get("id").and_then(Value::as_str).unwrap_or("");
    parse_id(raw).map(label).ok_or_else(|| format!("\"{raw}\" isn't an assignment id. Ids look like A1; status lists them."))
}

pub fn parse_call(name: &str, args: &Value) -> Result<Call, String> {
    Ok(match name {
        TOOL_PROPOSE => {
            let summary = text(args, "summary", MAX_SUMMARY, true)?;
            if summary.contains('\n') {
                return Err("summary must be one line.".into());
            }
            Call::Propose { summary, brief: text(args, "brief", MAX_BRIEF, true)? }
        }
        TOOL_STATUS => Call::Status,
        TOOL_READ_REPORT => Call::ReadReport { id: id(args)? },
        TOOL_RUN_CHECKS => Call::RunChecks { id: id(args)? },
        TOOL_BEGIN_REVIEW => Call::BeginReview { id: id(args)? },
        TOOL_ACCEPT => Call::Accept { id: id(args)?, note: text(args, "note", MAX_NOTE, false)? },
        TOOL_REWORK => Call::Rework {
            id: id(args)?,
            reasons: text(args, "reasons", MAX_REASONS, true)?,
            new_agent: args.get("new_agent").and_then(Value::as_bool).unwrap_or(false),
        },
        TOOL_MESSAGE => Call::Message { id: id(args)?, text: text(args, "text", MAX_MESSAGE, true)? },
        TOOL_STOP => Call::Stop { id: id(args)?, reason: text(args, "reason", MAX_NOTE, false)? },
        TOOL_FINISH_TURN => Call::FinishTurn { headline: text(args, "headline", MAX_HEADLINE, true)?, details: text(args, "details", MAX_DETAILS, false)? },
        other => return Err(format!("There is no tool called {other}.")),
    })
}

// ---- The Stop hook ----

/// What Chorus answers a coordinator's Stop hook: block once when the turn hasn't called
/// `finish_turn` (the C0 spike: Claude Code honours it and lets the second stop through, with
/// `stop_hook_active`). `None` lets the turn end.
pub fn stop_reply(payload: &Value, summarised_this_turn: bool) -> Option<Value> {
    if payload.get("hook_event_name").and_then(Value::as_str) != Some("Stop") {
        return None;
    }
    if summarised_this_turn || payload.get("stop_hook_active").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    Some(json!({
        "decision": "block",
        "reason": "Call finish_turn with the user's summary (the headline first, then the details) before ending your turn."
    }))
}

// ---- Reports and messages ----

/// One step of an agent's checklist, as `progress.rs` reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub text: String,
    pub done: bool,
}

/// What Chorus knows when a worker's turn ends.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub final_message: String,
    pub checklist: Vec<Step>,
    /// Commands the agent ran, with how they ended, newest last.
    pub commands: Vec<String>,
    /// `git diff --stat`-like lines.
    pub files: Vec<String>,
}

/// The report as `read_report` returns it.
pub fn report_text(id: &str, attempt: u32, r: &Report) -> String {
    let mut out = format!("Report for {id}, attempt {attempt}.\n\n## The agent's final message\n");
    out.push_str(if r.final_message.trim().is_empty() { "(none)" } else { r.final_message.trim() });
    out.push_str("\n\n## Its checklist\n");
    if r.checklist.is_empty() {
        out.push_str("(it kept none)\n");
    }
    for s in &r.checklist {
        out.push_str(&format!("- [{}] {}\n", if s.done { "x" } else { " " }, s.text));
    }
    out.push_str("\n## Commands it ran\n");
    if r.commands.is_empty() {
        out.push_str("(none recorded)\n");
    }
    for c in &r.commands {
        out.push_str(&format!("- {c}\n"));
    }
    out.push_str("\n## Files changed\n");
    if r.files.is_empty() {
        out.push_str("(none)\n");
    }
    for f in &r.files {
        out.push_str(&format!("- {f}\n"));
    }
    out
}

/// A report as the Friendly view reads it: the agent's final message shaped into a headline and its
/// headed parts (Handled, Misses, Also noted, Unverified), then what Chorus itself recorded (the
/// commands it ran and the files it changed). A final message with no headings still shows whole.
pub fn shaped_report(r: &Report) -> crate::subagents::Shaped {
    use crate::subagents::{Section, shape};
    let mut s = shape(&r.final_message);
    let list = |items: &[String]| items.iter().map(|i| format!("- {i}")).collect::<Vec<_>>().join("\n");
    if !r.files.is_empty() {
        s.sections.push(Section { title: "Files changed".into(), body: list(&r.files) });
    }
    if !r.commands.is_empty() {
        s.sections.push(Section { title: "Commands it ran".into(), body: list(&r.commands) });
    }
    s
}

/// The queued message that tells the coordinator a report has arrived.
pub fn report_arrived(id: &str, summary: &str, attempt: u32) -> String {
    format!("[Chorus] {id} ({summary}), attempt {attempt}: the agent's turn ended and its report is ready. Verify it with read_report and run_checks, then accept it or send it back.")
}

/// The queued message for an agent that stopped to ask the user something.
pub fn waiting_on_user(id: &str, summary: &str) -> String {
    format!("[Chorus] {id} ({summary}) is waiting on the user (a question or an approval). It isn't finished; nothing to verify yet.")
}

/// The first prompt of a worker on a rework: its brief, the reasons, and which attempt it is.
pub fn rework_prompt(brief: &str, reasons: &str, attempt: u32, allowed: u32, fresh: bool) -> String {
    if fresh {
        format!("{brief}\n\n---\nAn earlier agent's attempt was sent back. This is attempt {attempt} of {allowed}. The coordinator's reasons:\n\n{reasons}")
    } else {
        format!("Your work was sent back by the coordinator. This is attempt {attempt} of {allowed}. Its reasons:\n\n{reasons}\n\nFix these, keep your checklist up to date, and report again.")
    }
}

// ---- Progress ----

/// "4 of 7 steps", or None when the agent keeps no checklist ("No plan yet", never a guess).
pub fn steps(checklist: &[Step]) -> Option<(u32, u32)> {
    if checklist.is_empty() {
        return None;
    }
    let done = checklist.iter().filter(|s| s.done).count() as u32;
    Some((done, checklist.len() as u32))
}

/// The board header's overall figure: done and total steps across the assignments, with accepted ones
/// counted whole, and how many open assignments have no plan (they're left out, and said so).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Overall {
    pub done: u32,
    pub total: u32,
    pub without_plan: u32,
}

pub fn overall<'a>(items: impl IntoIterator<Item = (State, &'a [Step])>) -> Overall {
    let mut o = Overall::default();
    for (state, list) in items {
        if matches!(state, State::Stopped | State::TakenOver | State::Proposed) {
            continue;
        }
        match steps(list) {
            Some((d, t)) => {
                o.total += t;
                o.done += if state == State::Accepted { t } else { d };
            }
            None if state == State::Accepted => {
                o.total += 1;
                o.done += 1;
            }
            None => o.without_plan += 1,
        }
    }
    o
}

// ---- Standing instructions ----

/// Appended to a coordinator's system prompt.
pub const COORDINATOR_INSTRUCTIONS: &str = "You are the coordinator of this Chorus session. You don't do hands-on work: you have no edit or shell tools, so don't try to work around that. Agents you start do the work, each in its own git worktree, and report back to you.

- Answer questions yourself when answering only needs reading (Read, Grep, Glob). Anything that changes files goes to an agent.
- Split the work into independent pieces and call `propose` once per piece, with a one-line summary and a self-contained brief: the agent sees only the brief. Keep work that touches the same files in one assignment. Proposals wait for the user's Start.
- In each brief, say how the agent should check its work (the tests or commands to run).
- When a report arrives, verify it: `read_report`, then `run_checks`. Accept when the checks pass and the report covers each point of the brief. Otherwise `rework` with specific, numbered reasons. Don't reject work only because the report is brief: check the files and the checks.
- If a tool refuses (an attempt limit, the number of agents at once), don't retry or work around it. Tell the user what happened and what they can choose, in the tool's words.
- End every turn by calling `finish_turn`: the headline is 2 to 4 short bullet points of outcomes, then the details.";

/// Appended to a worker's system prompt. The checklist wording is explicit because, in the spike, a
/// vaguer request got no checklist.
pub const WORKER_INSTRUCTIONS: &str = "You are an agent started by a Chorus coordinator. Do the assignment in the brief, in this worktree only.

- Your first action must be to write your plan as a checklist: call TaskCreate once per step (3 to 8 steps), even for small work. As you work, call TaskUpdate to mark each step in_progress when you start it and completed when it's done. The user sees your progress only through this checklist.
- Run the checks the brief names (tests, lint, build) before you finish.
- When you finish, reply with a report in exactly this shape: one or two sentences first saying what you found or changed (not where you saved anything), then these headed parts, each a short bullet list:

## Handled
What you did or checked, with the results of the commands you ran.
## Misses
What you did not do or could not finish, and any problem you found. Write \"None\" if there is nothing.
## Also noted
Anything useful you saw that was outside the brief.
## Unverified
Anything you believe but did not check yourself.";

#[cfg(test)]
mod tests {
    use super::*;

    fn p(state: State, attempt: u32) -> Progress {
        Progress { state, attempt, allowed: ATTEMPTS }
    }

    #[test]
    fn roles_and_states_round_trip() {
        for r in [SessionRole::Direct, SessionRole::Coordinator, SessionRole::Worker] {
            assert_eq!(SessionRole::parse(r.as_str()), Some(r));
        }
        for s in [State::Proposed, State::Working, State::Reported, State::Verifying, State::Accepted, State::NeedsYou, State::Stopped, State::TakenOver] {
            assert_eq!(State::parse(s.as_str()), Some(s));
        }
        assert_eq!(State::parse("done"), None);
    }

    #[test]
    fn the_happy_path() {
        let mut x = p(State::Proposed, 1);
        for (e, want) in [(Event::Start, State::Working), (Event::Report, State::Reported), (Event::BeginReview, State::Verifying), (Event::Accept, State::Accepted)] {
            x = apply(x, e, "A1").unwrap();
            assert_eq!(x.state, want);
        }
        assert_eq!(x.attempt, 1);
    }

    #[test]
    fn rework_counts_attempts_and_goes_to_the_user_after_five() {
        let mut x = p(State::Reported, 1);
        for n in 2..=ATTEMPTS {
            x = apply(x, Event::Rework, "A1").unwrap();
            assert_eq!((x.state, x.attempt), (State::Working, n));
            x = apply(x, Event::Report, "A1").unwrap();
        }
        x = apply(x, Event::Rework, "A1").unwrap();
        assert_eq!((x.state, x.attempt), (State::NeedsYou, ATTEMPTS));
        // Continue: five more.
        x = apply(x, Event::Continue, "A1").unwrap();
        assert_eq!((x.state, x.attempt, x.allowed), (State::Working, ATTEMPTS + 1, 2 * ATTEMPTS));
    }

    #[test]
    fn closed_assignments_refuse_everything_and_say_why() {
        let done = p(State::Accepted, 2);
        for e in [Event::Start, Event::Report, Event::Accept, Event::Rework, Event::Stop, Event::TakeOver, Event::Continue] {
            let r = apply(done, e, "A2").unwrap_err();
            assert!(r.0.starts_with("A2 is accepted"), "{}", r.0);
        }
        assert!(apply(p(State::Proposed, 1), Event::Accept, "A1").is_err(), "nothing to accept before it runs");
        assert_eq!(apply(p(State::Proposed, 1), Event::Stop, "A1").unwrap().state, State::Stopped, "Dismiss");
    }

    #[test]
    fn the_refusal_names_every_choice() {
        let t = attempts_refusal("A3", 5);
        for w in ["A3", "5 of 5", "Continue", "Stop", "I'll take it", "Don't retry"] {
            assert!(t.contains(w), "{w}: {t}");
        }
    }

    #[test]
    fn at_most_three_agents_at_once() {
        assert!(can_start(2, MAX_WORKING).is_ok());
        assert!(can_start(3, MAX_WORKING).unwrap_err().0.contains("(3)"));
    }

    #[test]
    fn calls_are_validated() {
        let ok = parse_call("propose", &json!({"summary": " Add retry ", "brief": "Do it."})).unwrap();
        assert_eq!(ok, Call::Propose { summary: "Add retry".into(), brief: "Do it.".into() });
        assert!(parse_call("propose", &json!({"summary": "a\nb", "brief": "x"})).unwrap_err().contains("one line"));
        assert!(parse_call("propose", &json!({"summary": "x".repeat(121), "brief": "x"})).unwrap_err().contains("120"));
        assert!(parse_call("propose", &json!({"summary": "x"})).unwrap_err().contains("brief is required"));
        assert_eq!(parse_call("accept", &json!({"id": " a7 "})).unwrap(), Call::Accept { id: "A7".into(), note: String::new() });
        assert!(parse_call("accept", &json!({"id": "B1"})).unwrap_err().contains("isn't an assignment id"));
        assert!(parse_call("accept", &json!({"id": "A0"})).is_err());
        assert_eq!(
            parse_call("rework", &json!({"id": "A2", "reasons": "1. fix", "new_agent": true})).unwrap(),
            Call::Rework { id: "A2".into(), reasons: "1. fix".into(), new_agent: true }
        );
        assert!(parse_call("finish_turn", &json!({"details": "x"})).unwrap_err().contains("headline"));
        assert!(parse_call("edit_file", &json!({})).unwrap_err().contains("no tool called edit_file"));
    }

    #[test]
    fn every_tool_is_listed_and_allowed() {
        let listed: Vec<String> = tool_list().as_array().unwrap().iter().map(|t| format!("mcp__chorus__{}", t["name"].as_str().unwrap())).collect();
        assert_eq!(listed, claude_tool_names());
        // The spike: finish_turn's description must say it ends the turn.
        let finish = tool_list().as_array().unwrap().iter().find(|t| t["name"] == TOOL_FINISH_TURN).unwrap().clone();
        assert!(finish["description"].as_str().unwrap().starts_with("End your turn"));
    }

    #[test]
    fn a_report_is_shaped_with_the_evidence_chorus_recorded() {
        let r = Report {
            final_message: "Two checks fail.\n\n## Handled\n- Ran the tests.\n## Misses\n- The lint step.".into(),
            files: vec!["a.rs | 3 +".into()],
            commands: vec!["cargo test".into()],
            ..Report::default()
        };
        let s = shaped_report(&r);
        assert_eq!(s.headline, "Two checks fail.");
        let titles: Vec<&str> = s.sections.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, ["Handled", "Misses", "Files changed", "Commands it ran"]);
    }

    #[test]
    fn a_report_shows_its_evidence_and_admits_what_is_missing() {
        let r = Report {
            final_message: "Added retry.".into(),
            checklist: vec![Step { text: "Retry".into(), done: true }, Step { text: "Tests".into(), done: false }],
            commands: vec!["npm test: 12 passed".into()],
            files: vec!["src/upload/client.ts | 24 ++-".into()],
        };
        let t = report_text("A1", 2, &r);
        for w in ["attempt 2", "Added retry.", "- [x] Retry", "- [ ] Tests", "npm test: 12 passed", "client.ts"] {
            assert!(t.contains(w), "{w}: {t}");
        }
        let empty = report_text("A1", 1, &Report::default());
        assert!(empty.contains("(it kept none)") && empty.contains("(none recorded)"));
    }

    #[test]
    fn progress_is_steps_or_nothing() {
        assert_eq!(steps(&[]), None);
        let list = [Step { text: "a".into(), done: true }, Step { text: "b".into(), done: false }];
        assert_eq!(steps(&list), Some((1, 2)));
        let o = overall([
            (State::Working, &list[..]),
            (State::Accepted, &list[..]),
            (State::Working, &[][..]),
            (State::Accepted, &[][..]),
            (State::Proposed, &list[..]),
            (State::Stopped, &list[..]),
        ]);
        assert_eq!(o, Overall { done: 1 + 2 + 1, total: 2 + 2 + 1, without_plan: 1 });
    }

    #[test]
    fn the_stop_hook_blocks_once_and_only_without_a_summary() {
        let stop = json!({"hook_event_name": "Stop", "stop_hook_active": false});
        assert_eq!(stop_reply(&stop, false).unwrap()["decision"], "block");
        assert!(stop_reply(&stop, true).is_none());
        assert!(stop_reply(&json!({"hook_event_name": "Stop", "stop_hook_active": true}), false).is_none(), "the second stop goes through");
        assert!(stop_reply(&json!({"hook_event_name": "PreToolUse"}), false).is_none());
    }

    #[test]
    fn instructions_carry_the_spike_findings() {
        assert!(WORKER_INSTRUCTIONS.contains("TaskCreate") && WORKER_INSTRUCTIONS.contains("TaskUpdate"));
        assert!(COORDINATOR_INSTRUCTIONS.contains("finish_turn") && COORDINATOR_INSTRUCTIONS.contains("covers each point of the brief"));
        assert!(rework_prompt("Brief.", "1. x", 3, 5, true).starts_with("Brief."));
        assert!(rework_prompt("Brief.", "1. x", 3, 5, false).contains("attempt 3 of 5"));
    }
}
