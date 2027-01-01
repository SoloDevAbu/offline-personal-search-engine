// Persistent, consent-scoped work list. No idle scanner, model or OCR thread.
use super::*;
use crate::{
    ocr::{FLAG, PROFILE, Reading},
    process::Process,
};
use rusqlite::{Connection, Transaction};
use std::{
    sync::{OnceLock, Weak, atomic::AtomicBool},
    thread::{self, JoinHandle},
};

// Keep the extension disjunction inside the correlated lookup. Flattening
// ocr_eligible into the outer range can scan every image for every window.
const DISCOVER: &str = "INSERT OR IGNORE INTO ocr_jobs(file)
    SELECT id FROM files WHERE id>? AND id<=?
    AND EXISTS(SELECT 1 FROM ocr_eligible WHERE id=files.id)";

#[derive(Serialize, Debug)]
pub struct OcrStatus {
    pub enabled: bool,
    pub raster: bool,
    pub scans: bool,
    pub roots: Vec<i64>,
    pub state: String,
    pub discovering: bool,
    pub pending: usize,
    pub completed: usize,
}
#[derive(Deserialize)]
#[serde(tag = "action")]
pub enum OcrAction {
    Enable {
        roots: Vec<i64>,
        raster: bool,
        scans: bool,
    },
    Disable,
    Pause,
    Resume,
    Cancel,
    Retry {
        id: i64,
    },
}

