-- P19 S1: Claude Code's own sub-agents (its Agent tool), recorded from the tool's hooks. A report
-- arrives either in the foreground tool's result or as a background agent's hand-back prompt,
-- matched by agent_id; a hand-back whose id isn't here is treated as an ordinary prompt.
CREATE TABLE subagents (
  id          INTEGER PRIMARY KEY,
  session_id  INTEGER NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
  run_id      INTEGER REFERENCES runs (id) ON DELETE SET NULL,
  turn_id     INTEGER REFERENCES turns (id) ON DELETE SET NULL,
  tool_use_id TEXT    NOT NULL,
  agent_id    TEXT,
  description TEXT    NOT NULL,
  brief       TEXT    NOT NULL,
  agent_type  TEXT,
  model       TEXT,
  background  INTEGER NOT NULL DEFAULT 0,
  state       TEXT    NOT NULL DEFAULT 'working' CHECK (state IN ('working', 'reported', 'failed', 'stopped')),
  report      TEXT,
  started_at  INTEGER NOT NULL,
  ended_at    INTEGER,
  UNIQUE (session_id, tool_use_id)
) STRICT;

CREATE INDEX subagents_by_agent ON subagents (session_id, agent_id);
