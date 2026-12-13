//! A run's events, recorded (D7): the state machine in `chorus_core::activity` decides which turns
//! open and close, and this writes them, their tool calls and asks to the history tables. Every
//! piece of text is scrubbed first, with the same secrets the run's output is scrubbed with.

use std::collections::HashMap;
use std::sync::Arc;

use chorus_core::activity::{Activity, Tracker, TurnChange};
use chorus_core::events::{AgentEvent, compact_for_log, hook_event_name};
use chorus_core::scrub::{Pattern, scrub_all};
use serde_json::Value;

use crate::store::{Store, history};

/// An approval or question waiting for its answer.
struct OpenAsk {
    row: i64,
    kind: &'static str,
    ask_ref: Option<String>,
    tool: Option<String>,
    target: Option<String>,
    turn_row: Option<i64>,
}

pub struct Recorder {
    pub(crate) raw_dirty: bool,
    pub(crate) input_epoch: u32,
    session_id: u32,
    run_id: u32,
    /// `"hook"` for prompts seen through Claude Code's or Codex's hooks, `"server"` for opencode.
    prompt_source: &'static str,
    tracker: Tracker,
    redact: Arc<Vec<Vec<u8>>>,
    patterns: Arc<Vec<Pattern>>,
    /// Tracker key → turn row.
    turns: HashMap<u64, i64>,
    /// The agent's turn id → turn row, to file tool calls under the right turn.
    turn_rows: HashMap<String, i64>,
    newest_turn: Option<i64>,
    /// Call id → tool row; calls without an id are matched by tool name, oldest first.
    tools: HashMap<String, i64>,
    unnamed_tools: Vec<(String, i64)>,
    asks: Vec<OpenAsk>,
    pub(crate) replies: HashMap<i64, super::replies::HeldReply>,
    /// The agent's full transcript, from the first hook payload that names it.
    transcript: Option<String>,
    plan: Vec<chorus_core::progress::PlanStep>,
    progress_sequence: u64,
    /// The plan an Overview card shows (16-3): the newest snapshot, or the seeded one until then.
    shown: Vec<chorus_core::progress::PlanStep>,
    /// The current step's text and when it started in this run (16-3).
    current: Option<(String, i64)>,
    /// Bumped on every plan snapshot, so the hook path republishes the summary on a plan change.
    plan_version: u64,
}

impl Recorder {
    pub fn new(session_id: u32, run_id: u32, prompt_source: &'static str, redact: Arc<Vec<Vec<u8>>>, patterns: Arc<Vec<Pattern>>) -> Self {
        Self {
            raw_dirty: false,
            input_epoch: 0,
            session_id,
            run_id,
            prompt_source,
            tracker: Tracker::default(),
            redact,
            patterns,
            turns: HashMap::new(),
            turn_rows: HashMap::new(),
            newest_turn: None,
            tools: HashMap::new(),
            unnamed_tools: Vec::new(),
            asks: Vec::new(),
            replies: HashMap::new(),
            transcript: None,
            plan: Vec::new(),
            progress_sequence: 0,
            shown: Vec::new(),
            current: None,
            plan_version: 0,
        }
    }

    pub fn transcript_path(&self) -> Option<String> {
        self.transcript.clone()
    }

    pub fn progress(&mut self, store: &Store, turn: Option<&str>, key: &str, content: chorus_core::progress::Progress, at: i64) {
        let Some(row) = self.turn_for(turn) else { return };
        self.progress_at(store, row, key, content, at);
    }

    pub fn progress_at(&mut self, store: &Store, row: i64, key: &str, content: chorus_core::progress::Progress, at: i64) {
        let Ok(value) = serde_json::to_value(content) else { return };
        let Ok(content) = serde_json::from_value::<chorus_core::progress::Progress>(self.clean_value(&value)) else { return };
        if let chorus_core::progress::Progress::Plan { steps } = &content {
            self.plan = steps.clone();
            // At the 500-row cap the snapshot isn't stored, but the glance still advances (16-3).
            self.shown = steps.clone();
            self.current = chorus_core::step_times::advance_current(self.current.as_ref(), steps, at);
            self.plan_version += 1;
        }
        let _ = history::progress(store, row, key, &content, at);
    }

    /// A resumed run starts from the stored plan, so its task updates merge into it (P16).
    pub fn seed_plan(&mut self, steps: Vec<chorus_core::progress::PlanStep>) {
        if self.plan.is_empty() { self.plan = steps; }
    }

    /// Every run starts its card from the session's stored plan until the agent writes one (16-3).
    /// The seeded plan has no running time: Chorus didn't see its current step start in this run.
    pub fn seed_glance(&mut self, steps: Vec<chorus_core::progress::PlanStep>) {
        if self.shown.is_empty() { self.shown = steps; }
    }

    /// The latest plan at a glance, for the Overview card (16-3, K7). No query.
    pub fn glance(&self) -> Option<chorus_core::step_times::ProgressGlance> {
        chorus_core::step_times::glance(&self.shown, self.current.as_ref().map(|c| c.1))
    }

    pub fn plan_version(&self) -> u64 { self.plan_version }

