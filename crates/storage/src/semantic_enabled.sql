-- Only installed while opted in. File replacement updates files before
-- replacing FTS text. The worker rechecks the source after commit.
CREATE TRIGGER IF NOT EXISTS sem_replace AFTER UPDATE OF indexed,path ON files BEGIN
 DELETE FROM sem_jobs WHERE file=old.id;
 INSERT INTO sem_jobs(file,ocr) SELECT new.id,0 WHERE EXISTS(SELECT 1 FROM sem_owners WHERE file=new.id);
END;
CREATE TRIGGER IF NOT EXISTS sem_link AFTER INSERT ON links BEGIN
 INSERT OR IGNORE INTO sem_jobs(file,ocr) SELECT file,ocr FROM sem_sources WHERE file=new.file;
END;
CREATE TRIGGER IF NOT EXISTS sem_unlink AFTER DELETE ON links BEGIN
 DELETE FROM sem_jobs WHERE file=old.file AND NOT EXISTS(
 SELECT 1 FROM sem_owners s WHERE s.file=old.file AND (sem_jobs.ocr=0 OR s.location IN (SELECT location FROM ocr_roots)));
END;
CREATE TRIGGER IF NOT EXISTS sem_forget AFTER DELETE ON ocr_jobs BEGIN
 DELETE FROM sem_jobs WHERE file=old.file AND ocr=1;
END;
CREATE TRIGGER IF NOT EXISTS sem_reading AFTER UPDATE OF status ON ocr_jobs BEGIN
 DELETE FROM sem_jobs WHERE file=old.file AND ocr=1;
 INSERT INTO sem_jobs(file,ocr) SELECT new.file,1 WHERE new.status!='Pending'
 AND EXISTS(SELECT 1 FROM sem_owners JOIN ocr_roots USING(location) WHERE file=new.file);
END;
