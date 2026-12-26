CREATE TABLE ocr_config(
 id INTEGER PRIMARY KEY CHECK(id=1), enabled INTEGER NOT NULL DEFAULT 0,
 raster INTEGER NOT NULL DEFAULT 1, scans INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL DEFAULT 'Off', cursor INTEGER, profile TEXT NOT NULL DEFAULT '',
 pending INTEGER NOT NULL DEFAULT 0, completed INTEGER NOT NULL DEFAULT 0);
INSERT INTO ocr_config(id) VALUES(1);
CREATE TABLE ocr_roots(location INTEGER PRIMARY KEY REFERENCES locations ON DELETE CASCADE);
CREATE TABLE ocr_jobs(
 job INTEGER PRIMARY KEY AUTOINCREMENT, file INTEGER UNIQUE NOT NULL REFERENCES files ON DELETE CASCADE,
 status TEXT NOT NULL DEFAULT 'Pending', digest TEXT);
CREATE INDEX ocr_pending ON ocr_jobs(job) WHERE status='Pending';
CREATE VIRTUAL TABLE recognized USING fts5(body,tokenize='unicode61 remove_diacritics 0');
CREATE VIEW ocr_eligible AS SELECT f.id FROM files f,ocr_config o
 WHERE o.enabled AND ((o.raster AND f.ext IN ('jpg','jpeg','png','gif','bmp','webp','tif','tiff'))
 OR (o.scans AND f.ext='pdf'))
 AND EXISTS(SELECT 1 FROM links k JOIN ocr_roots r USING(location) WHERE k.file=f.id);

CREATE TRIGGER ocr_added AFTER INSERT ON ocr_jobs BEGIN
 UPDATE ocr_config SET pending=pending+1;
END;
CREATE TRIGGER ocr_finished AFTER UPDATE OF status ON ocr_jobs WHEN new.status!=old.status BEGIN
 UPDATE ocr_config SET pending=pending+(new.status='Pending')-(old.status='Pending'),
 completed=completed+(old.status='Pending')-(new.status='Pending');
 DELETE FROM recognized WHERE rowid=new.file AND new.status='Pending';
END;
CREATE TRIGGER ocr_removed AFTER DELETE ON ocr_jobs BEGIN
 DELETE FROM recognized WHERE rowid=old.file;
 UPDATE ocr_config SET pending=pending-(old.status='Pending'), completed=completed-(old.status!='Pending');
END;
PRAGMA user_version=5;
