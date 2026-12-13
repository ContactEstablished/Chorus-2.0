//! P19: a coordinator's agents. Each is a full Chorus session (role `worker`) in a new worktree of
//! the coordinator's repository, started from the assignment's brief. When its turn ends, Chorus
//! composes its report (final message, checklist, commands, changed files), keeps it scrubbed, and
//! queues "report arrived" for the coordinator. Everything here runs off the UI thread.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use chorus_core::activity::Activity;
use chorus_core::agent::{AgentKind, LaunchOptions, is_uuid};
use chorus_core::coordinator::{self as core, Event, Progress, Report, SessionRole, State, Step};
use chorus_core::run_loop::report::tail;

use super::{move_to, scrub};
use crate::sessions::workspace::Workspace;
use crate::sessions::{CreateSession, SessionManager, SessionStatus, SessionSummary};
use crate::store::coordinator::{self as db, AssignmentRow};

const WORKER_COLS: u16 = 140;
const WORKER_ROWS: u16 = 40;

fn request_id() -> String {
    let id = chorus_core::agent::uuid_v4(crate::vault::random_bytes(16).try_into().expect("16 bytes"));
    debug_assert!(is_uuid(&id));
    id
}

/// The worker's checklist now, from its newest plan (`progress.rs`'s TodoWrite and Task tools).
pub fn checklist(m: &SessionManager, a: &AssignmentRow) -> Option<Vec<Step>> {
    let worker = a.worker_session_id?;
    let plan = crate::store::progress::latest_plan(m.store(), worker).ok().flatten()?;
    Some(plan.into_iter().map(|p| Step { text: p.text, done: p.status == "completed" }).collect())
}

/// Starts an agent on an assignment: the user's Start, or a rework with a new agent.
pub fn start(m: &Arc<SessionManager>, a: &AssignmentRow, first_prompt: &str) -> Result<u32, String> {
    let coordinator = m.row(a.coordinator_id)?;
    let short: String = a.summary.chars().take(48).collect();
    let req = CreateSession {
        agent: AgentKind::Claude,
        cwd: coordinator.cwd.clone(),
        name: Some(format!("{} · {short}", a.label)),
        credential: None,
        cols: WORKER_COLS,
        rows: WORKER_ROWS,
        options: LaunchOptions::default(),
        provider_id: None,
        description: Some(a.summary.clone()),
        project_id: coordinator.project_id,
        tags: vec!["agent".into()],
        workspace: Workspace::NewWorktree,
        routing: None,
        bot_id: None,
        first_prompt: Some(first_prompt.to_owned()),
        loop_step: None,
        role: Some(SessionRole::Worker),
        coordinator_of: Some(a.coordinator_id),
    };
    let s = m.create(req)?;
    db::set_worker(m.store(), a.id, Some(s.id))?;
    Ok(s.id)
}

/// The user's Start on a proposal (or Continue at Needs you, which `decide` handles).
pub fn begin(m: &Arc<SessionManager>, a: &AssignmentRow) -> Result<(), String> {
    core::can_start(db::working(m.store(), a.coordinator_id)?, core::MAX_WORKING).map_err(|r| r.0)?;
    move_to(m, a, Event::Start, "started", None)?;
    if let Err(e) = start(m, a, &a.brief) {
        // Fail visible: the assignment goes back to the user with the reason.
        let now = db::get(m.store(), a.id)?.ok_or("the assignment vanished")?;
        let _ = db::transition(m.store(), a.id, now.progress(), Progress { state: State::NeedsYou, ..now.progress() }, "start-failed", Some(&e));
        m.notify_id(a.coordinator_id);
        return Err(format!("{} couldn't start: {e}", a.label));
    }
    Ok(())
}

/// Queues text for an assignment's working agent, at its next pause.
pub fn tell(m: &SessionManager, a: &AssignmentRow, text: &str) -> Result<(), String> {
    let worker = a.worker_session_id.ok_or("It has no agent.")?;
    let run = crate::sessions::actions::current_run_id(m, worker).ok_or("Its agent isn't running.")?;
    crate::store::composer::enqueue_from_chorus(m.store(), worker, run, &request_id(), text)?;
    Ok(())
}

