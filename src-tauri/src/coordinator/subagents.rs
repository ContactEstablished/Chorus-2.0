//! P19 S1: a session's Claude Code sub-agents for the Friendly view: the recorded rows, each
//! report shaped into a headline and sections, and what a working agent is doing now, read from
//! the tail of its own transcript (`<transcript>/subagents/agent-<id>.jsonl`).

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chorus_core::subagents::{self as core, Shaped};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use crate::sessions::SessionManager;
use crate::sessions::commands::Manager;
use crate::store::subagents::{self as db, SubagentRow};

const TAIL: u64 = 48 * 1024;
const MAX_META: usize = 300;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SubagentView {
    #[serde(flatten)]
    pub row: SubagentRow,
    /// The report as headline, opening and sections; None until there is one.
    pub shaped: Option<Shaped>,
    /// What a working agent last did, such as "Reading WebQuotes.cs".
    pub doing: Option<String>,
}

fn folder(transcript: &str) -> Option<PathBuf> {
    let p = Path::new(transcript);
    (p.is_absolute() && p.extension().is_some_and(|e| e == "jsonl")).then(|| p.with_extension("").join("subagents"))
}

fn tail(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    f.take(TAIL).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A foreground agent has no id until it ends; its meta file names the tool call that started it.
fn id_from_meta(dir: &Path, tool_use_id: &str) -> Option<String> {
    std::fs::read_dir(dir).ok()?.flatten().take(MAX_META).find_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let id = name.strip_prefix("agent-")?.strip_suffix(".meta.json")?;
        let meta: Value = serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()?;
        (meta.get("toolUseId")?.as_str()? == tool_use_id && core::is_agent_id(id)).then(|| id.to_owned())
    })
}

fn transcript_of(m: &SessionManager, run: u32) -> Option<String> {
    m.store()
        .with(|c| c.query_row("SELECT transcript_path FROM runs WHERE id = ?1", [run], |r| r.get::<_, Option<String>>(0)).optional())
        .ok()
        .flatten()
        .flatten()
}

fn tool_use_id(m: &SessionManager, row: u32) -> Option<String> {
    m.store().with(|c| c.query_row("SELECT tool_use_id FROM subagents WHERE id = ?1", [row], |r| r.get(0)).optional()).ok().flatten()
}

fn doing(m: &SessionManager, row: &SubagentRow) -> Option<String> {
    let dir = folder(&transcript_of(m, row.run_id?)?)?;
    let id = match &row.agent_id {
        Some(id) => id.clone(),
        None => id_from_meta(&dir, &tool_use_id(m, row.id)?)?,
    };
    let text = core::last_activity(&tail(&dir.join(format!("agent-{id}.jsonl")))?)?;
    Some(super::scrub(m, &text))
}

pub fn list(m: &SessionManager, session: u32) -> Result<Vec<SubagentView>, String> {
    Ok(db::list(m.store(), session)?
        .into_iter()
        .map(|row| {
            let shaped = row.report.as_deref().map(core::shape);
            let doing = (row.state == "working").then(|| doing(m, &row)).flatten();
            SubagentView { row, shaped, doing }
        })
        .collect())
}

#[tauri::command]
#[specta::specta]
pub async fn session_subagents(state: Manager<'_>, session_id: u32) -> Result<Vec<SubagentView>, String> {
    let m = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list(&m, session_id)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subagent_folder_sits_beside_the_transcript() {
        assert_eq!(folder(r"C:\u\.claude\projects\C--P\abc.jsonl"), Some(PathBuf::from(r"C:\u\.claude\projects\C--P\abc\subagents")));
        assert_eq!(folder("relative.jsonl"), None);
        assert_eq!(folder(r"C:\x\abc.txt"), None);
    }
}
