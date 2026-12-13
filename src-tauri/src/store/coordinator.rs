//! P19 coordinator records (migration 0036): session roles, assignments, their events and the
//! coordinator's summaries. Callers pass text already scrubbed; the rules are in
//! `chorus_core::coordinator`.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use chorus_core::coordinator::{Progress, SessionRole, State, label};

use super::{Store, now_ms};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentRow {
    pub id: u32,
    pub coordinator_id: u32,
    /// The board's and the tools' name for it, such as "A3".
    pub label: String,
    pub number: u32,
    pub summary: String,
    pub brief: String,
    pub state: State,
    pub attempt: u32,
    pub allowed: u32,
    pub worker_session_id: Option<u32>,
    pub report_json: Option<String>,
    /// Milliseconds, for the back end; the front end gets `updated_at_secs`.
    #[serde(skip)]
    #[specta(skip)]
    pub updated_at: i64,
    pub updated_at_secs: u32,
}

impl AssignmentRow {
    pub fn progress(&self) -> Progress {
        Progress { state: self.state, attempt: self.attempt, allowed: self.allowed }
    }
}

const COLUMNS: &str = "id, coordinator_id, number, summary, brief, state, attempt, allowed, worker_session_id, report_json, updated_at";

fn row(r: &Row<'_>) -> rusqlite::Result<AssignmentRow> {
    let number: u32 = r.get(2)?;
    let state: String = r.get(5)?;
    Ok(AssignmentRow {
        id: r.get(0)?,
        coordinator_id: r.get(1)?,
        label: label(number),
        number,
        summary: r.get(3)?,
        brief: r.get(4)?,
        state: State::parse(&state).unwrap_or(State::Stopped),
        attempt: r.get(6)?,
        allowed: r.get(7)?,
        worker_session_id: r.get(8)?,
        report_json: r.get(9)?,
        updated_at: r.get(10)?,
        updated_at_secs: secs(r.get(10)?),
    })
}

fn secs(ms: i64) -> u32 {
    u32::try_from(ms / 1000).unwrap_or(0)
}

// ---- Roles ----

pub fn set_role(store: &Store, session: u32, role: SessionRole, coordinator: Option<u32>) -> Result<(), String> {
    store.with(|c| c.execute("UPDATE sessions SET role = ?2, coordinator_id = ?3 WHERE id = ?1", params![session, role.as_str(), coordinator]).map(|_| ()))
}

/// A session's role and, for a worker, its coordinator. `None` when there is no such session.
pub fn role_of(store: &Store, session: u32) -> Result<Option<(SessionRole, Option<u32>)>, String> {
    store.with(|c| {
        c.query_row("SELECT role, coordinator_id FROM sessions WHERE id = ?1", params![session], |r| {
            let role: String = r.get(0)?;
            Ok((SessionRole::parse(&role).unwrap_or(SessionRole::Direct), r.get(1)?))
        })
        .optional()
    })
}

// ---- Assignments ----

/// A new assignment in Proposed, numbered after the coordinator's last one.
pub fn propose(store: &Store, coordinator: u32, summary: &str, brief: &str) -> Result<AssignmentRow, String> {
    let now = now_ms();
    let id: u32 = store.with(|c| {
        c.query_row(
            "INSERT INTO assignments (coordinator_id, number, summary, brief, state, attempt, allowed, created_at, updated_at)
             VALUES (?1, (SELECT COALESCE(MAX(number), 0) + 1 FROM assignments WHERE coordinator_id = ?1), ?2, ?3, 'proposed', 1, ?4, ?5, ?5)
             RETURNING id",
            params![coordinator, summary, brief, chorus_core::coordinator::ATTEMPTS, now],
            |r| r.get(0),
        )
    })?;
    add_event(store, id, "proposed", None, Some(State::Proposed), 1, None)?;
    get(store, id)?.ok_or_else(|| "the new assignment vanished".to_owned())
}

pub fn get(store: &Store, id: u32) -> Result<Option<AssignmentRow>, String> {
    store.with(|c| c.query_row(&format!("SELECT {COLUMNS} FROM assignments WHERE id = ?1"), params![id], row).optional())
}

/// One of a coordinator's assignments by its number (A3 is 3). Another coordinator's is `None`.
pub fn by_number(store: &Store, coordinator: u32, number: u32) -> Result<Option<AssignmentRow>, String> {
    store.with(|c| {
        c.query_row(&format!("SELECT {COLUMNS} FROM assignments WHERE coordinator_id = ?1 AND number = ?2"), params![coordinator, number], row)
            .optional()
    })
}

pub fn list(store: &Store, coordinator: u32) -> Result<Vec<AssignmentRow>, String> {
    store.with(|c| {
        let mut st = c.prepare(&format!("SELECT {COLUMNS} FROM assignments WHERE coordinator_id = ?1 ORDER BY number"))?;
        st.query_map(params![coordinator], row)?.collect()
    })
}

