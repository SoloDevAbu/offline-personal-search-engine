//! One opt-in worker. Only committed extracted text enters the encoder.
use super::*;
use rusqlite::{Connection, Transaction};
use semantic::{Model, PROFILE};
use std::{
    sync::{Condvar, OnceLock, Weak, atomic::AtomicBool},
    thread::{self, JoinHandle},
};

#[derive(Deserialize)]
#[serde(tag = "action")]
pub enum SemanticAction {
    Enable { roots: Vec<i64> },
    Disable,
    Pause,
    Resume,
    Rebuild,
    Clear,
}

#[derive(Debug, Serialize)]
pub struct SemanticStatus {
    pub state: String,
    pub roots: Vec<i64>,
    pub pending: usize,
    pub completed: usize,
    pub chunks: usize,
    pub revision: u64,
    pub discovering: bool,
}
pub(super) fn status(db: &Connection) -> Result<SemanticStatus> {
    let mut state = db
        .prepare_cached(
            "SELECT state,pending,completed,chunks,revision,cursor IS NOT NULL FROM sem_config",
        )?
        .query_row([], |r| {
            Ok(SemanticStatus {
                state: r.get(0)?,
                pending: r.get(1)?,
                completed: r.get(2)?,
                chunks: r.get(3)?,
                revision: r.get(4)?,
                discovering: r.get(5)?,
                roots: vec![],
            })
        })?;
    if state.state != "Off" {
        state.roots = db
            .prepare_cached("SELECT location FROM sem_roots ORDER BY location")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_>>()?;
        if state.state == "Running" && state.pending == 0 && !state.discovering {
            state.state = "Ready".into()
        }
    }
    Ok(state)
}
pub(super) fn queue_disable(tx: &Transaction) -> Result<()> {
    optional::queue(tx, "sem_all")?;
    tx.execute_batch("DROP TRIGGER IF EXISTS sem_replace;DROP TRIGGER IF EXISTS sem_link;
 DROP TRIGGER IF EXISTS sem_unlink;DROP TRIGGER IF EXISTS sem_forget;DROP TRIGGER IF EXISTS sem_reading;
 DELETE FROM sem_roots;UPDATE sem_config SET state='Off',profile='',cursor=NULL,revision=revision+1")
}

#[derive(Default)]
pub(super) struct Slot {
    thread: Option<JoinHandle<()>>,
    pub(super) active: bool,
    work: bool,
    closing: bool,
}
pub(super) struct Background<M = Model> {
    pub(super) owner: OnceLock<Weak<Engine>>,
    pub(super) slot: Mutex<Slot>,
    pub(super) ready: Condvar,
    pub(super) running: AtomicBool,
    pub(super) epoch: AtomicU64,
    model: Mutex<Option<(Arc<M>, Instant)>>,
    pub(super) foreground: Mutex<()>,
}

impl<M> Default for Background<M> {
    fn default() -> Self {
        Self {
            owner: Default::default(),
            slot: Default::default(),
            ready: Default::default(),
            running: Default::default(),
            epoch: Default::default(),
            model: Default::default(),
            foreground: Default::default(),
        }
    }
}
pub(super) trait Encoder: Send + Sync + Sized + 'static {
    const NAME: &'static str;
    const ERROR: &'static str;
    const IDLE: Duration;
    fn load(engine: &Engine) -> std::io::Result<Self>;
    fn run(engine: &Engine, epoch: u64) -> Result<()>;
}
impl Encoder for Model {
    const NAME: &'static str = "passages";
    const ERROR: &'static str = "UPDATE sem_config SET state='Unavailable' WHERE state='Running'";
    const IDLE: Duration = Duration::from_secs(20);
    fn load(engine: &Engine) -> std::io::Result<Self> {
        Self::load(&engine.model_file)
    }
    fn run(engine: &Engine, epoch: u64) -> Result<()> {
        engine.index_passages(epoch)
    }
}
impl<M: Encoder> Background<M> {
    pub(super) fn model(&self, epoch: u64) -> Result<Arc<M>> {
        let mut loaded = self.model.lock().unwrap();
        if self.epoch.load(Ordering::Acquire) != epoch {
            return Err(Error::InvalidQuery);
        }
        let model = if let Some((m, _)) = &*loaded {
            m.clone()
        } else {
            let engine = self
                .owner
                .get()
                .and_then(Weak::upgrade)
                .ok_or(Error::InvalidQuery)?;
            Arc::new(M::load(&engine).map_err(|_| Error::InvalidQuery)?)
        };
        *loaded = Some((model.clone(), Instant::now()));
        Ok(model)
    }
    pub(super) fn encode<V>(
        &self,
        epoch: u64,
        stop: &impl Fn() -> bool,
        encode: impl FnOnce(&M) -> Option<V>,
    ) -> Option<V> {
        let _guard = self.foreground.lock().unwrap();
        if stop() || !self.slot.lock().unwrap().active {
            return None;
        }
        let model = self.model(epoch).ok()?;
        {
            let _slot = self.slot.lock().unwrap();
            self.ready.notify_one();
        }
        if stop() {
            return None;
        }
        encode(&model)
    }

