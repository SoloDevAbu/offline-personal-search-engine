-- Install only after consent. File and ownership changes invalidate derived
-- text before the rest of the indexing transaction becomes visible.
CREATE TRIGGER IF NOT EXISTS ocr_link AFTER INSERT ON links
 WHEN EXISTS(SELECT 1 FROM ocr_roots WHERE location=new.location) BEGIN
 INSERT OR IGNORE INTO ocr_jobs(file) SELECT id FROM ocr_eligible
 WHERE id=new.file AND (SELECT state!='Cancelled' FROM ocr_config);
END;
CREATE TRIGGER IF NOT EXISTS ocr_unlink AFTER DELETE ON links BEGIN
 DELETE FROM ocr_jobs WHERE file=old.file AND NOT EXISTS(
   SELECT 1 FROM links k JOIN ocr_roots r USING(location) WHERE k.file=old.file);
END;
CREATE TRIGGER IF NOT EXISTS ocr_invalid AFTER UPDATE OF path,indexed ON files
 WHEN new.category='image' OR new.ext='pdf' OR old.category='image' OR old.ext='pdf' BEGIN
 DELETE FROM ocr_jobs WHERE file=old.id;
 INSERT INTO ocr_jobs(file) SELECT id FROM ocr_eligible
 WHERE id=new.id AND (SELECT state!='Cancelled' FROM ocr_config);
END;