    pub fn has_open_turn(&self) -> bool {
        self.tracker.open_turns() > 0
    }

    pub fn activity(&self) -> Activity {
        self.tracker.activity()
    }

    pub fn stale(&self, now_ms: i64, last_output_ms: i64) -> bool {
        self.tracker.stale(now_ms, last_output_ms)
    }

    pub(crate) fn clean(&self, text: &str) -> String {
        String::from_utf8_lossy(&scrub_all(text.as_bytes(), &self.redact, &self.patterns)).into_owned()
    }

    pub(crate) fn clean_value(&self, value: &Value) -> Value {
        chorus_core::scrub::scrub_json(value, &self.redact, &self.patterns)
    }

    fn reply_details(&self, request: &chorus_core::replies::HookRequest) -> Option<chorus_core::replies::ReplyDetails> {
        use chorus_core::replies::ReplyDetails;
        Some(match &request.details {
            ReplyDetails::Approval { tool, .. } => ReplyDetails::Approval {
                tool: self.clean(tool), input: serde_json::to_string_pretty(&self.clean_value(&request.input)).ok()?,
            },
            details => serde_json::from_value(self.clean_value(&serde_json::to_value(details).ok()?)).ok()?,
        })
    }

    pub fn pending_question(&self) -> bool {
        self.asks.iter().any(|a| a.kind == "question")
    }

    pub fn newest_ask(&self) -> Option<i64> { self.asks.last().map(|a| a.row) }

    /// Only called just after recording the corresponding ask, under this recorder's lock.
    pub fn hold_reply(&mut self, store: &Store, payload: &Value) -> Option<super::replies::HookReceiver> {
        let request = chorus_core::replies::claude_request(payload)?;
        self.hold_request(store, request)
    }

    pub fn hold_request(&mut self, store: &Store, request: chorus_core::replies::HookRequest) -> Option<super::replies::HookReceiver> {
        let ask = self.asks.last()?;
        let kind = match request.details { chorus_core::replies::ReplyDetails::Question { .. } => "question", _ => "approval" };
        if ask.kind != kind || self.replies.len() >= 16 || self.replies.contains_key(&ask.row) { return None; }
        let details = serde_json::to_string(&self.reply_details(&request)?).ok()?;
        store.with(|c| c.execute("UPDATE asks SET details = ?2 WHERE id = ?1", rusqlite::params![ask.row, details])).ok()?;
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.replies.insert(ask.row, super::replies::HeldReply { request, sender: Some(sender), opened: std::time::Instant::now() });
        Some(receiver)
    }

    pub fn pending_replies(&self) -> Vec<super::replies::PendingReply> {
        self.asks.iter().filter_map(|a| {
            let reply = self.replies.get(&a.row)?;
            let details = self.reply_details(&reply.request)?;
            Some(super::replies::PendingReply {
                ask_id: u32::try_from(a.row).ok()?, run_id: self.run_id, details,
                denial_reason_supported: reply.request.protocol.is_none(),
                remaining_secs: chorus_core::replies::REPLY_WAIT_SECS.saturating_sub(reply.opened.elapsed().as_secs()) as u32,
                blocked_reason: (!reply.available()).then(|| if reply.sender.is_none() {
                    "Reply attempted or returned to Raw. Waiting for the agent; no automatic resend.".into()
                } else if reply.late_answer() {
                    "The question has moved to Raw. Send as a message closes it there and sends your answers to the agent.".into()
                } else { "Reply channel expired or disconnected. Answer the agent in Raw.".into() }),
                late_answer: reply.late_answer(),
            })
        }).collect()
    }

    fn turn_for(&self, turn: Option<&str>) -> Option<i64> {
        turn.and_then(|t| self.turn_rows.get(t).copied()).or(self.newest_turn)
    }

    pub fn server_prompt(&mut self, store: &Store, turn: &str, text: &str, at: i64) {
        let Some(row) = self.turn_rows.get(turn).copied() else { return };
        if store.with(|c| c.query_row("SELECT prompt_id IS NOT NULL FROM turns WHERE id=?1", [row], |r| r.get::<_,bool>(0))).unwrap_or(true) { return; }
        let text = self.clean(text);
        let existing = crate::store::delivery::observe(store, self.run_id, &text, at);
        let prompt = match existing {
            Ok(Some(id)) => Some(id),
            Ok(None) => history::insert_prompt(store, self.session_id, Some(self.run_id), "server", &text).ok(),
            Err(_) => None,
        };
        if let Some(id) = prompt {
            let _ = store.with(|c| c.execute("UPDATE turns SET prompt_id=?2 WHERE id=?1 AND prompt_id IS NULL", rusqlite::params![row,id]));
        }
    }

    pub fn resolved_request(&mut self, store: &Store, request: &str) {
        let before = self.state();
        self.answer(store, |a| a.ask_ref.as_deref() == Some(request), "Request resolved by agent.");
        // Resolution is not evidence that an approval was granted.
        let now = crate::store::now_ms();
        let _ = self.tracker.apply(&AgentEvent::QuestionAnswered { ask: Some(request.into()), answer: None }, now);
        self.log_activity(store, before, now);
    }

