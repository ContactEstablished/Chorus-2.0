//! P19 (D143): the coordinator's tools, served on its session's MCP route beside `maus_send`
//! (`handoff::updates::serve`), and the moves the user makes on the board. The rules are in
//! `chorus_core::coordinator`; this module checks that the assignment is the caller's, scrubs
//! every text before it is stored or sent, and records each change.

use chorus_core::coordinator::{self as core, Call, Event, Progress, Report, SessionRole, State};
use chorus_core::run_loop::tools::ToolResult;
use chorus_core::scrub::{builtin_patterns, scrub_all};
use serde_json::Value;

use crate::sessions::SessionManager;
use crate::store::coordinator::{self as db, AssignmentRow};

pub mod commands;
pub mod subagents;
pub mod workers;

/// Whether a session is a coordinator, so it is served these tools.
pub fn is_coordinator(m: &SessionManager, session: u32) -> bool {
    matches!(db::role_of(m.store(), session), Ok(Some((SessionRole::Coordinator, _))))
}

/// Text the coordinator wrote, scrubbed of every stored secret before it is kept or sent on.
pub fn scrub(m: &SessionManager, text: &str) -> String {
    let (redact, _) = crate::vault::all_for_scrubbing(m.store());
    String::from_utf8_lossy(&scrub_all(text.as_bytes(), &redact, &builtin_patterns())).into_owned()
}

fn mine(m: &SessionManager, coordinator: u32, id: &str) -> Result<AssignmentRow, String> {
    let n = core::parse_id(id).ok_or_else(|| format!("\"{id}\" isn't an assignment id."))?;
    db::by_number(m.store(), coordinator, n)?.ok_or_else(|| format!("This session has no assignment {id}. status lists them."))
}

/// Applies an event to an assignment and records it. Refusals come back worded for the caller.
pub fn move_to(m: &SessionManager, a: &AssignmentRow, e: Event, kind: &str, detail: Option<&str>) -> Result<Progress, String> {
    let from = a.progress();
    let to = core::apply(from, e, &a.label).map_err(|r| r.0)?;
    if !db::transition(m.store(), a.id, from, to, kind, detail)? {
        return Err(format!("{} changed while this was being done; call status and try again.", a.label));
    }
    m.notify_id(a.coordinator_id);
    Ok(to)
}

fn report_of(a: &AssignmentRow) -> Report {
    a.report_json.as_deref().and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default()
}

fn status_line(m: &SessionManager, a: &AssignmentRow) -> Value {
    let report = report_of(a);
    let progress = workers::checklist(m, a).map(|l| core::steps(&l)).unwrap_or(None);
    serde_json::json!({
        "id": a.label,
        "summary": a.summary,
        "state": a.state.as_str(),
        "attempt": format!("{} of {}", a.attempt, a.allowed),
        "progress": progress.map_or("no plan yet".to_owned(), |(d, t)| format!("{d} of {t} steps")),
        "latest_report": report.final_message.lines().next().unwrap_or(""),
    })
}

/// One tool call from a coordinator session.
pub fn call(m: &SessionManager, coordinator: u32, name: &str, args: &Value) -> ToolResult {
    let parsed = match core::parse_call(name, args) {
        Ok(c) => c,
        Err(e) => return ToolResult::error(e),
    };
    match run(m, coordinator, parsed) {
        Ok(text) => ToolResult::ok(text),
        Err(e) => ToolResult::error(e),
    }
}

fn run(m: &SessionManager, coordinator: u32, c: Call) -> Result<String, String> {
    let store = m.store();
    match c {
        Call::Propose { summary, brief } => {
            let a = db::propose(store, coordinator, &scrub(m, &summary), &scrub(m, &brief))?;
            m.notify_id(coordinator);
            Ok(format!("{} proposed: \"{}\". It waits for the user's Start.", a.label, a.summary))
        }
        Call::Status => {
            let all: Vec<Value> = db::list(store, coordinator)?.iter().map(|a| status_line(m, a)).collect();
            if all.is_empty() {
                return Ok("No assignments yet.".into());
            }
            Ok(serde_json::to_string_pretty(&all).unwrap_or_default())
        }
        Call::ReadReport { id } => {
            let a = mine(m, coordinator, &id)?;
            if a.report_json.is_none() {
                return Ok(format!("{} has no report yet: it is {}.", a.label, a.state.as_str()));
            }
            if a.state == State::Reported {
                move_to(m, &a, Event::BeginReview, "review-begun", None)?;
            }
            Ok(core::report_text(&a.label, a.attempt, &report_of(&a)))
        }
        Call::BeginReview { id } => {
            let a = mine(m, coordinator, &id)?;
            if a.state == State::Verifying {
                return Ok(format!("{} is already being verified.", a.label));
            }
            move_to(m, &a, Event::BeginReview, "review-begun", None)?;
            Ok(format!("{} is being verified.", a.label))
        }
        Call::RunChecks { id } => {
            let a = mine(m, coordinator, &id)?;
            if a.state == State::Reported {
                move_to(m, &a, Event::BeginReview, "review-begun", None)?;
            }
            workers::run_checks(m, &a)
        }
        Call::Accept { id, note } => {
            let a = mine(m, coordinator, &id)?;
            let note = scrub(m, &note);
            move_to(m, &a, Event::Accept, "accepted", Some(&note).filter(|n| !n.is_empty()).map(String::as_str))?;
            Ok(format!("{} accepted.", a.label))
        }
        Call::Rework { id, reasons, new_agent } => {
            let a = mine(m, coordinator, &id)?;
            let reasons = scrub(m, &reasons);
            let to = move_to(m, &a, Event::Rework, "sent-back", Some(&reasons))?;
            if to.state == State::NeedsYou {
                return Err(core::attempts_refusal(&a.label, a.attempt));
            }
            workers::rework(m, &a, to, &reasons, new_agent)?;
            Ok(format!("{} sent back for attempt {} of {}.", a.label, to.attempt, to.allowed))
        }
        Call::Message { id, text } => {
            let a = mine(m, coordinator, &id)?;
            if a.state != State::Working {
                return Err(format!("{} isn't working (it is {}), so there's no agent to tell.", a.label, a.state.as_str()));
            }
            workers::tell(m, &a, &scrub(m, &text))?;
            Ok(format!("Queued for {}'s agent: it gets it at its next pause.", a.label))
        }
        Call::Stop { id, reason } => {
            let a = mine(m, coordinator, &id)?;
            let reason = scrub(m, &reason);
            move_to(m, &a, Event::Stop, "stopped", Some(&reason).filter(|r| !r.is_empty()).map(String::as_str))?;
            workers::stop_agent(m, &a);
            Ok(format!("{} stopped.", a.label))
        }
        Call::FinishTurn { headline, details } => {
            db::add_summary(store, coordinator, &scrub(m, &headline), &scrub(m, &details))?;
            m.notify_id(coordinator);
            Ok("Your summary is shown to the user. End your turn now.".into())
        }
    }
}