    pub(super) fn resident(&self) -> bool {
        self.model.try_lock().map_or(true, |m| m.is_some())
    }
    pub(super) fn release_idle(&self) {
        if let Ok(mut m) = self.model.try_lock()
            && m.as_ref()
                .is_some_and(|(model, _)| Arc::strong_count(model) == 1)
        {
            m.take();
        }
    }
    pub(super) fn wake(&self) {
        if self.running.load(Ordering::Acquire) {
            self.slot.lock().unwrap().work = true;
            self.ready.notify_one();
        }
    }
    pub(super) fn configure(self: &Arc<Self>, enabled: bool, running: bool) -> Result<()> {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        self.running.store(running, Ordering::Release);
        let mut slot = self.slot.lock().unwrap();
        if slot.closing {
            return Err(Error::InvalidQuery);
        }
        slot.active = enabled;
        slot.work = running;
        if !enabled {
            self.model.lock().unwrap().take();
        }
        if enabled && slot.thread.is_none() {
            let state = self.clone();
            slot.thread = Some(
                thread::Builder::new()
                    .name(M::NAME.into())
                    .spawn(move || state.run())
                    .map_err(|_| Error::InvalidQuery)?,
            );
        }
        self.ready.notify_one();
        Ok(())
    }
    pub(super) fn close(&self) {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        self.running.store(false, Ordering::Release);
        let thread = {
            let mut slot = self.slot.lock().unwrap();
            slot.closing = true;
            slot.thread.take()
        };
        self.ready.notify_one();
        if let Some(h) = thread {
            let _ = h.join();
        }
        self.model.lock().unwrap().take();
    }
    fn run(&self) {
        let mut slot = self.slot.lock().unwrap();
        loop {
            if slot.closing || !slot.active {
                slot.thread.take();
                return;
            }
            if !std::mem::take(&mut slot.work) {
                let remaining = {
                    let mut loaded = self.model.lock().unwrap();
                    let time = loaded
                        .as_ref()
                        .map(|(_, t)| M::IDLE.saturating_sub(t.elapsed()));
                    if time == Some(Duration::ZERO) {
                        loaded.take();
                        Some(Duration::ZERO)
                    } else {
                        time
                    }
                };
                if remaining == Some(Duration::ZERO) {
                    drop(slot);
                    if let Some(engine) = self.owner.get().and_then(Weak::upgrade) {
                        engine.notify_ocr();
                    }
                    slot = self.slot.lock().unwrap();
                    continue;
                }
                slot = if let Some(t) = remaining {
                    self.ready.wait_timeout(slot, t).unwrap().0
                } else {
                    self.ready.wait(slot).unwrap()
                };
                continue;
            }
            drop(slot);
            if let Some(engine) = self.owner.get().and_then(Weak::upgrade) {
                let epoch = self.epoch.load(Ordering::Acquire);
                if M::run(&engine, epoch).is_err() {
                    let db = engine.db.lock().unwrap();
                    if self.epoch.load(Ordering::Acquire) == epoch {
                        self.running.store(false, Ordering::Release);
                        let _ = db.connection().execute(M::ERROR, []);
                    }
                }
                engine.notify_ocr();
            }
            slot = self.slot.lock().unwrap();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // A worker can hold the last strong handle. Never join ourselves here.
        self.meaning.slot.lock().unwrap().closing = true;
        self.meaning.ready.notify_one();
        self.vision.slot.lock().unwrap().closing = true;
        self.vision.ready.notify_one();
    }
}

impl Engine {
    // Explicit measurement only. dbstat visits index pages, so use an independent reader.
    pub fn semantic_bytes(&self) -> Result<u64> {
        Database::reader(&self.file)?.connection().query_row("SELECT coalesce(sum(pgsize),0) FROM dbstat WHERE aggregate=1 AND (name GLOB 'sem_*' OR name GLOB 'sqlite_autoindex_sem_*')",[],|r|r.get(0))
    }
    pub(super) fn start_meaning(self: &Arc<Self>) -> Result<()> {
        self.meaning.owner.get_or_init(|| Arc::downgrade(self));
        let mut db = self.db.lock().unwrap();
        let state = status(db.connection())?;
        if state.state != "Off" {
            let tx = db.transaction()?;
            if tx.execute(
                "UPDATE sem_config SET cursor=0,profile=?1 WHERE profile!=?1",
                [PROFILE],
            )? > 0
            {
                tx.execute("DELETE FROM sem_jobs", [])?;
            }
            tx.execute_batch(storage::SEMANTIC_ENABLED)?;
            tx.commit()?;
            self.meaning
                .configure(true, matches!(state.state.as_str(), "Running" | "Ready"))?;
        }
        Ok(())
    }
    pub fn semantic_control(self: &Arc<Self>, action: SemanticAction) -> Result<()> {
        use SemanticAction::*;
        let _change = self.privacy_change()?;
        self.meaning.owner.get_or_init(|| Arc::downgrade(self));
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let state = status(&tx)?;
        match action {
            Disable | Clear => queue_disable(&tx)?,
            Enable { roots } => {
                if roots.is_empty()
                    || roots.len() > 128
                    || !tx.query_row("SELECT cap>0 FROM settings", [], |r| r.get::<_, bool>(0))?
                {
                    return Err(Error::InvalidQuery);
                }
                for id in &roots {
                    if tx.execute("INSERT OR IGNORE INTO sem_roots SELECT id FROM locations WHERE id=? AND enabled",[id])?==0 && !state.roots.contains(id){return Err(Error::InvalidQuery)}
                }
                for id in state.roots {
                    if !roots.contains(&id) {
                        tx.execute("DELETE FROM sem_roots WHERE location=?", [id])?;
                        optional::queue(&tx, "sem_filter")?;
                    }
                }
                tx.execute(
                    "UPDATE sem_config SET state='Running',profile=?,cursor=0,revision=revision+1",
                    [PROFILE],
                )?;
                tx.execute_batch(storage::SEMANTIC_ENABLED)?;
            }
            _ if state.state == "Off" => return Err(Error::InvalidQuery),
            Pause => {
                tx.execute("UPDATE sem_config SET state='Paused'", [])?;
            }
            Resume => {
                tx.execute("UPDATE sem_config SET state='Running'", [])?;
            }
            Rebuild => {
                optional::queue(&tx, "sem_all")?;
                tx.execute_batch(
                    "UPDATE sem_config SET state='Running',cursor=0,revision=revision+1",
                )?;
            }
        }
        let state: String = tx.query_row("SELECT state FROM sem_config", [], |r| r.get(0))?;
        tx.commit()?;
        self.meaning.configure(state != "Off", state == "Running")?;
        drop(db);
        self.cancel_search();
        self.finish_optional()
    }

