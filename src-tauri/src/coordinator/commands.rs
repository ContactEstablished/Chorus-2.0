//! P19: what the board shows and the user's moves on it (Start, Start all, Dismiss, and Continue,
//! Stop or I'll take it at Needs you), plus a project's checks. Every id is checked to belong to the
//! coordinator named.

use std::sync::Arc;

use chorus_core::coordinator::{self as core, Event, Overall, Report, SessionRole, State, Step};
use chorus_core::subagents::Shaped;
use serde::{Deserialize, Serialize};
use specta::Type;

use super::workers;
use crate::run_loop::gate::Check;
use crate::sessions::SessionManager;
use crate::sessions::commands::Manager;
use crate::store::coordinator::{self as db, AssignmentEvent, AssignmentRow, SummaryRow};

const MAX_CHECKS: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentView {
    #[serde(flatten)]
    pub row: AssignmentRow,
    /// The agent's checklist; None: it keeps none ("No plan yet").
    pub checklist: Option<Vec<Step>>,
    pub events: Vec<AssignmentEvent>,
    /// The latest report as a headline and headed parts; None until the agent has reported.
    pub shaped: Option<Shaped>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub session_id: u32,
    pub role: SessionRole,
    pub assignments: Vec<AssignmentView>,
    pub overall: Overall,
    pub working: u32,
    pub max_working: u32,
    pub summaries: Vec<SummaryRow>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    Continue,
    Stop,
    TakeOver,
}

fn board(m: &SessionManager, session: u32) -> Result<Board, String> {
    let role = db::role_of(m.store(), session)?.ok_or("That session no longer exists.")?.0;
    let rows = db::list(m.store(), session)?;
    let mut assignments = Vec::with_capacity(rows.len());
    for row in rows {
        let checklist = workers::checklist(m, &row);
        let events = db::events(m.store(), row.id)?;
        let shaped = row.report_json.as_deref().and_then(|j| serde_json::from_str::<Report>(j).ok()).map(|r| core::shaped_report(&r));
        assignments.push(AssignmentView { row, checklist, events, shaped });
    }
    let overall = core::overall(assignments.iter().map(|a| (a.row.state, a.checklist.as_deref().unwrap_or(&[]))));
    Ok(Board {
        session_id: session,
        role,
        working: db::working(m.store(), session)?,
        max_working: core::MAX_WORKING,
        overall,
        summaries: db::summaries(m.store(), session)?,
        assignments,
    })
}

fn owned(m: &SessionManager, session: u32, assignment: u32) -> Result<AssignmentRow, String> {
    let a = db::get(m.store(), assignment)?.ok_or("That assignment no longer exists.")?;
    if a.coordinator_id != session {
        return Err("That assignment belongs to another session.".into());
    }
    Ok(a)
}

fn last_reasons(m: &SessionManager, a: &AssignmentRow) -> String {
    db::events(m.store(), a.id)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .find(|e| e.kind == "sent-back")
        .and_then(|e| e.detail)
        .unwrap_or_else(|| "The user chose to continue. Finish the brief.".into())
}

fn decide(m: &Arc<SessionManager>, a: &AssignmentRow, d: Decision) -> Result<(), String> {
    match d {
        Decision::Continue => {
            let to = super::move_to(m, a, Event::Continue, "continued", None)?;
            let reasons = last_reasons(m, a);
            workers::rework(m, a, to, &reasons, false)
        }
        Decision::Stop => {
            super::move_to(m, a, Event::Stop, "stopped", Some("Stopped by the user."))?;
            workers::stop_agent(m, a);
            Ok(())
        }
        Decision::TakeOver => {
            super::move_to(m, a, Event::TakeOver, "taken-over", None)?;
            // Its agent becomes the user's own session: no more reports to the coordinator.
            if let Some(w) = a.worker_session_id {
                db::set_role(m.store(), w, SessionRole::Direct, None)?;
                m.notify_id(w);
            }
            Ok(())
        }
    }
}