/// Sends work back: to the same agent while it runs, otherwise (or when asked) to a new one.
pub fn rework(m: &SessionManager, a: &AssignmentRow, to: Progress, reasons: &str, new_agent: bool) -> Result<(), String> {
    let running = a.worker_session_id.and_then(|w| crate::sessions::actions::current_run_id(m, w)).is_some();
    if running && !new_agent {
        return tell(m, a, &core::rework_prompt(&a.brief, reasons, to.attempt, to.allowed, false));
    }
    let m = manager(m)?;
    stop_agent(&m, a);
    start(&m, a, &core::rework_prompt(&a.brief, reasons, to.attempt, to.allowed, true)).map(|_| ())
}

/// Closes an assignment's agent, keeping its worktree (its work may still be wanted).
pub fn stop_agent(m: &SessionManager, a: &AssignmentRow) {
    if let Some(w) = a.worker_session_id {
        let _ = m.close(w, false);
    }
}

fn manager(m: &SessionManager) -> Result<Arc<SessionManager>, String> {
    MANAGER.get().and_then(Weak::upgrade).filter(|x| std::ptr::eq(x.as_ref(), m)).ok_or_else(|| "Chorus is shutting down.".to_owned())
}

/// Runs the project's checks in the agent's worktree, one at a time.
pub fn run_checks(m: &SessionManager, a: &AssignmentRow) -> Result<String, String> {
    let worker = a.worker_session_id.ok_or_else(|| format!("{} has no agent, so there's no worktree to check.", a.label))?;
    let row = m.row(worker)?;
    let Some(project) = row.project_id else {
        return Ok("This session has no project, so it has no checks. Verify by reading the report and the changed files.".into());
    };
    let list = db::checks(m.store(), project)?;
    if list.is_empty() {
        return Ok("No checks are set for this project (the user sets them in Settings → Projects → Checks). Verify by reading the report and the changed files.".into());
    }
    let parent: Vec<(String, String)> = std::env::vars().collect();
    let env = crate::run_loop::gate::environment(&parent);
    let (redact, _) = crate::vault::all_for_scrubbing(m.store());
    let mut lines = Vec::new();
    let mut passed = 0;
    for check in &list {
        let r = crate::run_loop::gate::run(Path::new(&row.cwd), check, &env, &redact);
        let _ = db::add_event(m.store(), a.id, if r.passed { "check-passed" } else { "check-failed" }, None, None, a.attempt, Some(&format!("{}: {}", r.name, tail(&r.output_tail))));
        m.notify_id(a.coordinator_id);
        if r.passed {
            passed += 1;
            lines.push(format!("PASSED {} ({}s)", r.name, r.duration_ms / 1000));
        } else {
            let why = if r.timed_out { "timed out".to_owned() } else { format!("exit {}", r.exit_code.map_or("?".into(), |c| c.to_string())) };
            lines.push(format!("FAILED {} ({why}):\n{}", r.name, tail(&r.output_tail)));
        }
    }
    let head = if passed == list.len() { format!("All {} checks passed.", list.len()) } else { format!("{} of {} checks failed.", list.len() - passed, list.len()) };
    Ok(format!("{head}\n\n{}", lines.join("\n\n")))
}

// ---- Reports ----

static MANAGER: OnceLock<Weak<SessionManager>> = OnceLock::new();
static QUEUE: OnceLock<Mutex<Sender<SessionSummary>>> = OnceLock::new();
static LAST: Mutex<Option<HashMap<u32, (Activity, bool)>>> = Mutex::new(None);

/// Starts the thread that turns a worker's ended turn into a report. Called once at start-up.
pub fn start_watching(m: &Arc<SessionManager>) {
    let _ = MANAGER.set(Arc::downgrade(m));
    let (tx, rx) = mpsc::channel::<SessionSummary>();
    let _ = QUEUE.set(Mutex::new(tx));
    let weak = Arc::downgrade(m);
    let _ = std::thread::Builder::new().name("coordinator-reports".into()).spawn(move || {
        for s in rx {
            let Some(m) = weak.upgrade() else { break };
            if let Err(e) = on_change(&m, &s) {
                eprintln!("coordinator: {e}");
            }
        }
    });
}

