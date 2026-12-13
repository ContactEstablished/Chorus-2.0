//! Claude Code's own sub-agents (migration 0038), written by the hook recorder. Callers pass text
//! already scrubbed; parsing is in `chorus_core::subagents`.

use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use chorus_core::subagents::Launch;

use super::Store;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SubagentRow {
    pub id: u32,
    pub session_id: u32,
    #[serde(skip)]
    #[specta(skip)]
    pub run_id: Option<u32>,
    pub turn_id: Option<u32>,
    pub agent_id: Option<String>,
    pub description: String,
    pub brief: String,
    pub agent_type: Option<String>,
    pub model: Option<String>,
    pub background: bool,
    /// "working", "reported", "failed" or "stopped" (its run ended first).
    pub state: String,
    pub report: Option<String>,
    pub started_at_secs: u32,
    pub ended_at_secs: Option<u32>,
}

const COLUMNS: &str =
    "id, session_id, run_id, turn_id, agent_id, description, brief, agent_type, model, background, state, report, started_at, ended_at";

fn secs(ms: i64) -> u32 {
    u32::try_from(ms / 1000).unwrap_or(0)
}

fn row(r: &Row) -> rusqlite::Result<SubagentRow> {
    Ok(SubagentRow {
        id: r.get(0)?,
        session_id: r.get(1)?,
        run_id: r.get(2)?,
        turn_id: r.get(3)?,
        agent_id: r.get(4)?,
        description: r.get(5)?,
        brief: r.get(6)?,
        agent_type: r.get(7)?,
        model: r.get(8)?,
        background: r.get::<_, i64>(9)? != 0,
        state: r.get(10)?,
        report: r.get(11)?,
        started_at_secs: secs(r.get(12)?),
        ended_at_secs: r.get::<_, Option<i64>>(13)?.map(secs),
    })
}

/// Records a launch, or fills in what its PostToolUse adds (the agent id, the model, and a
/// foreground agent's result).
pub fn launched(store: &Store, session: u32, run: u32, turn: Option<i64>, l: &Launch, at: i64) -> Result<(), String> {
    store.with(|c| {
        c.execute(
            "INSERT INTO subagents (session_id, run_id, turn_id, tool_use_id, agent_id, description, brief, agent_type, model, background, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (session_id, tool_use_id) DO UPDATE SET
               agent_id = coalesce(excluded.agent_id, agent_id),
               model = coalesce(excluded.model, model),
               agent_type = coalesce(excluded.agent_type, agent_type),
               background = max(background, excluded.background),
               turn_id = coalesce(turn_id, excluded.turn_id),
               brief = CASE WHEN brief = '' THEN excluded.brief ELSE brief END",
            params![session, run, turn, l.tool_use_id, l.agent_id, l.description, l.brief, l.agent_type, l.model, l.background, at],
        )?;
        if let Some(result) = &l.result {
            c.execute(
                "UPDATE subagents SET state = 'reported', report = ?3, ended_at = ?4 WHERE session_id = ?1 AND tool_use_id = ?2",
                params![session, l.tool_use_id, result, at],
            )?;
        }
        Ok(())
    })
}

/// The Agent tool failed (PostToolUseFailure).
pub fn failed(store: &Store, session: u32, tool_use_id: &str, at: i64) -> Result<(), String> {
    store.with(|c| {
        c.execute(
            "UPDATE subagents SET state = 'failed', ended_at = ?3 WHERE session_id = ?1 AND tool_use_id = ?2 AND state = 'working'",
            params![session, tool_use_id, at],
        )
        .map(|_| ())
    })
}

/// A background agent's hand-back. False when this session launched no agent with that id, so
/// the prompt is treated as an ordinary one.
pub fn handed_back(store: &Store, session: u32, agent_id: &str, report: &str, at: i64) -> Result<bool, String> {
    store.with(|c| {
        c.execute(
            "UPDATE subagents SET state = 'reported', report = ?3, ended_at = coalesce(ended_at, ?4) WHERE session_id = ?1 AND agent_id = ?2",
            params![session, agent_id, report, at],
        )
        .map(|n| n > 0)
    })
}

/// A session's sub-agents, oldest first, at most the newest 200.
pub fn list(store: &Store, session: u32) -> Result<Vec<SubagentRow>, String> {
    store.with(|c| {
        let mut s = c.prepare(&format!(
            "SELECT * FROM (SELECT {COLUMNS} FROM subagents WHERE session_id = ?1 ORDER BY id DESC LIMIT 200) ORDER BY id"
        ))?;
        s.query_map([session], row)?.collect()
    })
}

/// Agents still working when their run ends ended with it, without a report.
pub fn run_ended(store: &Store, run: u32, at: i64) -> Result<(), String> {
    store.with(|c| {
        c.execute("UPDATE subagents SET state = 'stopped', ended_at = ?2 WHERE run_id = ?1 AND state = 'working'", params![run, at]).map(|_| ())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Store {
        let store = Store::in_memory();
        store
            .with(|c| {
                c.execute_batch(
                    "INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'s','claude','x','running',100,30,0);
                     INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'claude','[]',0);",
                )
            })
            .unwrap();
        store
    }

    fn launch(id: &str) -> Launch {
        Launch { tool_use_id: id.into(), description: "Task A".into(), brief: "Do A".into(), ..Launch::default() }
    }

    #[test]
    fn a_background_agent_reports_by_hand_back() {
        let store = setup();
        launched(&store, 1, 1, None, &launch("t1"), 1_000).unwrap();
        launched(&store, 1, 1, None, &Launch { agent_id: Some("abc123".into()), model: Some("m".into()), background: true, ..launch("t1") }, 2_000).unwrap();
        assert!(!handed_back(&store, 1, "other99", "x", 3_000).unwrap());
        assert!(handed_back(&store, 1, "abc123", "Done.", 9_000).unwrap());
        let all = list(&store, 1).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].state.as_str(), all[0].report.as_deref(), all[0].model.as_deref(), all[0].background), ("reported", Some("Done."), Some("m"), true));
        assert_eq!(all[0].ended_at_secs, Some(9));
    }

    #[test]
    fn a_foreground_result_or_failure_ends_it() {
        let store = setup();
        launched(&store, 1, 1, None, &launch("t1"), 1_000).unwrap();
        launched(&store, 1, 1, None, &Launch { result: Some("All good.".into()), ..launch("t1") }, 5_000).unwrap();
        launched(&store, 1, 1, None, &launch("t2"), 1_000).unwrap();
        failed(&store, 1, "t2", 6_000).unwrap();
        launched(&store, 1, 1, None, &launch("t3"), 1_000).unwrap();
        run_ended(&store, 1, 7_000).unwrap();
        let states: Vec<String> = list(&store, 1).unwrap().into_iter().map(|r| r.state).collect();
        assert_eq!(states, ["reported", "failed", "stopped"]);
    }
}
