-- D141: Engram memory, per project. NULL until Chorus has asked `engram state` about the project's
-- folder once (existing projects start as their folder is); new projects are added with 0 (off).
ALTER TABLE projects ADD COLUMN engram INTEGER CHECK (engram IN (0, 1));

-- The folders Engram was turned on for, when they aren't just the project's own folder (a folder
-- holding several Claude projects). None listed means the project's folder.
CREATE TABLE project_engram_folders (
  project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
  folder     TEXT    NOT NULL,
  PRIMARY KEY (project_id, folder)
) STRICT;
