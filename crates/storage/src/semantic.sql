-- No document scan during migration. The cursor and jobs are durable checkpoints.
CREATE TABLE sem_config(id INTEGER PRIMARY KEY CHECK(id=1), state TEXT NOT NULL DEFAULT 'Off',
 profile TEXT NOT NULL DEFAULT '', cursor INTEGER, pending INTEGER NOT NULL DEFAULT 0,
 completed INTEGER NOT NULL DEFAULT 0, chunks INTEGER NOT NULL DEFAULT 0, revision INTEGER NOT NULL DEFAULT 0);
INSERT INTO sem_config(id) VALUES(1);
CREATE TABLE sem_roots(location INTEGER PRIMARY KEY REFERENCES locations ON DELETE CASCADE);
CREATE TABLE sem_jobs(job INTEGER PRIMARY KEY AUTOINCREMENT,
 file INTEGER NOT NULL REFERENCES files ON DELETE CASCADE, ocr INTEGER NOT NULL,
 pos INTEGER NOT NULL DEFAULT 0, done INTEGER NOT NULL DEFAULT 0, UNIQUE(file,ocr));
CREATE INDEX sem_pending ON sem_jobs(job) WHERE done=0;
CREATE TABLE sem_vectors(id INTEGER PRIMARY KEY, job INTEGER NOT NULL REFERENCES sem_jobs ON DELETE CASCADE,
 start INTEGER NOT NULL, end INTEGER NOT NULL, embedding BLOB NOT NULL CHECK(length(embedding)=384), UNIQUE(job,start));
CREATE TABLE sem_bands(code INTEGER NOT NULL, chunk INTEGER NOT NULL REFERENCES sem_vectors ON DELETE CASCADE,
 PRIMARY KEY(code,chunk)) WITHOUT ROWID;
CREATE INDEX sem_chunk ON sem_bands(chunk);
CREATE VIEW sem_owners AS SELECT l.file,l.location FROM links l JOIN locations r ON r.id=l.location
 JOIN sem_roots s USING(location) WHERE r.enabled AND (SELECT cap>0 FROM settings);
CREATE VIEW sem_sources AS SELECT file,0 AS ocr FROM sem_owners WHERE EXISTS(SELECT 1 FROM docs WHERE rowid=file)
 UNION ALL SELECT file,1 FROM sem_owners JOIN ocr_roots USING(location)
 WHERE EXISTS(SELECT 1 FROM recognized WHERE rowid=file) AND (SELECT enabled FROM ocr_config);
CREATE TRIGGER sem_added AFTER INSERT ON sem_jobs BEGIN
 UPDATE sem_config SET pending=pending+1;
END;
CREATE TRIGGER sem_done AFTER UPDATE OF done ON sem_jobs WHEN new.done AND NOT old.done BEGIN
 UPDATE sem_config SET completed=completed+1,pending=pending-1;
END;
CREATE TRIGGER sem_deleted AFTER DELETE ON sem_jobs BEGIN
 UPDATE sem_config SET completed=completed-old.done,pending=pending-(1-old.done);
END;
CREATE TRIGGER sem_insert AFTER INSERT ON sem_vectors BEGIN
 UPDATE sem_config SET chunks=chunks+1,revision=revision+1;
END;
CREATE TRIGGER sem_remove AFTER DELETE ON sem_vectors BEGIN
 UPDATE sem_config SET chunks=chunks-1,revision=revision+1;
END;
PRAGMA user_version=6;