pub(super) fn status(db: &Connection) -> Result<OcrStatus> {
    let sql =
        "SELECT enabled,raster,scans,state,cursor IS NOT NULL,pending,completed FROM ocr_config";
    let mut s = db.prepare_cached(sql)?.query_row([], |r| {
        Ok(OcrStatus {
            enabled: r.get(0)?,
            raster: r.get(1)?,
            scans: r.get(2)?,
            state: r.get(3)?,
            discovering: r.get(4)?,
            pending: r.get(5)?,
            completed: r.get(6)?,
            roots: vec![],
        })
    })?;
    if s.enabled {
        s.roots = db
            .prepare_cached("SELECT location FROM ocr_roots ORDER BY location")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>>>()?;
        if s.state == "Running" && !s.discovering && s.pending == 0 {
            s.state = "Ready".into()
        }
    }
    Ok(s)
}
pub(super) fn queue_disable(tx: &Transaction) -> Result<()> {
    optional::queue(tx, "sem_ocr")?;
    optional::queue(tx, "ocr_all")?;
    tx.execute_batch("DROP TRIGGER IF EXISTS ocr_invalid;DROP TRIGGER IF EXISTS ocr_link;DROP TRIGGER IF EXISTS ocr_unlink;
    DELETE FROM ocr_roots;
    UPDATE ocr_config SET enabled=0,state='Off',cursor=NULL,profile=''")?;
    Ok(())
}

#[derive(Default)]
struct Slot {
    running: bool,
    again: bool,
    handle: Option<JoinHandle<()>>,
}
#[derive(Default)]
pub(super) struct Background {
    engine: OnceLock<Weak<Engine>>,
    pub(super) running: AtomicBool,
    shutdown: AtomicBool,
    slot: Mutex<Slot>,
}
impl Background {
    pub(super) fn wake(&self) {
        if !self.running.load(Ordering::Acquire) || self.shutdown.load(Ordering::Acquire) {
            return;
        }
        let Some(owner) = self.engine.get().cloned() else {
            return;
        };
        let mut slot = self.slot.lock().unwrap();
        if self.shutdown.load(Ordering::Acquire) {
            return;
        }
        if slot.running {
            slot.again = true;
            return;
        }
        slot.again = false;
        slot.handle = thread::Builder::new()
            .name("recognition".into())
            .spawn(move || {
                let Some(engine) = owner.upgrade() else {
                    return;
                };
                loop {
                    if engine.recognize_pending().is_err() {
                        let _ = engine.ocr_control(OcrAction::Pause);
                    }
                    engine.notify_ocr();
                    let mut slot = engine.ocr.slot.lock().unwrap();
                    if !std::mem::take(&mut slot.again)
                        || engine.ocr.shutdown.load(Ordering::Acquire)
                    {
                        slot.running = false;
                        return;
                    }
                }
            })
            .ok();
        slot.running = slot.handle.is_some();
    }
    pub(super) fn close(&self) {
        self.shutdown.store(true, Ordering::Release);
        let handle = self.slot.lock().unwrap().handle.take();
        if let Some(h) = handle {
            let _ = h.join();
        }
    }
}
struct JobInfo {
    file: i64,
    job: i64,
    path: PathBuf,
    identity: String,
    stamp: i64,
    size: i64,
    spec: live::Spec,
    pdf: bool,
    remaining: usize,
    status: String,
}
enum Next {
    Seeded,
    Job(Box<JobInfo>),
    End,
}
impl Engine {
    pub(super) fn start_recognition(self: &Arc<Self>) -> Result<()> {
        self.ocr
            .engine
            .set(Arc::downgrade(self))
            .map_err(|_| Error::InvalidQuery)?;
        let mut db = self.db.lock().unwrap();
        let state = status(db.connection())?;
        if state.enabled {
            let tx = db.transaction()?;
            if tx.execute(
                "UPDATE ocr_config SET cursor=0,profile=? WHERE profile!=?",
                (PROFILE, PROFILE),
            )? > 0
            {
                tx.execute("DELETE FROM ocr_jobs", [])?;
            }
            tx.commit()?;
            self.ocr.running.store(
                matches!(state.state.as_str(), "Running" | "Ready"),
                Ordering::Release,
            );
            self.ocr.wake();
            self.meaning.wake();
        }
        Ok(())
    }
    pub fn ocr_control(&self, action: OcrAction) -> Result<()> {
        use OcrAction::*;
        let _change = self.privacy_change()?;
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let prior = status(&tx)?;
        match action {
            Enable {
                roots,
                raster,
                scans,
            } => {
                if roots.is_empty()
                    || roots.len() > 128
                    || !(raster || scans)
                    || !tx.query_row("SELECT cap>0 FROM settings", [], |r| r.get::<_, bool>(0))?
                {
                    return Err(Error::InvalidQuery);
                }
                let narrowed = (prior.raster && !raster)
                    || (prior.scans && !scans)
                    || prior.roots.iter().any(|id| !roots.contains(id));
                tx.execute("DELETE FROM ocr_roots", [])?;
                for id in roots {
                    if tx.execute(
                        "INSERT INTO ocr_roots SELECT id FROM locations WHERE enabled AND id=?",
                        [id],
                    )? != 1
                    {
                        return Err(Error::InvalidQuery);
                    }
                }
                tx.execute("UPDATE ocr_config SET enabled=1,raster=?,scans=?,profile=?,state='Running',cursor=0",(raster,scans,PROFILE))?;
                tx.execute_batch(storage::OCR_ENABLED)?;
                if prior.enabled {
                    if narrowed {
                        optional::queue(&tx, "ocr_filter")?;
                    }
                    // OCR may survive under an overlapping owner that lacks
                    // semantic consent. Queue its vector purge before release.
                    // Rediscover retained OCR newly covered by both permissions.
                    if super::meaning::status(&tx)?.state != "Off" {
                        if narrowed {
                            optional::queue(&tx, "sem_filter")?;
                        }
                        tx.execute("UPDATE sem_config SET cursor=0", [])?;
                    }
                }
            }
            Disable => queue_disable(&tx)?,
            _ if !prior.enabled => return Err(Error::InvalidQuery),
            Pause => {
                tx.execute("UPDATE ocr_config SET state='Paused'", [])?;
            }
            Cancel => {
                optional::queue(&tx, "ocr_cancel")?;
                tx.execute_batch("UPDATE ocr_config SET state='Cancelled',cursor=NULL")?;
            }
            Resume => {
                if prior.state == "Unavailable" {
                    tx.execute("UPDATE ocr_jobs SET status='Pending' WHERE status IN ('Worker unavailable','Model unavailable')",[])?;
                }
                tx.execute("UPDATE ocr_config SET state='Running',cursor=CASE WHEN state='Cancelled' THEN 0 ELSE cursor END",[])?;
            }
            Retry { id } => {
                if prior.state == "Cancelled" {
                    return Err(Error::InvalidQuery);
                }
                tx.execute("DELETE FROM ocr_jobs WHERE file=?", [id])?;
                if tx.execute(
                    "INSERT INTO ocr_jobs(file) SELECT id FROM ocr_eligible WHERE id=?",
                    [id],
                )? == 0
                {
                    return Err(Error::InvalidQuery);
                }
            }
        }
        let run = tx.query_row("SELECT state='Running' FROM ocr_config", [], |r| r.get(0))?;
        tx.commit()?;
        self.ocr.running.store(run, Ordering::Release);
        drop(db);
        self.finish_optional()
    }

    fn next_recognition(&self) -> Result<Next> {
        let mut lock = self.db.lock().unwrap();
        if self.privacy_read().is_err() {
            return Ok(Next::End);
        }
        let db = lock.connection();
        let Some(cursor) = db
            .prepare_cached("SELECT cursor FROM ocr_config WHERE enabled AND state='Running'")?
            .query_row([], |r| r.get::<_, Option<i64>>(0))
            .optional()?
        else {
            return Ok(Next::End);
        };
        if let Some(after) = cursor {
            let tx = lock.transaction()?;
            let last: Option<i64> = tx.query_row(
                "SELECT max(id) FROM (SELECT id FROM files WHERE id>? ORDER BY id LIMIT 256)",
                [after],
                |r| r.get(0),
            )?;
            if let Some(last) = last {
                tx.prepare_cached(DISCOVER)?.execute((after, last))?;
            }
            tx.execute("UPDATE ocr_config SET cursor=?", [last])?;
            tx.commit()?;
            return Ok(Next::Seeded);
        }
        let next = "SELECT f.id,j.job,f.path,f.identity,f.stamp,f.size,l.id,l.generation,
         l.root,l.anchor,s.cap,s.exclusions,f.ext='pdf',f.status,
         coalesce((SELECT length(CAST(body AS BLOB)) FROM docs WHERE rowid=f.id),0),l.rules,s.patterns
         FROM ocr_jobs j INDEXED BY ocr_pending CROSS JOIN files f ON f.id=j.file CROSS JOIN links k ON k.file=j.file
         JOIN ocr_roots o ON o.location=k.location JOIN locations l ON l.id=o.location CROSS JOIN settings s
         WHERE j.status='Pending' AND l.enabled AND s.cap>0 ORDER BY j.job LIMIT 1";
        let item = db
            .prepare_cached(next)?
            .query_row([], |r| {
                let cap: usize = r.get(10)?;
                Ok(JobInfo {
                    file: r.get(0)?,
                    job: r.get(1)?,
                    path: path(r.get(2)?),
                    identity: r.get(3)?,
                    stamp: r.get(4)?,
                    size: r.get(5)?,
                    spec: live::Spec {
                        id: r.get(6)?,
                        epoch: r.get(7)?,
                        root: path(r.get(8)?),
                        anchor: r.get(9)?,
                        cap,
                        rules: Filters::from_row(r, 11, 15)?,
                        images: false,
                        data: self.file.parent().unwrap().into(),
                    },
                    pdf: r.get(12)?,
                    status: r.get(13)?,
                    remaining: cap.saturating_sub(r.get(14)?).min(256 << 10),
                })
            })
            .optional()?;
        Ok(item.map_or(Next::End, |job| Next::Job(Box::new(job))))
    }

    fn recognize_pending(&self) -> Result<()> {
        let mut last = Instant::now();
        let mut process = None;
        let mut budget = 0;
        while self.ocr.running.load(Ordering::Acquire) && !self.ocr.shutdown.load(Ordering::Acquire)
        {
            let Ok(privacy) = self.privacy_read() else {
                break;
            };
            let revision = self.revision.load(Ordering::Acquire);
            let stop = || {
                self.privacy_verify(privacy).is_err()
                    || self.revision.load(Ordering::Acquire) != revision
                    || self.ocr.shutdown.load(Ordering::Acquire)
            };
            let Some(_turn) = self.policy.enter(Work::Ocr, stop) else {
                break;
            };

            if last.elapsed() > Duration::from_millis(250) {
                self.notify_ocr();
                last = Instant::now();
            }
            let item = match self.next_recognition()? {
                Next::End => break,
                Next::Seeded => {
                    thread::yield_now();
                    continue;
                }
                Next::Job(j) => j,
            };
            if stop() {
                break;
            }
            if item.remaining != budget {
                process = None;
                budget = item.remaining;
            }

            let reading = item.read(&mut process, &stop);

            if stop() {
                break;
            }
            let mut db = self.db.lock().unwrap();
            let tx = db.transaction()?;
            if stop() {
                break;
            }
            let commit="UPDATE ocr_jobs SET status=?,digest=? WHERE file=? AND job=? AND status='Pending' AND EXISTS(
              SELECT 1 FROM locations l JOIN ocr_roots o ON l.id=o.location JOIN links k USING(location)
              JOIN files f ON k.file=f.id CROSS JOIN settings s CROSS JOIN ocr_config c
              WHERE l.id=? AND l.enabled AND l.generation=? AND f.id=? AND f.path=? AND f.identity=? AND f.stamp=? AND f.size=?
              AND s.cap=? AND c.enabled AND c.state='Running' AND c.profile=?)";
            let changed = tx.prepare_cached(commit)?.execute(params![
                reading.state,
                reading.hash,
                item.file,
                item.job,
                item.spec.id,
                item.spec.epoch,
                item.file,
                key(&item.path),
                item.identity,
                item.stamp,
                item.size,
                item.spec.cap,
                PROFILE
            ])?;
            if changed != 0 {
                if !reading.text.trim().is_empty() {
                    tx.execute(
                        "INSERT INTO recognized(rowid,body) VALUES(?,?)",
                        (item.file, reading.text),
                    )?;
                }
                if matches!(
                    reading.state.as_str(),
                    "Model unavailable" | "Worker unavailable"
                ) {
                    tx.execute("UPDATE ocr_config SET state='Unavailable'", [])?;
                    self.ocr.running.store(false, Ordering::Release);
                }
                tx.commit()?;
                self.meaning.wake();
                if item.pdf {
                    self.previews.changed(item.file);
                }
                self.bump([true, item.pdf, !item.pdf, false, false, false, false]);
            }
        }
        Ok(())
    }
}

