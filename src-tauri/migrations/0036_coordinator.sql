-- P19 (D143): coordinator first. A session's role, the coordinator a worker belongs to, the
-- assignments a coordinator hands out, every change to them, and its end-of-turn summaries.

ALTER TABLE sessions ADD COLUMN role TEXT NOT NULL DEFAULT 'direct' CHECK (role IN ('direct', 'coordinator', 'worker'));
ALTER TABLE sessions ADD COLUMN coordinator_id INTEGER REFERENCES sessions (id) ON DELETE SET NULL;

CREATE TABLE assignments (
  id                INTEGER PRIMARY KEY,
  coordinator_id    INTEGER NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
  -- A1, A2… within one coordinator.
  number            INTEGER NOT NULL,
  summary           TEXT    NOT NULL,
  -- Scrubbed before it is stored (it is a prompt).
  brief             TEXT    NOT NULL,
  state             TEXT    NOT NULL CHECK (state IN ('proposed', 'working', 'reported', 'verifying', 'accepted', 'needs-you', 'stopped', 'taken-over')),
  attempt           INTEGER NOT NULL DEFAULT 1,
  allowed           INTEGER NOT NULL DEFAULT 5,
  -- The agent on it now; NULL before Start.
  worker_session_id INTEGER REFERENCES sessions (id) ON DELETE SET NULL,
  -- The latest report (chorus_core::coordinator::Report as JSON), scrubbed.
  report_json       TEXT,
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL,
  UNIQUE (coordinator_id, number)
) STRICT;

CREATE INDEX assignments_by_worker ON assignments (worker_session_id);

-- Every state change, report, verdict and check run, for the board and its history.
CREATE TABLE assignment_events (
  id            INTEGER PRIMARY KEY,
  assignment_id INTEGER NOT NULL REFERENCES assignments (id) ON DELETE CASCADE,
  at            INTEGER NOT NULL,
  kind          TEXT    NOT NULL,
  from_state    TEXT,
  to_state      TEXT,
  attempt       INTEGER NOT NULL,
  -- Reasons, a note or a check result's tail, scrubbed.
  detail        TEXT
) STRICT;

CREATE INDEX assignment_events_by_assignment ON assignment_events (assignment_id, at);

-- finish_turn: the summary card, headline first.
CREATE TABLE coordinator_summaries (
  id         INTEGER PRIMARY KEY,
  session_id INTEGER NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
  headline   TEXT    NOT NULL,
  details    TEXT    NOT NULL,
  at         INTEGER NOT NULL
) STRICT;

CREATE INDEX coordinator_summaries_by_session ON coordinator_summaries (session_id, at);

-- The checks a coordinator's run_checks runs in an agent's worktree, in order. Only the user edits
-- them (Settings → Projects); a coordinator can't choose what Chorus executes.
CREATE TABLE project_checks (
  id           INTEGER PRIMARY KEY,
  project_id   INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  position     INTEGER NOT NULL,
  name         TEXT    NOT NULL,
  command      TEXT    NOT NULL,
  timeout_secs INTEGER NOT NULL
) STRICT;

CREATE INDEX project_checks_by_project ON project_checks (project_id, position);