/// The assignment a worker session is on now.
pub fn by_worker(store: &Store, worker: u32) -> Result<Option<AssignmentRow>, String> {
    store.with(|c| {
        c.query_row(&format!("SELECT {COLUMNS} FROM assignments WHERE worker_session_id = ?1 ORDER BY id DESC LIMIT 1"), params![worker], row)
            .optional()
    })
}

/// How many of a coordinator's agents are working.
pub fn working(store: &Store, coordinator: u32) -> Result<u32, String> {
    store.with(|c| c.query_row("SELECT COUNT(*) FROM assignments WHERE coordinator_id = ?1 AND state = 'working'", params![coordinator], |r| r.get(0)))
}

/// Moves an assignment from `from` to `to`, only if it is still at `from` (so two callers can't both
/// move it), and records the event. `Ok(false)` when it had already moved.
pub fn transition(store: &Store, id: u32, from: Progress, to: Progress, kind: &str, detail: Option<&str>) -> Result<bool, String> {
    let changed = store.with(|c| {
        c.execute(
            "UPDATE assignments SET state = ?2, attempt = ?3, allowed = ?4, updated_at = ?5
             WHERE id = ?1 AND state = ?6 AND attempt = ?7 AND allowed = ?8",
            params![id, to.state.as_str(), to.attempt, to.allowed, now_ms(), from.state.as_str(), from.attempt, from.allowed],
        )
    })?;
    if changed == 0 {
        return Ok(false);
    }
    add_event(store, id, kind, Some(from.state), Some(to.state), to.attempt, detail)?;
    Ok(true)
}

pub fn set_worker(store: &Store, id: u32, worker: Option<u32>) -> Result<(), String> {
    store.with(|c| c.execute("UPDATE assignments SET worker_session_id = ?2, updated_at = ?3 WHERE id = ?1", params![id, worker, now_ms()]).map(|_| ()))
}

pub fn set_report(store: &Store, id: u32, report_json: &str) -> Result<(), String> {
    store.with(|c| c.execute("UPDATE assignments SET report_json = ?2, updated_at = ?3 WHERE id = ?1", params![id, report_json, now_ms()]).map(|_| ()))
}

pub fn add_event(store: &Store, id: u32, kind: &str, from: Option<State>, to: Option<State>, attempt: u32, detail: Option<&str>) -> Result<(), String> {
    store.with(|c| {
        c.execute(
            "INSERT INTO assignment_events (assignment_id, at, kind, from_state, to_state, attempt, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, now_ms(), kind, from.map(State::as_str), to.map(State::as_str), attempt, detail],
        )
        .map(|_| ())
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentEvent {
    pub at_secs: u32,
    pub kind: String,
    pub from_state: Option<State>,
    pub to_state: Option<State>,
    pub attempt: u32,
    pub detail: Option<String>,
}

pub fn events(store: &Store, id: u32) -> Result<Vec<AssignmentEvent>, String> {
    store.with(|c| {
        let mut st = c.prepare("SELECT at, kind, from_state, to_state, attempt, detail FROM assignment_events WHERE assignment_id = ?1 ORDER BY at, id")?;
        st.query_map(params![id], |r| {
            let from: Option<String> = r.get(2)?;
            let to: Option<String> = r.get(3)?;
            Ok(AssignmentEvent {
                at_secs: secs(r.get(0)?),
                kind: r.get(1)?,
                from_state: from.as_deref().and_then(State::parse),
                to_state: to.as_deref().and_then(State::parse),
                attempt: r.get(4)?,
                detail: r.get(5)?,
            })
        })?
        .collect()
    })
}

// ---- Project checks ----

/// A project's checks, in order (`run_loop::gate::Check`, the loop's runner).
pub fn checks(store: &Store, project: u32) -> Result<Vec<crate::run_loop::gate::Check>, String> {
    store.with(|c| {
        let mut st = c.prepare("SELECT name, command, timeout_secs FROM project_checks WHERE project_id = ?1 ORDER BY position, id")?;
        st.query_map(params![project], |r| Ok(crate::run_loop::gate::Check { name: r.get(0)?, command: r.get(1)?, timeout_secs: r.get(2)? }))?.collect()
    })
}

/// Replaces a project's checks.
pub fn set_checks(store: &Store, project: u32, list: &[crate::run_loop::gate::Check]) -> Result<(), String> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        tx.execute("DELETE FROM project_checks WHERE project_id = ?1", params![project])?;
        for (i, k) in list.iter().enumerate() {
            tx.execute(
                "INSERT INTO project_checks (project_id, position, name, command, timeout_secs) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![project, i as u32, k.name, k.command, k.timeout_secs],
            )?;
        }
        tx.commit()
    })
}

// ---- Summaries ----

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SummaryRow {
    pub id: u32,
    pub headline: String,
    pub details: String,
    pub at_secs: u32,
}

