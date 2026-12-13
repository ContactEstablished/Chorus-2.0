-- The checks a coordinator's run_checks runs in an agent's worktree, in order. Only the user edits
-- them (Settings → Projects); a coordinator can't choose what Chorus executes.
-- IF NOT EXISTS: a dev build made between two P19 commits created this table in 0036 (L92).
CREATE TABLE IF NOT EXISTS project_checks (
  id           INTEGER PRIMARY KEY,
  project_id   INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  position     INTEGER NOT NULL,
  name         TEXT    NOT NULL,
  command      TEXT    NOT NULL,
  timeout_secs INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS project_checks_by_project ON project_checks (project_id, position);
