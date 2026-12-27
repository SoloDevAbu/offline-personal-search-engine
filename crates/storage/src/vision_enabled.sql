CREATE TRIGGER IF NOT EXISTS visual_replace AFTER UPDATE OF indexed,path ON files BEGIN
 DELETE FROM visual_jobs WHERE file=old.id;
 INSERT INTO visual_jobs(file) SELECT id FROM visual_eligible WHERE id=new.id;
END;
CREATE TRIGGER IF NOT EXISTS visual_link AFTER INSERT ON links BEGIN
 INSERT OR IGNORE INTO visual_jobs(file) SELECT id FROM visual_eligible WHERE id=new.file;
END;
CREATE TRIGGER IF NOT EXISTS visual_unlink AFTER DELETE ON links BEGIN
 DELETE FROM visual_jobs WHERE file=old.file AND NOT EXISTS(SELECT 1 FROM visual_owners WHERE file=old.file);
END;