    /// The tracker's activity, and whether a NeedsAnswer is only the guess from a final `?`.
    fn state(&self) -> (Activity, bool) {
        (self.tracker.activity(), self.tracker.guessed_question())
    }

    /// One `activity_log` row when the tracker's state changed (P16, D119, D125). Several events in
    /// one payload share a time, so only the state they leave counts.
    fn log_activity(&self, store: &Store, before: (Activity, bool), at: i64) {
        let now = self.state();
        if now != before && let Err(e) = crate::store::activity_log::record(store, self.session_id, self.run_id, now.0, now.1, at) {
            eprintln!("chorus: activity log for session {}: {e}", self.session_id);
        }
    }

    /// Records one payload from an agent and the events it carried. The writes are done before
    /// this returns, so a prompt is durable before the agent acts on it.
    pub fn record(&mut self, store: &Store, source: &str, raw: &Value, events: &[AgentEvent], now_ms: i64) {
        let before = self.state();
        if self.transcript.is_none()
            && let Some(path) = raw.get("transcript_path").and_then(Value::as_str).filter(|p| p.len() <= 1024 && std::path::Path::new(p).is_absolute())
        {
            self.transcript = Some(path.to_owned());
            let _ = history::set_run_transcript(store, self.run_id, path);
        }
        let body = compact_for_log(&self.clean_value(raw));
        let _ = history::record_event(store, self.session_id, Some(self.run_id), source, hook_event_name(raw).as_deref(), &body);
        for event in events {
            let changes = self.tracker.apply(event, now_ms);
            for change in changes {
                self.apply_change(store, change, now_ms);
            }
            self.apply_detail(store, event);
        }
        self.track_subagent(store, raw, now_ms);
        self.log_activity(store, before, now_ms);
        if let Some(plan) = chorus_core::progress::claude_plan(raw, &self.plan) {
            self.progress_sequence += 1;
            let key = raw.get("tool_use_id").and_then(Value::as_str).map(str::to_owned)
                .unwrap_or_else(|| format!("task-{}", self.progress_sequence));
            self.progress(store, raw.get("prompt_id").and_then(Value::as_str), &key, plan, now_ms);
        }
    }

    fn apply_change(&mut self, store: &Store, change: TurnChange, now_ms: i64) {
        match change {
            TurnChange::Opened { key, turn, prompt } => {
                let prompt_row = prompt
                    .filter(|p| !p.trim().is_empty())
                    .and_then(|p| {
                        let text = self.clean(&p);
                        // Shared delivery already persisted this prompt; consume its echo once.
                        match crate::store::delivery::observe(store, self.run_id, &text, now_ms) {
                            Ok(Some(id)) => Some(id),
                            Ok(None) => {
                                // A sub-agent's hand-back is its report, not the user's words: it
                                // counts only when this session launched an agent with that id.
                                let handback = chorus_core::subagents::handback(&text).is_some_and(|h| {
                                    crate::store::subagents::handed_back(store, self.session_id, &h.agent_id, &h.report, now_ms).unwrap_or(false)
                                });
                                let source = if handback { "subagent" } else { self.prompt_source };
                                history::insert_prompt(store, self.session_id, Some(self.run_id), source, &text).ok()
                            }
                            Err(_) => None,
                        }
                    });
                if let Ok(row) = history::open_turn(store, self.session_id, Some(self.run_id), turn.as_deref(), prompt_row) {
                    self.turns.insert(key, row);
                    if let Some(t) = turn {
                        self.turn_rows.insert(t, row);
                    }
                    self.newest_turn = Some(row);
                }
            }
            TurnChange::Closed { key, end, message } => {
                let Some(row) = self.turns.remove(&key) else { return };
                let message = message.map(|m| self.clean(&m));
                let _ = history::close_turn(store, row, end.as_str(), message.as_deref());
                // Every skill estimate in the turn has ended now; keep the clean ones (16-4, K8).
                if let Err(e) = crate::store::step_runs::persist_turn(store, self.session_id, self.run_id, row, end) {
                    eprintln!("chorus: step times for turn {row}: {e}");
                }
                // Asks still open when their turn ends: nothing answered them through a channel.
                let answer = match end {
                    chorus_core::activity::TurnEnd::Interrupted => "turn interrupted",
                    chorus_core::activity::TurnEnd::Lost => "run ended",
                    _ => "no answer seen",
                };
                for ask in self.asks.iter().filter(|a| a.turn_row == Some(row)) {
                    let _ = history::answer_ask(store, ask.row, answer);
                }
                self.asks.retain(|a| a.turn_row != Some(row));
                self.replies.retain(|id, _| self.asks.iter().any(|a| a.row == *id));
            }
        }
    }

    /// Settles a question answered as a message after its hold ended (D112).
    pub fn answer_late(&mut self, store: &Store, ask_row: i64, answer: &str) {
        let answer = self.clean(answer);
        self.answer(store, |a| a.row == ask_row, &answer);
    }

    fn answer(&mut self, store: &Store, pick: impl Fn(&OpenAsk) -> bool, answer: &str) {
        if let Some(i) = self.asks.iter().position(pick) {
            let ask = self.asks.remove(i);
            self.replies.remove(&ask.row);
            let _ = history::answer_ask(store, ask.row, answer);
        }
    }