/// Every session summary, from `lib.rs`'s notify closure. Never blocks and does no IO: it passes
/// on the moments that matter (a turn ending, a question, the agent stopping).
pub fn observe(s: &SessionSummary) {
    let now = (s.activity, s.live);
    let before = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(s.id, now);
    let Some((was, was_live)) = before else { return };
    let ended = was == Activity::Working && matches!(now.0, Activity::Ready | Activity::Failed);
    let asking = was != now.0 && matches!(now.0, Activity::NeedsAnswer | Activity::AwaitingApproval);
    let stopped = was_live && !now.1;
    if (ended || asking || stopped)
        && let Some(q) = QUEUE.get()
    {
        let _ = q.lock().unwrap_or_else(std::sync::PoisonError::into_inner).send(s.clone());
    }
}

fn on_change(m: &Arc<SessionManager>, s: &SessionSummary) -> Result<(), String> {
    if !matches!(db::role_of(m.store(), s.id)?, Some((SessionRole::Worker, _))) {
        return Ok(());
    }
    let Some(a) = db::by_worker(m.store(), s.id)? else { return Ok(()) };
    if a.state != State::Working || a.worker_session_id != Some(s.id) {
        return Ok(());
    }
    if matches!(s.activity, Activity::NeedsAnswer | Activity::AwaitingApproval) && s.live {
        db::add_event(m.store(), a.id, "waiting-on-user", None, None, a.attempt, None)?;
        notify_coordinator(m, a.coordinator_id, &core::waiting_on_user(&a.label, &a.summary));
        m.notify_id(a.coordinator_id);
        return Ok(());
    }
    let report = compose_report(m, &a, s)?;
    let json = serde_json::to_string(&report).map_err(|e| e.to_string())?;
    db::set_report(m.store(), a.id, &json)?;
    let fresh = db::get(m.store(), a.id)?.ok_or("the assignment vanished")?;
    move_to(m, &fresh, Event::Report, "reported", report.final_message.lines().next())?;
    notify_coordinator(m, a.coordinator_id, &core::report_arrived(&a.label, &a.summary, a.attempt));
    Ok(())
}

fn notify_coordinator(m: &SessionManager, coordinator: u32, text: &str) {
    let Some(run) = crate::sessions::actions::current_run_id(m, coordinator) else {
        // Fail visible: the coordinator isn't running, so the board shows the report and the user
        // can resume it.
        let _ = crate::store::coordinator::add_summary(m.store(), coordinator, "- An agent reported while the coordinator wasn't running.", text);
        return;
    };
    if let Err(e) = crate::store::composer::enqueue_from_chorus(m.store(), coordinator, run, &request_id(), text) {
        eprintln!("coordinator: couldn't queue for session {coordinator}: {e}");
    }
    m.notify_id(coordinator);
}

fn compose_report(m: &SessionManager, a: &AssignmentRow, s: &SessionSummary) -> Result<Report, String> {
    let store = m.store();
    let final_message = crate::store::history::recent_turns(store, s.id, 1)
        .ok()
        .and_then(|t| t.into_iter().last())
        .and_then(|t| t.final_message)
        .unwrap_or_else(|| if matches!(s.status, SessionStatus::Closed) || !s.live { "(The agent stopped without a final message.)".into() } else { String::new() });
    // The calls since this attempt began (its Start or its rework).
    let since = a.updated_at;
    let commands: Vec<String> = crate::store::progress::calls_between(store, s.id, since, None, 400)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| matches!(c.tool.as_str(), "Bash" | "PowerShell"))
        .map(|c| format!("{}{}", c.target.unwrap_or_default(), if c.failed { "  (failed)" } else { "" }))
        .rev()
        .take(40)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let row = m.row(s.id)?;
    let base = row.worktree_id.and_then(|w| crate::store::worktrees::get(store, w).ok().flatten()).and_then(|w| w.base_branch);
    let files = crate::git::changes(Path::new(&row.cwd), base.as_deref()).unwrap_or_else(|e| vec![format!("(couldn't read the changes: {e})")]);
    Ok(Report {
        final_message: scrub(m, &final_message),
        checklist: checklist(m, a).unwrap_or_default(),
        commands: commands.iter().map(|c| scrub(m, c)).collect(),
        files,
    })
}