    fn index_passages(&self, epoch: u64) -> Result<()> {
        let bg = &self.meaning;
        let Ok(privacy) = self.privacy_read() else {
            return Ok(());
        };
        let stop = || {
            !bg.running.load(Ordering::Acquire)
                || bg.epoch.load(Ordering::Acquire) != epoch
                || self.privacy_verify(privacy).is_err()
        };
        let mut source = None;
        let mut notify = Instant::now();
        let reader = Database::reader(&self.file)?;
        while !stop() {
            let Some(_turn) = self.policy.enter(Work::Semantic, stop) else {
                break;
            };

            if notify.elapsed() >= Duration::from_millis(400) {
                self.notify_ocr();
                notify = Instant::now();
            }
            let item = {
                let mut lock = self.db.lock().unwrap();
                if stop() {
                    return Ok(());
                }
                let tx = lock.transaction()?;
                let cursor: Option<i64> =
                    tx.query_row("SELECT cursor FROM sem_config", [], |r| r.get(0))?;
                if let Some(cursor) = cursor {
                    let end:Option<i64>=tx.query_row("SELECT max(id) FROM (SELECT id FROM files WHERE id>? ORDER BY id LIMIT 256)",[cursor],|r|r.get(0))?;
                    if let Some(end) = end {
                        tx.execute("INSERT OR IGNORE INTO sem_jobs(file,ocr) SELECT id,0 FROM files WHERE id>? AND id<=?
           AND EXISTS(SELECT 1 FROM sem_owners WHERE file=files.id)
           AND EXISTS(SELECT 1 FROM docs WHERE rowid=files.id)",(cursor,end))?;
                        tx.execute("INSERT OR IGNORE INTO sem_jobs(file,ocr) SELECT id,1 FROM files WHERE id>? AND id<=?
           AND EXISTS(SELECT 1 FROM sem_owners JOIN ocr_roots USING(location) WHERE file=files.id)
           AND EXISTS(SELECT 1 FROM recognized WHERE rowid=files.id)",(cursor,end))?;
                    }
                    tx.execute("UPDATE sem_config SET cursor=?", [end])?;
                    tx.commit()?;
                    drop(lock);
                    thread::yield_now();
                    continue;
                }
                tx.query_row(
                    "SELECT job,file,ocr,pos FROM sem_jobs WHERE done=0 ORDER BY job LIMIT 1",
                    [],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, bool>(2)?,
                            r.get::<_, usize>(3)?,
                        ))
                    },
                )
                .optional()?
            };
            let Some((job, id, ocr, mut pos)) = item else {
                break;
            };
            // A job ID is never reused. Keep at most one bounded extracted
            // body between batches instead of rereading it for every window.
            let body = match source.take() {
                Some((previous,body)) if previous==job=>body,
                _=>reader.connection().query_row("SELECT CASE WHEN ?2 THEN (SELECT body FROM recognized WHERE rowid=?1) ELSE (SELECT body FROM docs WHERE rowid=?1) END
       WHERE EXISTS(SELECT 1 FROM sem_sources WHERE file=?1 AND ocr=?2) AND EXISTS(SELECT 1 FROM sem_jobs WHERE job=?3)",
       (id,ocr,job),|r|r.get::<_,String>(0)).optional()?.unwrap_or_default(),
            };
            if stop() {
                break;
            }
            let mut batch = Vec::with_capacity(4);
            if pos < body.len() {
                let model = bg.model(epoch)?;
                for _ in 0..4 {
                    let Some(piece) = model.tokenizer.next(&body, pos) else {
                        pos = body.len();
                        break;
                    };
                    let Some(vector) = model.encode(&piece.ids, &stop) else {
                        return Ok(());
                    };
                    batch.push((piece.start, piece.end, vector));
                    pos = piece.next;
                    if self.policy.busy() {
                        break;
                    }
                }
            }
            let mut lock = self.db.lock().unwrap();
            if stop() {
                break;
            }
            let tx = lock.transaction()?;
            // All source mutations and consent changes retire the old unique job
            // in the writer transaction, even if path, mtime and length are reused.
            if tx.execute(
                "UPDATE sem_jobs SET pos=?,done=? WHERE job=? AND done=0 AND EXISTS(
          SELECT 1 FROM sem_sources WHERE file=sem_jobs.file AND ocr=sem_jobs.ocr)",
                (pos, pos >= body.len(), job),
            )? != 0
            {
                if pos < body.len() {
                    source = Some((job, body));
                }
                for (a, b, v) in batch {
                    storage::search::store_vector(&tx, job, a, b, &v)?;
                }
            } else {
                tx.execute("DELETE FROM sem_jobs WHERE job=?", [job])?;
            }
            tx.commit()?;
            drop(lock);
        }
        Ok(())
    }

    pub(super) fn semantic_search(
        &self,
        latest: &Arc<AtomicU64>,
        serial: u64,
        q: &Query,
    ) -> std::result::Result<Page, String> {
        let started = Instant::now();
        let query = storage::search::semantic_prompt(q)?;
        let bg = &self.meaning;
        let epoch = bg.epoch.load(Ordering::Acquire);
        let revision = self.revision.load(Ordering::Acquire);
        let cancelled = || {
            latest.load(Ordering::Acquire) != serial
                || bg.epoch.load(Ordering::Acquire) != epoch
                || self.revision.load(Ordering::Acquire) != revision
        };
        let _guard = bg.foreground.lock().unwrap();
        if cancelled() {
            return Err("Cancelled".into());
        }
        if !bg.slot.lock().unwrap().active {
            return Err("Enable semantic search in Settings first.".into());
        }
        let result = (|| {
            let model = bg
                .model(epoch)
                .map_err(|_| "Semantic model unavailable. Verify the installed resources.")?;
            // Arm idle eviction even when indexing is paused.
            {
                let _slot = bg.slot.lock().unwrap();
                bg.ready.notify_one();
            }
            let v = model
                .embed(&query.prompt, &cancelled)
                .ok_or("Use a shorter description (up to 254 word pieces).")?;
            let db = Database::reader(&self.file).map_err(|_| "Cannot open the semantic index.")?;
            let latest = latest.clone();
            db.connection()
                .progress_handler(1000, Some(move || latest.load(Ordering::Acquire) != serial));
            let mut page = query
                .search(&db, &v, q.offset, &cancelled)
                .map_err(|_| "Unable to read the semantic index.")?;
            page.ms = started.elapsed().as_secs_f64() * 1000.;
            Ok(page)
        })();
        if cancelled() {
            Err("Cancelled".into())
        } else {
            result
        }
    }
}