    fn apply_detail(&mut self, store: &Store, event: &AgentEvent) {
        match event {
            AgentEvent::ToolStarted { turn, call, tool, target } => {
                // PreToolUse precedes permission checks. A second Read starting must not
                // discard the first Read's still-held permission request.
                let target = target.as_deref().map(|t| self.clean(t));
                if let Ok(row) = history::tool_started(store, self.session_id, self.turn_for(turn.as_deref()), call.as_deref(), tool, target.as_deref()) {
                    match call {
                        Some(c) => {
                            self.tools.insert(c.clone(), row);
                        }
                        None => self.unnamed_tools.push((tool.clone(), row)),
                    }
                }
            }
            AgentEvent::ToolFinished { turn, call, tool, target, failed } => {
                self.answer(store, |a| a.kind == "approval" && a.tool.as_deref() == Some(tool)
                    && chorus_core::replies::finished_approval(a.ask_ref.as_deref(), call.as_deref(), a.target.as_deref(), target.as_deref()),
                    if *failed { "tool failed; approval outcome not observed" } else { "allowed" });
                let row = call.as_ref().and_then(|c| self.tools.remove(c)).or_else(|| {
                    let i = self.unnamed_tools.iter().position(|(t, _)| t == tool)?;
                    Some(self.unnamed_tools.remove(i).1)
                });
                let row = match row {
                    Some(r) => Some(r),
                    // Seen only finishing (hooks started mid-call): record it whole.
                    None => {
                        let target = target.as_deref().map(|t| self.clean(t));
                        history::tool_started(store, self.session_id, self.turn_for(turn.as_deref()), call.as_deref(), tool, target.as_deref()).ok()
                    }
                };
                if let Some(r) = row {
                    let target = target.as_deref().map(|t| self.clean(t));
                    let _ = history::tool_finished(store, r, *failed, target.as_deref());
                }
            }
            AgentEvent::ApprovalAsked { turn, ask, tool, target } => {
                let subject = self.clean(&match target {
                    Some(t) => format!("{tool}: {t}"),
                    None => tool.clone(),
                });
                let turn_row = self.turn_for(turn.as_deref());
                if let Ok(row) = history::open_ask(store, self.session_id, turn_row, "approval", ask.as_deref(), &subject) {
                    self.asks.push(OpenAsk { row, kind: "approval", ask_ref: ask.clone(), tool: Some(tool.clone()), target: target.clone(), turn_row });
                }
            }
            AgentEvent::ApprovalAnswered { ask, allowed } => {
                let answer = if *allowed { "allowed" } else { "rejected" };
                self.answer(store, |a| a.kind == "approval" && (ask.is_none() || a.ask_ref == *ask), answer);
            }
            AgentEvent::QuestionAsked { turn, ask, question } => {
                let turn_row = self.turn_for(turn.as_deref());
                if let Ok(row) = history::open_ask(store, self.session_id, turn_row, "question", ask.as_deref(), &self.clean(question)) {
                    self.asks.push(OpenAsk { row, kind: "question", ask_ref: ask.clone(), tool: None, target: None, turn_row });
                }
            }
            AgentEvent::QuestionAnswered { ask, answer } => {
                let text = answer.as_deref().map(|a| self.clean(a)).unwrap_or_else(|| "answered".into());
                self.answer(store, |a| a.kind == "question" && (ask.is_none() || a.ask_ref == *ask), &text);
            }
            _ => {}
        }
    }

    /// The run ended: its open turns are lost.
    pub fn run_ended(&mut self, store: &Store) {
        let before = self.state();
        self.replies.clear();
        let now = crate::store::now_ms();
        for change in self.tracker.run_ended() {
            self.apply_change(store, change, now);
        }
        let _ = crate::store::subagents::run_ended(store, self.run_id, now);
        self.log_activity(store, before, now);
    }

