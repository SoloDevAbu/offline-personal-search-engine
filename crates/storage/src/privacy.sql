-- Version 7 treated every line, even "ext:txt", as a literal name.
-- Keep that interpretation until a user edits the global list.
ALTER TABLE settings ADD COLUMN patterns INTEGER NOT NULL DEFAULT 0;
ALTER TABLE locations ADD COLUMN rules TEXT NOT NULL DEFAULT '';
CREATE TABLE privacy_cleanup(location INTEGER PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('remove','disable','reset','filter','images')),
 cursor INTEGER NOT NULL DEFAULT 0);
CREATE TABLE optional_cleanup(kind TEXT PRIMARY KEY, after_job INTEGER NOT NULL DEFAULT 0, through_job INTEGER NOT NULL);
PRAGMA user_version=8;
