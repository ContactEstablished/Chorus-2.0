-- D142: Engram memory is parked. 0034 shipped in a 0.2.0 build that never merged, so a database
-- may have it; this removes what it added. On a database that never had 0034 the two cancel out.
DROP TABLE project_engram_folders;
ALTER TABLE projects DROP COLUMN engram;