    /// Claude Code's Agent tool (P19 S1): a launch, what its PostToolUse adds, or its failure.
    fn track_subagent(&self, store: &Store, raw: &Value, now_ms: i64) {
        use chorus_core::subagents as sub;
        if let Some((_, mut l)) = sub::launch(raw) {
            l.description = self.clean(&l.description);
            l.brief = self.clean(&l.brief);
            l.result = l.result.map(|r| self.clean(&r));
            let turn = self.turn_for(raw.get("prompt_id").and_then(Value::as_str));
            if let Err(e) = crate::store::subagents::launched(store, self.session_id, self.run_id, turn, &l, now_ms) {
                eprintln!("chorus: recording a sub-agent: {e}");
            }
        } else if raw.get("hook_event_name").and_then(Value::as_str) == Some("PostToolUseFailure")
            && raw.get("tool_name").and_then(Value::as_str).is_some_and(sub::is_agent_tool)
            && let Some(id) = raw.get("tool_use_id").and_then(Value::as_str)
        {
            let _ = crate::store::subagents::failed(store, self.session_id, id, now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sessions::{self as rows, NewSession};
    use chorus_core::agent::{AgentKind, LaunchOptions};
    use chorus_core::events::from_claude_hook;
    use serde_json::json;

    #[test]
    fn progress_is_scrubbed_and_updated_in_place_and_server_prompts_are_idempotent() {
        let store=Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','codex','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r=Recorder::new(1,1,"server",Arc::new(vec![b"private-value-123".to_vec()]),Arc::new(vec![]));
        r.record(&store,"test",&json!({}),&[AgentEvent::TurnStarted{turn:Some("t".into()),prompt:None}],1);
        r.server_prompt(&store,"t","hello",2);
        r.server_prompt(&store,"t","hello",3);
        for text in ["partial", "done private-value-123"] { r.progress(&store,Some("t"),"m",chorus_core::progress::Progress::Message{text:text.into()},4); }
        let turns=history::recent_turns(&store,1,5).unwrap();
        assert_eq!(turns[0].progress.len(),1);
        assert_eq!(turns[0].prompt.as_deref(),Some("hello"));
        assert!(!serde_json::to_string(&turns).unwrap().contains("private-value-123"));
        assert_eq!(store.with(|c|c.query_row("SELECT count(*) FROM prompts",[],|r|r.get::<_,i64>(0))).unwrap(),1);
    }

    #[test]
    fn a_seeded_plan_takes_task_updates_after_a_restart() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![]));
        let step = |id: &str, text: &str, status: &str| chorus_core::progress::PlanStep { id: id.into(), text: text.into(), status: status.into() };
        r.seed_plan(vec![step("1", "Read", "completed"), step("2", "Build", "pending")]);
        r.seed_plan(vec![step("9", "Ignored", "pending")]);
        r.record(&store, "test", &json!({}), &[AgentEvent::TurnStarted { turn: Some("t".into()), prompt: None }], 1);
        let update = json!({"hook_event_name":"PostToolUse","tool_name":"TaskUpdate","tool_use_id":"u1","prompt_id":"t","tool_input":{"taskId":"2","status":"in_progress"},"tool_response":{"success":true}});
        r.record(&store, "test", &update, &from_claude_hook(&update), 2);
        let turns = history::recent_turns(&store, 1, 5).unwrap();
        let plan = turns[0].progress.iter().rev().find_map(|p| match &p.content { chorus_core::progress::Progress::Plan { steps } => Some(steps.clone()), _ => None }).unwrap();
        assert_eq!(plan.iter().map(|s| (s.text.as_str(), s.status.as_str())).collect::<Vec<_>>(), [("Read", "completed"), ("Build", "in-progress")]);
    }