pub fn add_summary(store: &Store, session: u32, headline: &str, details: &str) -> Result<u32, String> {
    store.with(|c| {
        c.query_row(
            "INSERT INTO coordinator_summaries (session_id, headline, details, at) VALUES (?1, ?2, ?3, ?4) RETURNING id",
            params![session, headline, details, now_ms()],
            |r| r.get(0),
        )
    })
}

pub fn summaries(store: &Store, session: u32) -> Result<Vec<SummaryRow>, String> {
    store.with(|c| {
        let mut st = c.prepare("SELECT id, headline, details, at FROM coordinator_summaries WHERE session_id = ?1 ORDER BY at, id")?;
        st.query_map(params![session], |r| Ok(SummaryRow { id: r.get(0)?, headline: r.get(1)?, details: r.get(2)?, at_secs: secs(r.get(3)?) }))?.collect()
    })
}

/// Whether the coordinator wrote a summary since its newest turn began.
pub fn summarised_this_turn(store: &Store, session: u32) -> Result<bool, String> {
    store.with(|c| {
        c.query_row(
            "SELECT EXISTS (SELECT 1 FROM coordinator_summaries s WHERE s.session_id = ?1
               AND s.at >= COALESCE((SELECT started_at FROM turns WHERE session_id = ?1 ORDER BY id DESC LIMIT 1), 0))",
            params![session],
            |r| r.get(0),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chorus_core::coordinator::{Event, apply};

    fn store_with_sessions() -> Store {
        let store = Store::in_memory();
        store
            .with(|c| {
                c.execute_batch(
                    "INSERT INTO sessions (id, name, agent, cwd, state, cols, rows, created_at) VALUES
                       (1, 'Coord', 'claude', 'C:\\w', 'running', 80, 24, 1),
                       (2, 'Other', 'claude', 'C:\\w', 'running', 80, 24, 1),
                       (3, 'Worker', 'claude', 'C:\\w', 'running', 80, 24, 1);",
                )
            })
            .unwrap();
        store
    }

    #[test]
    fn sessions_default_to_direct_and_take_a_role() {
        let s = store_with_sessions();
        assert_eq!(role_of(&s, 1).unwrap(), Some((SessionRole::Direct, None)));
        set_role(&s, 1, SessionRole::Coordinator, None).unwrap();
        set_role(&s, 3, SessionRole::Worker, Some(1)).unwrap();
        assert_eq!(role_of(&s, 3).unwrap(), Some((SessionRole::Worker, Some(1))));
        assert_eq!(role_of(&s, 99).unwrap(), None);
    }

    #[test]
    fn assignments_are_numbered_per_coordinator_and_kept_apart() {
        let s = store_with_sessions();
        let a1 = propose(&s, 1, "One", "Brief one").unwrap();
        let a2 = propose(&s, 1, "Two", "Brief two").unwrap();
        let b1 = propose(&s, 2, "Theirs", "Brief").unwrap();
        assert_eq!((a1.label.as_str(), a2.label.as_str(), b1.label.as_str()), ("A1", "A2", "A1"));
        assert_eq!(a1.state, State::Proposed);
        assert_eq!(by_number(&s, 1, 2).unwrap().unwrap().summary, "Two");
        assert!(by_number(&s, 2, 2).unwrap().is_none(), "another coordinator's A2 isn't visible");
        assert_eq!(list(&s, 1).unwrap().len(), 2);
    }

    #[test]
    fn a_transition_happens_once_and_is_recorded() {
        let s = store_with_sessions();
        let a = propose(&s, 1, "One", "Brief").unwrap();
        let from = a.progress();
        let to = apply(from, Event::Start, "A1").unwrap();
        assert!(transition(&s, a.id, from, to, "started", None).unwrap());
        assert!(!transition(&s, a.id, from, to, "started", None).unwrap(), "already moved");
        set_worker(&s, a.id, Some(3)).unwrap();
        assert_eq!(by_worker(&s, 3).unwrap().unwrap().id, a.id);
        assert_eq!(working(&s, 1).unwrap(), 1);
        let ev = events(&s, a.id).unwrap();
        assert_eq!(ev.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(), ["proposed", "started"]);
        assert_eq!(ev[1].to_state, Some(State::Working));
    }

    #[test]
    fn summaries_are_kept_in_order() {
        let s = store_with_sessions();
        assert!(!summarised_this_turn(&s, 1).unwrap());
        add_summary(&s, 1, "- One", "Details").unwrap();
        add_summary(&s, 1, "- Two", "").unwrap();
        let all = summaries(&s, 1).unwrap();
        assert_eq!(all.iter().map(|x| x.headline.as_str()).collect::<Vec<_>>(), ["- One", "- Two"]);
        assert!(summarised_this_turn(&s, 1).unwrap(), "no turn yet: any summary counts");
    }
}
