ALTER TABLE locations ADD COLUMN live INTEGER NOT NULL DEFAULT 0 CHECK(live IN (0,1,2));
ALTER TABLE locations ADD COLUMN live_epoch INTEGER NOT NULL DEFAULT 0;
ALTER TABLE locations ADD COLUMN last_sync INTEGER;
CREATE INDEX native_identity ON files(identity);
CREATE TRIGGER renamed AFTER UPDATE OF path ON files BEGIN
 INSERT INTO names(names,rowid,name,parent) VALUES('delete',old.id,old.name,old.parent);
 INSERT INTO names(rowid,name,parent) VALUES(new.id,new.name,new.parent);
END;
PRAGMA user_version=3;
