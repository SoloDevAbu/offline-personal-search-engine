CREATE TABLE settings(id INTEGER PRIMARY KEY CHECK(id=1), theme TEXT NOT NULL, cap INTEGER NOT NULL, exclusions TEXT NOT NULL, total INTEGER NOT NULL DEFAULT 0);
INSERT INTO settings VALUES(1,'System',262144,'',0);
CREATE TABLE locations(id INTEGER PRIMARY KEY AUTOINCREMENT, root BLOB UNIQUE NOT NULL,anchor TEXT NOT NULL,
 enabled INTEGER NOT NULL DEFAULT 1, state TEXT NOT NULL DEFAULT 'Queued',
 generation INTEGER NOT NULL DEFAULT 1, processed INTEGER DEFAULT 0, changed INTEGER DEFAULT 0,
 errors INTEGER DEFAULT 0, rebuild INTEGER DEFAULT 0);

CREATE TABLE files(id INTEGER PRIMARY KEY AUTOINCREMENT, path BLOB UNIQUE NOT NULL,
 name TEXT NOT NULL, parent TEXT NOT NULL, ext TEXT NOT NULL, category TEXT NOT NULL,
 size INTEGER NOT NULL, created INTEGER, modified INTEGER NOT NULL, stamp INTEGER NOT NULL,
 identity TEXT NOT NULL, indexed INTEGER NOT NULL, status TEXT NOT NULL);
CREATE INDEX filename ON files(name,id);
CREATE INDEX extension ON files(ext,modified,id);
CREATE INDEX category ON files(category,modified,id);
CREATE INDEX recent ON files(modified,id);
CREATE INDEX bytes ON files(size,id);
CREATE TABLE links(location INTEGER REFERENCES locations ON DELETE CASCADE,
 file INTEGER REFERENCES files ON DELETE CASCADE, PRIMARY KEY(location,file)) WITHOUT ROWID;
CREATE INDEX owners ON links(file);

CREATE VIRTUAL TABLE names USING fts5(name,parent,content='files',tokenize='trigram');
CREATE VIRTUAL TABLE docs USING fts5(body,tokenize='unicode61 remove_diacritics 0');
CREATE TRIGGER added AFTER INSERT ON files BEGIN
 INSERT INTO names(rowid,name,parent) VALUES(new.id,new.name,new.parent);
 UPDATE settings SET total=total+1;
END;
CREATE TRIGGER removed AFTER DELETE ON files BEGIN
 INSERT INTO names(names,rowid,name,parent) VALUES('delete',old.id,old.name,old.parent);
 DELETE FROM docs WHERE rowid=old.id;
 UPDATE settings SET total=total-1;
END;
CREATE TRIGGER unlinked AFTER DELETE ON links WHEN NOT EXISTS(SELECT 1 FROM links WHERE file=old.file) BEGIN
 DELETE FROM files WHERE id=old.file;
END;
PRAGMA user_version=2;