    #[test]
    fn a_hand_back_counts_only_for_an_agent_this_session_launched() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![b"secret-xyz-123".to_vec()]), Arc::new(vec![]));
        let feed = |r: &mut Recorder, v: Value, t: i64| r.record(&store, "test", &v, &from_claude_hook(&v), t);
        let input = json!({"description":"Task A","prompt":"Review with secret-xyz-123","subagent_type":"general-purpose","run_in_background":true});
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"go"}), 1_000);
        feed(&mut r, json!({"hook_event_name":"PreToolUse","prompt_id":"p","tool_name":"Agent","tool_use_id":"t1","tool_input":input}), 2_000);
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"Agent","tool_use_id":"t1","tool_input":input,
            "tool_response":{"isAsync":true,"status":"async_launched","agentId":"abcdef123456"}}), 3_000);
        feed(&mut r, json!({"hook_event_name":"Stop","prompt_id":"p"}), 4_000);
        let envelope = |id: &str| format!("<agent-message from=\"{id}\">
[Subagent hand-back] Frame. The report follows:

  All done.
</agent-message>");
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"q","prompt":envelope("zzzzzz999999")}), 5_000);
        feed(&mut r, json!({"hook_event_name":"Stop","prompt_id":"q"}), 6_000);
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"h","prompt":envelope("abcdef123456")}), 7_000);
        let sources: Vec<String> = store.with(|c| c.prepare("SELECT source FROM prompts ORDER BY id")?.query_map([], |x| x.get(0))?.collect()).unwrap();
        assert_eq!(sources, ["hook", "hook", "subagent"]);
        let rows = crate::store::subagents::list(&store, 1).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].state.as_str(), rows[0].report.as_deref(), rows[0].background), ("reported", Some("All done."), true));
        assert!(!rows[0].brief.contains("secret-xyz-123"), "the brief is scrubbed");
    }

    #[test]
    fn a_task_update_bumps_the_plan_version_without_an_activity_change() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![]));
        let feed = |r: &mut Recorder, v: Value, t: i64| r.record(&store, "test", &v, &from_claude_hook(&v), t);
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"go"}), 1_000);
        assert_eq!((r.activity(), r.plan_version(), r.glance()), (Activity::Working, 0, None));
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"TaskCreate","tool_use_id":"c1","tool_input":{"subject":"Build"},"tool_response":{"task":{"id":"1","subject":"Build"}}}), 2_000);
        assert_eq!((r.activity(), r.plan_version()), (Activity::Working, 1));
        assert_eq!(r.glance().map(|g| (g.done, g.total)), Some((0, 1)));
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"TaskUpdate","tool_use_id":"u1","tool_input":{"taskId":"1","status":"in_progress"},"tool_response":{"success":true}}), 3_000);
        let g = r.glance().unwrap();
        assert_eq!((r.activity(), r.plan_version(), g.current.as_deref(), g.current_since_secs), (Activity::Working, 2, Some("Build"), Some(3)));
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"TaskUpdate","tool_use_id":"u2","tool_input":{"taskId":"1","status":"completed"},"tool_response":{"success":true}}), 9_000);
        let g = r.glance().unwrap();
        assert_eq!((r.activity(), r.plan_version(), g.done, g.current), (Activity::Working, 3, 1, None));
    }

    #[test]
    fn a_seeded_glance_shows_until_a_new_plan() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![]));
        let step = |id: &str, text: &str, status: &str| chorus_core::progress::PlanStep { id: id.into(), text: text.into(), status: status.into() };
        r.seed_glance(vec![step("1", "Old", "completed"), step("2", "Running", "in-progress")]);
        r.seed_glance(vec![step("9", "Ignored", "pending")]);
        let g = r.glance().unwrap();
        // Seeded: the current step is named, but Chorus didn't see it start, so it has no time.
        assert_eq!((g.done, g.total, g.current.as_deref(), g.current_since_secs), (1, 2, Some("Running"), None));
        assert_eq!(r.plan_version(), 0, "a seed is not a plan change");
        let v = json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"go"});
        r.record(&store, "test", &v, &from_claude_hook(&v), 1_000);
        let todo = json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"TodoWrite","tool_use_id":"w","tool_input":{"todos":[{"content":"New","status":"in_progress","activeForm":"Doing new"}]},"tool_response":{}});
        r.record(&store, "test", &todo, &from_claude_hook(&todo), 5_000);
        let g = r.glance().unwrap();
        assert_eq!((g.total, g.current.as_deref(), g.current_since_secs), (1, Some("New"), Some(5)));
    }

    fn skill_store() -> (Store, Recorder) {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        (store, Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![])))
    }
    /// Tool calls and turn ends are stamped with Chorus's clock, so the payloads use it too.
    fn feed_now(store: &Store, r: &mut Recorder, v: Value) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        r.record(store, "test", &v, &from_claude_hook(&v), crate::store::now_ms());
    }
    fn skill_call(r: &mut Recorder, store: &Store, id: &str, name: Option<&str>) {
        let input = name.map_or_else(|| json!({}), |n| json!({"skill": n}));
        feed_now(store, r, json!({"hook_event_name":"PreToolUse","prompt_id":"p","tool_name":"Skill","tool_use_id":id,"tool_input":input}));
        feed_now(store, r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"Skill","tool_use_id":id,"tool_input":input,"tool_response":{}}));
    }
    fn stored(store: &Store) -> Vec<(String, String)> {
        store.with(|c| c.prepare("SELECT key, source_ref FROM step_runs ORDER BY id")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).unwrap()
    }

    #[test]
    fn a_done_turn_stores_its_named_skill_estimates() {
        let (store, mut r) = skill_store();
        feed_now(&store, &mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"go"}));
        skill_call(&mut r, &store, "s1", Some("pdf"));
        // The next step starts: the first estimate ends cleanly.
        feed_now(&store, &mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"TodoWrite","tool_use_id":"w","tool_input":{"todos":[{"content":"Read","status":"in_progress","activeForm":"Reading"}]},"tool_response":{}}));
        skill_call(&mut r, &store, "s2", Some("anthropic-skills:pdf"));
        assert!(stored(&store).is_empty(), "nothing is written before the turn closes");
        // The turn ends done: the second estimate ends with it.
        feed_now(&store, &mut r, json!({"hook_event_name":"Stop","prompt_id":"p","last_assistant_message":"Done."}));
        let rows = stored(&store);
        assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["pdf", "anthropic-skills:pdf"]);
        let calls: Vec<String> = store.with(|c| c.prepare("SELECT id FROM tool_calls WHERE tool = 'Skill' ORDER BY id")?.query_map([], |r| r.get::<_, i64>(0))?.map(|x| x.map(|i| i.to_string())).collect()).unwrap();
        assert_eq!(rows.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), calls, "keyed by the call, so written once");
        let durations: Vec<i64> = store.with(|c| c.prepare("SELECT duration_ms FROM step_runs")?.query_map([], |r| r.get(0))?.collect()).unwrap();
        assert!(durations.iter().all(|&d| d >= 0));
    }

    #[test]
    fn cut_off_or_unnamed_skills_are_not_stored() {
        let (store, mut r) = skill_store();
        // An unnamed Skill call in a done turn.
        feed_now(&store, &mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"one"}));
        skill_call(&mut r, &store, "u", None);
        feed_now(&store, &mut r, json!({"hook_event_name":"Stop","prompt_id":"p","last_assistant_message":"Done."}));
        // A named one cut off by an interrupt.
        feed_now(&store, &mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"q","prompt":"two"}));
        skill_call(&mut r, &store, "i", Some("pdf"));
        std::thread::sleep(std::time::Duration::from_millis(5));
        r.record(&store, "test", &json!({}), &[AgentEvent::TurnInterrupted { turn: None }], crate::store::now_ms());
        // A named one still running when the run ends: the turn is lost.
        feed_now(&store, &mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"x","prompt":"three"}));
        skill_call(&mut r, &store, "l", Some("pdf"));
        r.run_ended(&store);
        let ends: Vec<String> = store.with(|c| c.prepare("SELECT end_reason FROM turns ORDER BY id")?.query_map([], |r| r.get(0))?.collect()).unwrap();
        assert_eq!(ends, ["done", "interrupted", "lost"]);
        assert!(stored(&store).is_empty(), "{:?}", stored(&store));
        assert!(!crate::store::step_runs::stored(&store, "skill", "2").unwrap(), "a cut-off call reads as not finished, so it can only be longer");
    }

    #[test]
    fn each_activity_change_is_logged_once() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![]));
        let feed = |r: &mut Recorder, v: Value, t: i64| r.record(&store, "test", &v, &from_claude_hook(&v), t);
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"go"}), 10);
        feed(&mut r, json!({"hook_event_name":"PreToolUse","prompt_id":"p","tool_name":"Read","tool_use_id":"a","tool_input":{"file_path":"x"}}), 20);
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"Read","tool_use_id":"a","tool_input":{"file_path":"x"},"tool_response":{}}), 30);
        // Claude Code's order: PreToolUse, then PermissionRequest, then PostToolUse once allowed.
        feed(&mut r, json!({"hook_event_name":"PreToolUse","prompt_id":"p","tool_name":"Write","tool_use_id":"b","tool_input":{"file_path":"y"}}), 40);
        feed(&mut r, json!({"hook_event_name":"PermissionRequest","prompt_id":"p","tool_name":"Write","tool_input":{"file_path":"y"}}), 45);
        feed(&mut r, json!({"hook_event_name":"PermissionRequest","prompt_id":"p","tool_name":"Write","tool_input":{"file_path":"y"}}), 47);
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"Write","tool_use_id":"b","tool_input":{"file_path":"y"},"tool_response":{}}), 50);
        feed(&mut r, json!({"hook_event_name":"PreToolUse","prompt_id":"p","tool_name":"AskUserQuestion","tool_use_id":"q","tool_input":{"questions":[{"question":"Which?","header":"h","options":[{"label":"A","description":"a"},{"label":"B","description":"b"}],"multiSelect":false}]}}), 60);
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p","tool_name":"AskUserQuestion","tool_use_id":"q","tool_input":{},"tool_response":{}}), 70);
        feed(&mut r, json!({"hook_event_name":"Stop","prompt_id":"p","last_assistant_message":"Done."}), 80);
        feed(&mut r, json!({"hook_event_name":"Notification","message":"Claude is waiting for your input"}), 90);
        r.run_ended(&store);
        let rows: Vec<(String, i64)> = store.with(|c| c.prepare("SELECT activity, at FROM activity_log WHERE run_id = 1 ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).unwrap();
        let names: Vec<&str> = rows.iter().map(|(a, _)| a.as_str()).collect();
        assert_eq!(names, ["working", "awaiting-approval", "working", "needs-answer", "working", "ready", "unknown"]);
        assert_eq!(rows[..6].iter().map(|r| r.1).collect::<Vec<_>>(), [10, 45, 50, 60, 70, 80], "each row carries its payload's time");
    }

    #[test]
    fn a_resolved_request_logs_the_return_to_work_and_a_payload_logs_its_final_state() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','codex','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "server", Arc::new(vec![]), Arc::new(vec![]));
        r.record(&store, "test", &json!({}), &[
            AgentEvent::TurnStarted { turn: Some("t".into()), prompt: None },
            AgentEvent::QuestionAsked { turn: Some("t".into()), ask: Some("r1".into()), question: "Which?".into() },
        ], 5);
        r.resolved_request(&store, "r1");
        r.resolved_request(&store, "r1");
        let rows: Vec<(String, i64)> = store.with(|c| c.prepare("SELECT activity, at FROM activity_log ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).unwrap();
        assert_eq!(rows.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["needs-answer", "working"]);
        assert_eq!(rows[0].1, 5);
    }

    #[test]
    fn a_final_question_is_logged_as_a_guess_and_a_real_one_replaces_it() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![]));
        let feed = |r: &mut Recorder, v: Value, t: i64| r.record(&store, "test", &v, &from_claude_hook(&v), t);
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p","prompt":"go"}), 10);
        feed(&mut r, json!({"hook_event_name":"Stop","prompt_id":"p","last_assistant_message":"Shall I commit it?"}), 20);
        feed(&mut r, json!({"hook_event_name":"Notification","message":"Claude is waiting for your input"}), 30);
        r.record(&store, "test", &json!({}), &[AgentEvent::QuestionAsked { turn: None, ask: Some("q".into()), question: "Which?".into() }], 40);
        let rows: Vec<(String, bool, i64)> = store.with(|c| c.prepare("SELECT activity, guessed, at FROM activity_log ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()).unwrap();
        let rows: Vec<(&str, bool, i64)> = rows.iter().map(|(a, g, t)| (a.as_str(), *g, *t)).collect();
        assert_eq!(rows, [("working", false, 10), ("needs-answer", true, 20), ("needs-answer", false, 40)], "the idle notice changes nothing");
    }

    #[test]
    fn concurrent_image_reads_keep_each_approval_available() {
        let store = Store::in_memory();
        store.with(|c| c.execute_batch("INSERT INTO sessions(id,name,agent,cwd,state,cols,rows,created_at) VALUES(1,'test','claude','scratch','running',100,30,0); INSERT INTO runs(id,session_id,program,args,started_at) VALUES(1,1,'test','[]',0);")).unwrap();
        let mut r = Recorder::new(1, 1, "hook", Arc::new(vec![]), Arc::new(vec![]));
        let permission = |path: &str| json!({"hook_event_name":"PermissionRequest","tool_name":"Read","tool_input":{"file_path":path}});
        let a = permission("1.png");
        r.record(&store, "test", &a, &from_claude_hook(&a), 1);
        let _receiver_a = r.hold_reply(&store, &a).unwrap();
        let pre = json!({"hook_event_name":"PreToolUse","tool_name":"Read","tool_use_id":"second","tool_input":{"file_path":"2.png"}});
        r.record(&store, "test", &pre, &from_claude_hook(&pre), 2);
        assert_eq!(r.pending_replies().len(), 1);
        let b = permission("2.png");
        r.record(&store, "test", &b, &from_claude_hook(&b), 3);
        let _receiver_b = r.hold_reply(&store, &b).unwrap();
        assert_eq!(r.pending_replies().len(), 2);
        let post = json!({"hook_event_name":"PostToolUse","tool_name":"Read","tool_use_id":"second","tool_input":{"file_path":"2.png"}});
        r.record(&store, "test", &post, &from_claude_hook(&post), 4);
        let pending = r.pending_replies();
        assert_eq!(pending.len(), 1);
        assert!(serde_json::to_string(&pending[0].details).unwrap().contains("1.png"));
    }

    #[test]
    fn hook_payloads_become_history_with_secrets_scrubbed() {
        let store = Store::in_memory();
        let id = rows::insert(
            &store,
            &NewSession {
                name: "t",
                agent: AgentKind::Claude,
                cwd: "C:\\w",
                credential_id: None,
                credential_env: None,
                cols: 80,
                rows: 24,
                options: &LaunchOptions::default(),
                agent_session_id: None,
                provider_id: None,
                description: None,
                project_id: None,
                worktree_id: None,
                routing: None,
            },
        )
        .unwrap();
        let run = rows::start_run(&store, &rows::NewRun { session_id: id, pid: None, program: "claude.exe", args: &[], cli_version: None, resumed: false }).unwrap();
        let secret = b"s3cr3t-value-123456".to_vec();
        let mut r = Recorder::new(id, run, "hook", Arc::new(vec![secret]), Arc::new(chorus_core::scrub::builtin_patterns()));
        let feed = |r: &mut Recorder, v: Value, t: i64| {
            let events = from_claude_hook(&v);
            r.record(&store, "claude-hook", &v, &events, t);
        };
        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p1","prompt":"use key s3cr3t-value-123456 please"}), 1);
        feed(&mut r, json!({"hook_event_name":"PermissionRequest","prompt_id":"p1","tool_name":"Write","tool_input":{"file_path":"a.txt"}}), 2);
        assert_eq!(r.activity(), Activity::AwaitingApproval);
        feed(&mut r, json!({"hook_event_name":"PreToolUse","prompt_id":"p1","tool_name":"Write","tool_use_id":"t1","tool_input":{"file_path":"a.txt"}}), 3);
        feed(&mut r, json!({"hook_event_name":"PostToolUse","prompt_id":"p1","tool_name":"Write","tool_use_id":"t1","tool_input":{"file_path":"a.txt"},"tool_response":{"ok":true}}), 4);
        feed(&mut r, json!({"hook_event_name":"Stop","prompt_id":"p1","last_assistant_message":"Wrote a.txt."}), 5);
        assert_eq!(r.activity(), Activity::Ready);

        let turns = history::recent_turns(&store, id, 5).unwrap();
        assert_eq!(turns.len(), 1);
        let t = &turns[0];
        assert_eq!(t.prompt.as_deref(), Some("use key [REDACTED-CREDENTIAL] please"));
        assert_eq!((t.end_reason.as_deref(), t.final_message.as_deref()), (Some("done"), Some("Wrote a.txt.")));
        assert_eq!((t.tools.len(), t.tools[0].finished), (1, true));
        assert_eq!((t.asks[0].subject.as_str(), t.asks[0].answer.as_deref()), ("Write: a.txt", Some("allowed")));
        let logged: String = store.with(|c| c.query_row("SELECT group_concat(body, ' ') FROM agent_events", [], |r| r.get(0))).unwrap();
        assert!(!logged.contains("s3cr3t-value-123456") && !logged.contains("tool_response"));

        feed(&mut r, json!({"hook_event_name":"UserPromptSubmit","prompt_id":"p2","prompt":"next"}), 6);
        r.run_ended(&store);
        assert_eq!(history::recent_turns(&store, id, 5).unwrap()[1].end_reason.as_deref(), Some("lost"));
    }
}
