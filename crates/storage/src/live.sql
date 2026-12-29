CREATE INDEX native_identity ON files(identity);
CREATE TRIGGER renamed AFTER UPDATE OF path ON files BEGIN
 INSERT INTO names(names,rowid,name,parent) VALUES('delete',old.id,old.name,old.parent);
 INSERT INTO names(rowid,name,parent) VALUES(new.id,new.name,new.parent);
END;
PRAGMA user_version=3;
