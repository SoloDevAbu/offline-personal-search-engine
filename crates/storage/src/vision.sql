-- Visual consent and work are independent of text indexing and recognition.
CREATE TABLE visual_config(id INTEGER PRIMARY KEY CHECK(id=1),state TEXT NOT NULL DEFAULT 'Off',
 profile TEXT NOT NULL DEFAULT '',cursor INTEGER,pending INTEGER NOT NULL DEFAULT 0,
 indexed INTEGER NOT NULL DEFAULT 0,failed INTEGER NOT NULL DEFAULT 0,revision INTEGER NOT NULL DEFAULT 0);
INSERT INTO visual_config(id) VALUES(1);
CREATE TABLE visual_roots(location INTEGER PRIMARY KEY REFERENCES locations ON DELETE CASCADE);
CREATE TABLE visual_jobs(job INTEGER PRIMARY KEY AUTOINCREMENT,
 file INTEGER NOT NULL UNIQUE REFERENCES files ON DELETE CASCADE,
 status TEXT NOT NULL DEFAULT 'Pending', embedding BLOB CHECK(length(embedding)=512));
CREATE INDEX visual_ready ON visual_jobs(file) WHERE embedding IS NOT NULL;
CREATE INDEX visual_pending ON visual_jobs(job) WHERE status='Pending';
CREATE TABLE visual_bands(code INTEGER NOT NULL,chunk INTEGER NOT NULL REFERENCES visual_jobs(file) ON DELETE CASCADE,
 PRIMARY KEY(code,chunk)) WITHOUT ROWID;
CREATE INDEX visual_chunk ON visual_bands(chunk);
CREATE VIEW visual_owners AS SELECT k.file,k.location FROM links k JOIN visual_roots v USING(location)
 JOIN locations l ON l.id=k.location WHERE l.enabled AND (SELECT images FROM settings);
CREATE VIEW visual_eligible AS SELECT id FROM files WHERE ext IN ('jpg','jpeg','png','gif','bmp','tif','tiff','webp')
 AND EXISTS(SELECT 1 FROM visual_owners WHERE file=files.id);
CREATE TRIGGER visual_added AFTER INSERT ON visual_jobs BEGIN
 UPDATE visual_config SET pending=pending+1;
END;
CREATE TRIGGER visual_finished AFTER UPDATE OF status ON visual_jobs WHEN old.status='Pending' BEGIN
 UPDATE visual_config SET pending=pending-1,indexed=indexed+(new.embedding IS NOT NULL),
 failed=failed+(new.embedding IS NULL),revision=revision+1;
END;
CREATE TRIGGER visual_removed AFTER DELETE ON visual_jobs BEGIN
 UPDATE visual_config SET pending=pending-(old.status='Pending'),indexed=indexed-(old.embedding IS NOT NULL),
 failed=failed-(old.status!='Pending' AND old.embedding IS NULL),revision=revision+1;
END;
PRAGMA user_version=7;