impl JobInfo {
    fn read(&self, process: &mut Option<Process<Reading>>, stop: &impl Fn() -> bool) -> Reading {
        let failure = |msg: &str| Reading {
            state: msg.into(),
            hash: String::new(),
            text: String::new(),
            init_us: 0,
        };
        let unavailable = || failure("Unavailable");
        if self.remaining == 0 {
            return failure("Text limit");
        }
        if self.size > crate::pdf::INPUT as i64 {
            return failure("Input too large");
        }
        if self.status.ends_with("|Protected") {
            return failure("Protected");
        }
        if !self.spec.available() {
            return unavailable();
        }
        let Ok(Some(m)) = self.spec.inspect(&self.path) else {
            return unavailable();
        };
        if !m.is_file()
            || m.len() as i64 != self.size
            || identity(&m) != self.identity
            || stamp(&m) != self.stamp
            || !stable(&self.path, &m)
        {
            return unavailable();
        }
        let Some(file) = crate::extract::open(&self.path, &self.identity) else {
            return unavailable();
        };
        if process.as_ref().is_some_and(|p| p.expired(m.len(), 16, 30)) {
            *process = None;
        }
        if process.is_none() {
            *process = Process::new(FLAG, Some(self.remaining), 2 * 1024 * 1024);
        }
        let Some(p) = process.as_mut() else {
            return failure("Worker unavailable");
        };
        let reply = p.request(
            file,
            m.len(),
            self.pdf,
            if self.pdf { 25 } else { 10 },
            stop,
        );
        let Some(reply) = reply else {
            *process = None;
            return failure("Recognition failed");
        };
        if reply.text.len() > self.remaining
            || reply.hash.len() != 64
            || reply.state.len() > 64
            || !self.spec.available()
            || !matches_parsed(
                &self.path,
                &m,
                &format!("IMG1|0|{}|Indexed", reply.hash),
                &|| !stop(),
            )
        {
            return failure("File changed");
        }
        reply
    }
}

impl Engine {
    // This goes straight to the trusted native clipboard handler, never IPC.
    pub fn recognized_for_copy(&self, id: i64) -> Result<String> {
        let privacy = self.privacy_read()?;
        self.authorized(id)?;
        let text=self.db.lock().unwrap().connection().query_row(
          "SELECT body FROM recognized WHERE rowid=? AND EXISTS(SELECT 1 FROM ocr_eligible WHERE id=?)",
          (id,id),|r|r.get::<_,String>(0).map(|s|s.replace('\x0c',"\n")))?;
        self.privacy_verify(privacy)?;
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn discovery_seeks_only_the_current_file_window() {
        let t = tempfile::tempdir().unwrap();
        let db = storage::Database::open(&t.path().join("index")).unwrap();
        let plan = db
            .connection()
            .prepare(&format!("EXPLAIN QUERY PLAN {}", super::DISCOVER))
            .unwrap()
            .query_map((500, 756), |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join("\n");
        assert!(plan.contains("rowid>? AND rowid<?"), "{plan}");
        assert!(!plan.contains("MULTI-INDEX OR"), "{plan}");
    }
}
