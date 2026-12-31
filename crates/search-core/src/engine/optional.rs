//! Grant changes and the cleanup high-water mark commit together. Readers
//! remain fenced until all markers are gone. Each pass releases the writer.
//! Newer jobs have monotonically increasing IDs, so a rebuild cannot erase
//! fresh work or chase a stream of live changes indefinitely.
use super::*;
use rusqlite::Transaction;

pub(super) fn queue(tx: &Transaction, kind: &str) -> Result<()> {
    let (table, _) = rules(kind)?;
    tx.prepare_cached(&format!(
        "INSERT OR IGNORE INTO optional_cleanup(kind,through_job)
         SELECT ?1,job FROM {table} ORDER BY job DESC LIMIT 1"
    ))?
    .execute([kind])?;
    Ok(())
}

// Never treat persisted cleanup parameters as SQL.
fn rules(kind: &str) -> Result<(&'static str, &'static str)> {
    Ok(match kind {
        "sem_all" => ("sem_jobs", "1"),
        "sem_filter" => (
            "sem_jobs",
            "NOT EXISTS(SELECT 1 FROM sem_owners s WHERE s.file=sem_jobs.file AND
                (sem_jobs.ocr=0 OR (s.location IN (SELECT location FROM ocr_roots)
                 AND EXISTS(SELECT 1 FROM ocr_eligible WHERE id=sem_jobs.file))))",
        ),
        "sem_ocr" => ("sem_jobs", "ocr=1"),
        "visual_all" => ("visual_jobs", "1"),
        "visual_filter" => (
            "visual_jobs",
            "NOT EXISTS(SELECT 1 FROM visual_owners WHERE file=visual_jobs.file)",
        ),
        "ocr_all" => ("ocr_jobs", "1"),
        "ocr_filter" => (
            "ocr_jobs",
            "NOT EXISTS(SELECT 1 FROM ocr_eligible WHERE id=ocr_jobs.file)",
        ),
        "ocr_cancel" => ("ocr_jobs", "status='Pending'"),
        _ => return Err(Error::InvalidQuery),
    })
}

fn step(tx: &Transaction) -> Result<bool> {
    // Retire OCR-derived vectors first, before OCR cascading deletes.
    let next = tx
        .prepare_cached(
            "SELECT kind,after_job,through_job FROM optional_cleanup ORDER BY kind DESC LIMIT 1",
        )?
        .query_row([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .optional()?;
    let Some((kind, after, through)) = next else {
        return Ok(false);
    };
    let (table, predicate) = rules(&kind)?;
    let end: Option<i64> = tx.prepare_cached(&format!(
        "SELECT max(job) FROM (SELECT job FROM {table} WHERE job>? AND job<=? ORDER BY job LIMIT 256)"
    ))?.query_row((after, through), |r| r.get(0))?;
    if let Some(end) = end {
        let filter = format!("{table}.job>? AND {table}.job<=? AND ({predicate})");
        // Even one large document may own thousands of vectors, each
        // with 16 lookup entries. Bound that cascade independently.
        if table == "sem_jobs"
            && tx
                .prepare_cached(&format!(
                    "DELETE FROM sem_vectors WHERE id IN (
              SELECT v.id FROM sem_jobs CROSS JOIN sem_vectors v ON v.job=sem_jobs.job
              WHERE {filter} LIMIT 256)"
                ))?
                .execute((after, end))?
                == 256
        {
            return Ok(true);
        }
        tx.prepare_cached(&format!("DELETE FROM {table} WHERE {filter}"))?
            .execute((after, end))?;
        if end < through {
            tx.execute(
                "UPDATE optional_cleanup SET after_job=? WHERE kind=?",
                (end, &kind),
            )?;
            return Ok(true);
        }
    }
    tx.execute("DELETE FROM optional_cleanup WHERE kind=?", [kind])?;
    Ok(true)
}

impl Engine {
    pub(super) fn finish_optional(&self) -> Result<()> {
        loop {
            if self.privacy.stopping.load(Ordering::Acquire) {
                return Err(Error::InvalidQuery);
            }
            let mut db = self.db.lock().unwrap();
            let tx = db.transaction()?;
            if !step(&tx)? {
                return Ok(());
            }
            tx.commit()?;
            drop(db);
            std::thread::yield_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_purge_limits_jobs_and_postings_and_preserves_later_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("foundation.sqlite");
        let mut db = Database::open(&path).unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(
            "WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<=300)
             INSERT INTO files(path,name,parent,ext,category,size,modified,stamp,identity,indexed,status)
             SELECT cast(n AS blob),'fixture','root','txt','document',1,1,1,'fixture',1,'Indexed' FROM seq;
             INSERT INTO sem_jobs(file,ocr) SELECT id,0 FROM files WHERE id<=300;
             INSERT INTO visual_jobs(file) SELECT id FROM files WHERE id<=300;
             INSERT INTO ocr_jobs(file) SELECT id FROM files WHERE id<=300;
             INSERT INTO recognized(rowid,body) SELECT file,'previous' FROM ocr_jobs;
             WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<300)
             INSERT INTO sem_vectors(job,start,end,embedding) SELECT 1,n,n+1,zeroblob(384) FROM seq;
             INSERT INTO sem_bands(code,chunk) SELECT 0,id FROM sem_vectors"
        ).unwrap();
        for kind in ["sem_all", "visual_all", "ocr_all"] {
            queue(&tx, kind).unwrap();
        }
        tx.execute_batch(
            "INSERT INTO sem_jobs(file,ocr) VALUES(301,0);
             INSERT INTO visual_jobs(file) VALUES(301);
             INSERT INTO ocr_jobs(file) VALUES(301)",
        )
        .unwrap();
        let count = |c: &rusqlite::Connection, table: &str| {
            c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, usize>(0)
            })
            .unwrap()
        };
        assert!(step(&tx).unwrap());
        assert_eq!(count(&tx, "visual_jobs"), 45);
        assert!(step(&tx).unwrap());
        assert!(step(&tx).unwrap());
        assert_eq!(count(&tx, "sem_bands"), 44);
        assert_eq!(count(&tx, "sem_jobs"), 301);
        tx.commit().unwrap();
        db.close().unwrap();
        let mut db = Database::open(&path).unwrap();
        let tx = db.transaction().unwrap();
        assert!(step(&tx).unwrap());
        tx.rollback().unwrap();
        assert_eq!(count(db.connection(), "sem_bands"), 44);
        db.close().unwrap();
        let engine = Engine::open(dir.path()).unwrap();
        assert!(engine.extensions().is_err());
        assert!(engine.search(&Query::default()).is_err());
        engine.recover_privacy().unwrap();
        assert!(engine.extensions().is_ok());
        let db = engine.db.lock().unwrap();
        for table in ["optional_cleanup", "sem_bands", "sem_vectors", "recognized"] {
            assert_eq!(count(db.connection(), table), 0);
        }
        for table in ["sem_jobs", "ocr_jobs", "visual_jobs"] {
            assert_eq!(count(db.connection(), table), 1);
            assert_eq!(
                count(db.connection(), &format!("{table} WHERE file=301")),
                1
            );
        }
    }
}