fn clean_checks(list: Vec<Check>) -> Result<Vec<Check>, String> {
    if list.len() > MAX_CHECKS {
        return Err(format!("At most {MAX_CHECKS} checks."));
    }
    list.into_iter()
        .map(|c| {
            let name = c.name.trim().to_owned();
            let command = c.command.trim().to_owned();
            if name.is_empty() || name.chars().count() > 60 {
                return Err("Each check needs a name of up to 60 characters.".to_owned());
            }
            if command.is_empty() || command.chars().count() > 2000 || command.contains('\n') {
                return Err(format!("{name}: the command must be one line of up to 2000 characters."));
            }
            if !(10..=3600).contains(&c.timeout_secs) {
                return Err(format!("{name}: the time limit must be 10 to 3600 seconds."));
            }
            Ok(Check { name, command, timeout_secs: c.timeout_secs })
        })
        .collect()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
#[specta::specta]
pub async fn coordinator_board(state: Manager<'_>, session_id: u32) -> Result<Board, String> {
    let m = state.inner().clone();
    blocking(move || board(&m, session_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn assignment_start(state: Manager<'_>, session_id: u32, assignment_id: u32) -> Result<Board, String> {
    let m = state.inner().clone();
    blocking(move || {
        let a = owned(&m, session_id, assignment_id)?;
        workers::begin(&m, &a)?;
        board(&m, session_id)
    })
    .await
}

/// Starts the proposals in order, as many as the agents-at-once limit allows; the rest wait, and
/// the result says so.
#[tauri::command]
#[specta::specta]
pub async fn assignment_start_all(state: Manager<'_>, session_id: u32) -> Result<Board, String> {
    let m = state.inner().clone();
    blocking(move || {
        let mut first_error = None;
        for a in db::list(m.store(), session_id)?.into_iter().filter(|a| a.state == State::Proposed) {
            if let Err(e) = workers::begin(&m, &a) {
                first_error.get_or_insert(e);
                break;
            }
        }
        match first_error {
            Some(e) => Err(e),
            None => board(&m, session_id),
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn assignment_dismiss(state: Manager<'_>, session_id: u32, assignment_id: u32) -> Result<Board, String> {
    let m = state.inner().clone();
    blocking(move || {
        let a = owned(&m, session_id, assignment_id)?;
        if a.state != State::Proposed {
            return Err(format!("{} has started; stop it instead.", a.label));
        }
        super::move_to(&m, &a, Event::Stop, "dismissed", None)?;
        board(&m, session_id)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn assignment_decide(state: Manager<'_>, session_id: u32, assignment_id: u32, decision: Decision) -> Result<Board, String> {
    let m = state.inner().clone();
    blocking(move || {
        let a = owned(&m, session_id, assignment_id)?;
        decide(&m, &a, decision)?;
        board(&m, session_id)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn project_checks(state: Manager<'_>, project_id: u32) -> Result<Vec<Check>, String> {
    let m = state.inner().clone();
    blocking(move || db::checks(m.store(), project_id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn project_checks_set(state: Manager<'_>, project_id: u32, checks: Vec<Check>) -> Result<Vec<Check>, String> {
    let m = state.inner().clone();
    blocking(move || {
        crate::store::projects::get(m.store(), project_id)?.ok_or("That project no longer exists.")?;
        let clean = clean_checks(checks)?;
        db::set_checks(m.store(), project_id, &clean)?;
        db::checks(m.store(), project_id)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, command: &str, t: u32) -> Check {
        Check { name: name.into(), command: command.into(), timeout_secs: t }
    }

    #[test]
    fn checks_are_validated() {
        assert_eq!(clean_checks(vec![check(" Tests ", " npm test ", 600)]).unwrap()[0].command, "npm test");
        assert!(clean_checks(vec![check("", "x", 60)]).is_err());
        assert!(clean_checks(vec![check("a", "x\ny", 60)]).unwrap_err().contains("one line"));
        assert!(clean_checks(vec![check("a", "x", 5)]).unwrap_err().contains("10 to 3600"));
        assert!(clean_checks((0..11).map(|i| check(&format!("c{i}"), "x", 60)).collect()).is_err());
    }
}
