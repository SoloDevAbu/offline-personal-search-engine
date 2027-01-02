mod optional;
mod privacy;
use privacy::Filters;
pub use privacy::{Inventory, Maintenance, maintenance_message};
mod resources;
mod scopes;
use resources::{Policy, Work};
pub use resources::{ResourceMode, ResourcePreferences, Resources};
mod meaning;
mod vision;
pub use meaning::{SemanticAction, SemanticStatus};
pub use vision::VisualStatus;
mod preview;
pub use preview::{MediaChunk, Preview, PreviewRequest, Section};
mod recognition;
pub use recognition::{OcrAction, OcrStatus};
mod upgrade;
pub use upgrade::{PdfAction, Upgrade};
mod changes;
mod live;
use crate::extract::*;
pub use live::{LiveConfig, LiveMetrics};
use rusqlite::{Error, OptionalExtension, Result, params};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use storage::{
    Database, Entry, key, path,
    search::{Page, Query},
};
use walkdir::WalkDir;

#[derive(Debug, Serialize)]
pub struct Location {
    pub id: i64,
    pub root: String,
    pub enabled: bool,
    pub state: String,
    pub processed: i64,
    pub changed: i64,
    pub errors: i64,
    pub live: &'static str,
    pub pending: Option<usize>,
    pub last_sync: Option<i64>,
}
#[derive(Debug, Serialize)]
pub struct Snapshot {
    pub privacy: u64,
    pub interrupted: bool,
    pub resources: Resources,
    pub semantic: SemanticStatus,
    pub visual: VisualStatus,
    pub ocr: OcrStatus,
    pub pdf: Upgrade,
    pub preview: u64,
    pub sequence: u64,
    pub updates: [u64; 7],
    pub locations: Vec<Location>,
    pub total: i64,
    pub bytes: u64,
    pub theme: String,
    pub cap: usize,
    pub images: bool,
    pub exclusions: String,
}
#[derive(Deserialize, Copy, Clone)]
pub enum Action {
    Pause,
    Resume,
    Cancel,
    Disable,
    Enable,
    Remove,
    Rescan,
    Rebuild,
    Clear,
    Watch,
    Unwatch,
    PauseWatch,
}
/// Path-free startup errors suitable for the desktop's native alert.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    InUse,
    Unavailable,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InUse => "This search index is already open. Switch to the running app or close it before trying again.",
            Self::Unavailable => "Cannot open the local search index. Check the app data folder permissions and available disk space, then try again.",
        })
    }
}
impl std::error::Error for OpenError {}

pub struct Engine {
    privacy: privacy::Fence,
    model_file: PathBuf,
    meaning: Arc<meaning::Background>,
    vision: Arc<meaning::Background<semantic::visual::Clip>>,
    policy: Policy,
    thumbnails: Mutex<()>,

    previews: preview::Service,
    ocr: recognition::Background,
    upgrade: Mutex<Upgrade>,
    db: Mutex<Database>,
    reader: Mutex<Database>,
    file: PathBuf,
    latest: Arc<AtomicU64>,
    launcher: Arc<AtomicU64>,
    sequence: AtomicU64,
    revision: AtomicU64,
    worker: Mutex<()>,
    indexing: Mutex<()>,
    scopes: Arc<scopes::Scopes>,
    updates: Mutex<[u64; 7]>,
    live: std::sync::OnceLock<live::Live>,
    // Fields drop in declaration order. Release ownership after connections and
    // workers, including when the last Arc is held by a background operation.
    _profile_lock: fs::File,
}
struct Job {
    id: i64,
    root: PathBuf,
    anchor: String,
    generation: i64,
    rebuild: bool,
    cap: usize,
    images: bool,
    rules: Filters,
}
impl Engine {
    pub fn open(dir: &Path) -> std::result::Result<Self, OpenError> {
        Self::open_with_model(dir, crate::model_path().unwrap_or_default())
    }
    pub fn open_with_model(
        dir: &Path,
        model_file: PathBuf,
    ) -> std::result::Result<Self, OpenError> {
        fs::create_dir_all(dir).map_err(|_| OpenError::Unavailable)?;
        let dir = dir.canonicalize().map_err(|_| OpenError::Unavailable)?;
        // The file stays in place. Only the OS lock denotes ownership. Never
        // delete it on exit or a concurrent opener could lock a different inode.
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("profile.lock"))
            .map_err(|_| OpenError::Unavailable)?;
        lock.try_lock().map_err(|err| match err {
            fs::TryLockError::WouldBlock => OpenError::InUse,
            fs::TryLockError::Error(_) => OpenError::Unavailable,
        })?;
        Self::open_owned(dir.join("foundation.sqlite"), model_file, lock)
            .map_err(|_| OpenError::Unavailable)
    }
    fn open_owned(file: PathBuf, model_file: PathBuf, lock: fs::File) -> Result<Self> {
        let db = Database::open(&file)?;
        db.connection().execute_batch("UPDATE locations SET state='Interrupted' WHERE state IN ('Queued','Indexing','Cancelling'); CREATE TEMP TABLE seen(id INTEGER PRIMARY KEY)")?;
        let privacy = privacy::Fence::default();
        if privacy::pending(db.connection())? {
            privacy.failed.store(true, Ordering::Release);
            privacy.epoch.store(1, Ordering::Release);
        }
        Ok(Self {
            _profile_lock: lock,
            privacy,
            model_file,
            meaning: Default::default(),
            vision: Default::default(),
            policy: Default::default(),
            thumbnails: Default::default(),

            previews: Default::default(),
            reader: Mutex::new(Database::reader(&file)?),
            upgrade: Default::default(),
            ocr: Default::default(),
            file,
            db: Mutex::new(db),
            latest: Arc::default(),
            launcher: Arc::default(),
            sequence: AtomicU64::new(0),
            revision: AtomicU64::new(0),
            worker: Mutex::new(()),
            indexing: Mutex::new(()),
            scopes: Arc::default(),
            updates: Mutex::default(),
            live: Default::default(),
        })
    }
    /// Check the real index at startup without opening another WAL connection.
    /// Explicit diagnostics still exercise a separate open/close.
    pub fn readiness(&self, version: String) -> Result<crate::Diagnostics, crate::Failure> {
        let mut db = self.db.lock().map_err(|_| crate::Failure::SQLite)?;
        crate::check_fts(&mut db, version)
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        let lock = self.db.lock().unwrap();
        let c = lock.connection();
        let locations = c
            .prepare_cached(
                "SELECT id,root,enabled,state,processed,changed,errors,live,live_epoch,last_sync FROM locations ORDER BY id",
            )?
            .query_map([], |r| {
                let (live,pending)=self.watch_status(r.get(0)?, r.get(7)?, r.get(8)?);
                Ok(Location {
                    live,pending,last_sync:r.get(9)?,
                    id: r.get(0)?,
                    root: path(r.get(1)?).to_string_lossy().into_owned(),
                    enabled: r.get(2)?,
                    state: r.get(3)?,
                    processed: r.get(4)?,
                    changed: r.get(5)?,
                    errors: r.get(6)?,
                })
            })?
            .collect::<Result<_>>()?;
        let bytes = [self.file.clone(), self.file.with_extension("sqlite-wal")]
            .iter()
            .filter_map(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .sum();
        c.query_row(
            "SELECT total,theme,cap,exclusions,images FROM settings",
            [],
            |r| {
                Ok(Snapshot {
                    privacy: self.privacy.epoch.load(Ordering::Acquire),
                    interrupted: self.privacy.failed.load(Ordering::Acquire),
                    resources: self.resources(),
                    semantic: meaning::status(c)?,
                    visual: vision::status(c)?,
                    ocr: recognition::status(c)?,
                    pdf: *self.upgrade.lock().unwrap(),
                    updates: *self.updates.lock().unwrap(),
                    preview: self.previews.version.load(Ordering::Acquire),
                    sequence: self.sequence.fetch_add(1, Ordering::Relaxed),
                    locations,
                    bytes,
                    total: r.get(0)?,
                    theme: r.get(1)?,
                    cap: r.get(2)?,
                    exclusions: r.get(3)?,
                    images: r.get(4)?,
                })
            },
        )
    }
    pub fn add(&self, root: &Path) -> Result<i64> {
        let _guard = self
            .privacy
            .serial
            .try_lock()
            .map_err(|_| Error::InvalidQuery)?;
        self.privacy_read()?;
        if !root
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !unsafe_entry(&m))
        {
            return Err(Error::InvalidQuery);
        }
        let root = root.canonicalize().map_err(|_| Error::InvalidQuery)?;
        if root.parent().is_none()
            || root.starts_with(self.file.parent().unwrap())
            || excluded(&root, "")
            || root.ancestors().skip(1).any(|p| {
                p.file_name().is_some_and(|n| {
                    matches!(
                        n.to_string_lossy().to_lowercase().as_str(),
                        ".ssh"
                            | ".aws"
                            | ".gnupg"
                            | ".git"
                            | ".kube"
                            | "node_modules"
                            | "appdata"
                            | "windows"
                            | "system"
                    )
                })
            })
        {
            return Err(Error::InvalidQuery);
        }
        let db = self.db.lock().unwrap();
        let c = db.connection();
        if c.query_row("SELECT count(*) FROM locations", [], |r| {
            r.get::<_, usize>(0)
        })? >= 128
        {
            return Err(Error::InvalidQuery);
        }
        let anchor = identity(&root.symlink_metadata().map_err(|_| Error::InvalidQuery)?);
        c.execute(
            "INSERT INTO locations(root,anchor) VALUES(?,?)",
            (key(&root), anchor),
        )?;
        Ok(c.last_insert_rowid())
    }
    pub fn configure(&self, theme: &str, cap: usize, rules: &str) -> Result<()> {
        self.configure_images(theme, cap, rules, None)
    }
    pub fn configure_images(
        &self,
        theme: &str,
        cap: usize,
        rules: &str,
        analysis: Option<bool>,
    ) -> Result<()> {
        if cap > 2 * 1024 * 1024
            || rules.len() > 4096
            || !matches!(theme, "System" | "Light" | "Dark")
        {
            return Err(Error::InvalidQuery);
        }
        let _change = self.privacy_change()?;
        let rules = rules.to_lowercase();
        let mut lock = self.db.lock().unwrap();
        let tx = lock.transaction()?;
        let (old, previous_cap) = tx.query_row("SELECT images,cap FROM settings", [], |r| {
            Ok((r.get::<_, bool>(0)?, r.get::<_, usize>(1)?))
        })?;
        // Moving to zero content also clears analysis. Explicit opt-in at
        // zero remains possible independently after that privacy transition.
        let images = if cap == 0 && previous_cap > 0 {
            false
        } else {
            analysis.unwrap_or(old)
        };
        let prior: String = tx.query_row("SELECT exclusions FROM settings", [], |r| r.get(0))?;
        if prior != rules {
            Self::validate_exclusions(&rules).map_err(|_| Error::InvalidQuery)?;
            tx.execute("UPDATE settings SET patterns=1", [])?;
        }
        if previous_cap != cap || prior != rules {
            privacy::queue(
                &tx,
                None,
                previous_cap != cap,
                privacy::relaxed(&prior, &rules),
            )?;
        }
        let stop_semantic = cap == 0 && meaning::status(&tx)?.state != "Off";
        if stop_semantic {
            meaning::queue_disable(&tx)?;
        }
        let stop_ocr = cap == 0 && recognition::status(&tx)?.enabled;
        if stop_ocr {
            recognition::queue_disable(&tx)?;
        }
        let stop_vision = !images && vision::status(&tx)?.state != "Off";
        if stop_vision {
            vision::queue_disable(&tx)?;
        }
        if images != old {
            tx.execute_batch("UPDATE locations SET live_epoch=live_epoch+1 WHERE enabled;
             UPDATE locations SET generation=generation+1,state='Queued',processed=0,changed=0,errors=0 WHERE enabled AND state='Indexing'")?;
            if !images {
                tx.execute(
                    "INSERT INTO privacy_cleanup(location,kind) VALUES(0,'images')",
                    [],
                )?;
            }
        }
        tx.execute(
            "UPDATE settings SET theme=?,cap=?,exclusions=?,images=?",
            (theme, cap, rules, images),
        )?;
        tx.commit()?;
        if stop_vision {
            self.vision.configure(false, false)?;
        }
        if stop_semantic {
            self.meaning.configure(false, false)?;
        }
        if stop_ocr {
            self.ocr.running.store(false, Ordering::Release);
            self.bump([true, true, true, false, false, false, false]);
        }
        if images != old {
            let mut progress = self.upgrade.lock().unwrap();
            progress.reset_cursor();
            self.bump([true, false, true, false, false, false, false]);
        }
        drop(lock);
        self.finish_privacy()?;
        self.signal();
        self.ocr.wake();
        self.meaning.wake();
        self.vision.wake();
        Ok(())
    }
    fn signal(&self) {
        self.previews.revoke();
        self.revision.fetch_add(1, Ordering::Release);
        self.policy.signal();
    }
    pub fn control(&self, id: i64, op: Action) -> Result<()> {
        if matches!(op, Action::Remove | Action::Disable | Action::Clear) {
            return self.remove_scope(id, op);
        }
        let _control = self
            .privacy
            .serial
            .try_lock()
            .map_err(|_| Error::InvalidQuery)?;
        self.privacy_read()?;
        let mut lock = self.db.lock().unwrap();
        let tx = lock.transaction()?;
        let sql = match op {
            Action::Watch => {
                "UPDATE locations SET live=1,live_epoch=live_epoch+1 WHERE enabled AND id=?"
            }
            Action::PauseWatch => {
                "UPDATE locations SET live=2,live_epoch=live_epoch+1 WHERE enabled AND live=1 AND id=?"
            }
            Action::Unwatch => "UPDATE locations SET live=0,live_epoch=live_epoch+1 WHERE id=?",
            Action::Remove | Action::Disable | Action::Clear => unreachable!(),
            Action::Pause => {
                "UPDATE locations SET state='Paused',generation=generation+1 WHERE id=? AND state IN ('Queued','Indexing')"
            }
            Action::Cancel => {
                "UPDATE locations SET state=CASE WHEN state='Indexing' THEN 'Cancelling' ELSE 'Cancelled' END,generation=generation+1 WHERE id=?"
            }
            Action::Rebuild => {
                "UPDATE locations SET state='Queued',generation=generation+1,rebuild=1 WHERE enabled AND id=?"
            }
            Action::Enable => {
                "UPDATE locations SET state='Queued',generation=generation+1,enabled=1 WHERE id=?"
            }
            Action::Resume | Action::Rescan => {
                "UPDATE locations SET state='Queued',generation=generation+1 WHERE enabled AND id=?"
            }
        };
        tx.execute(sql, [id])?;
        tx.commit()?;
        drop(lock);
        self.refresh_live()?;
        self.signal();
        self.ocr.wake();
        self.meaning.wake();
        self.vision.wake();
        Ok(())
    }
    pub fn extensions(&self) -> Result<Vec<String>> {
        let reader = self.reader.lock().unwrap();
        reader
            .connection()
            .progress_handler(0, None::<fn() -> bool>);
        let epoch = self.privacy_read()?;
        let values = reader.extensions()?;
        self.privacy_verify(epoch)?;
        Ok(values)
    }
    pub fn cancel_search(&self) {
        self.latest.fetch_add(1, Ordering::SeqCst);
        self.launcher.fetch_add(1, Ordering::SeqCst);
    }
    pub fn search(&self, q: &Query) -> Result<Page, String> {
        let serial = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        self.run_search(&self.latest, serial, q)
    }
    // IPC delivery and blocking-pool scheduling can reorder requests. Odd
    // values retire only their corresponding even request and older work.
    pub fn cancel_request(&self, request: u64) {
        if let Some(serial) = request.checked_mul(2) {
            self.latest.fetch_max(serial + 1, Ordering::AcqRel);
        }
    }
    pub fn search_request(&self, request: u64, q: &Query) -> Result<Page, String> {
        self.scoped(&self.latest, request, q)
    }
    pub fn launcher_request(&self, request: u64, q: &Query) -> Result<Page, String> {
        self.scoped(&self.launcher, request, q)
    }
    pub fn cancel_launcher(&self, request: u64) {
        if let Some(serial) = request.checked_mul(2) {
            self.launcher.fetch_max(serial + 1, Ordering::AcqRel);
        }
    }
    fn scoped(&self, latest: &Arc<AtomicU64>, request: u64, q: &Query) -> Result<Page, String> {
        let serial = request.checked_mul(2).ok_or("Invalid request")?;
        if latest.fetch_max(serial, Ordering::AcqRel) >= serial {
            return Err("Cancelled".into());
        }
        self.run_search(latest, serial, q)
    }
    fn run_search(&self, latest: &Arc<AtomicU64>, serial: u64, q: &Query) -> Result<Page, String> {
        let _urgent = self.policy.foreground();
        let epoch = self
            .privacy_read()
            .map_err(|_| "Updating privacy settings")?;
        let page = self.dispatch_query(latest, serial, q)?;
        self.privacy_verify(epoch).map_err(|_| "Cancelled")?;
        Ok(page)
    }
    fn dispatch_query(
        &self,
        latest: &Arc<AtomicU64>,
        serial: u64,
        q: &Query,
    ) -> std::result::Result<Page, String> {
        if u8::from(q.visual) + u8::from(q.semantic) + u8::from(q.smart) > 1
            || q.similar.is_some() && !q.visual
        {
            return Err("Choose a single search mode.".into());
        }
        if q.visual {
            return self.visual_query(latest, serial, q);
        }
        if q.semantic {
            return self.semantic_search(latest, serial, q);
        }
        let db = self.reader.lock().unwrap();
        let check = latest.clone();
        let fence = self.privacy.epoch.clone();
        let issued = fence.load(Ordering::Acquire);
        if latest.load(Ordering::Acquire) != serial {
            return Err("Cancelled".into());
        }
        db.connection().progress_handler(
            1000,
            Some(move || {
                check.load(Ordering::Acquire) != serial || fence.load(Ordering::Acquire) != issued
            }),
        );
        let revision = self.revision.load(Ordering::Acquire);
        let words = self.meaning.epoch.load(Ordering::Acquire);
        let images = self.vision.epoch.load(Ordering::Acquire);
        let stop = || {
            latest.load(Ordering::Acquire) != serial
                || self.revision.load(Ordering::Acquire) != revision
                || self.meaning.epoch.load(Ordering::Acquire) != words
                || self.vision.epoch.load(Ordering::Acquire) != images
        };
        let result = if q.smart {
            db.smart(
                q,
                |s| self.meaning.encode(words, &stop, |m| m.embed(s, &stop)),
                |s| self.vision.encode(images, &stop, |m| m.text(s, &stop)),
                &stop,
            )
        } else {
            db.search(q)
        };
        let result = result.and_then(|mut page| {
            if self.vision.slot.lock().unwrap().active && page.rows.iter().any(|h|h.category=="image"){
                let ids=page.rows.iter().map(|h|h.id.to_string()).collect::<Vec<_>>().join(",");
                let sql=format!("SELECT file,job FROM visual_jobs WHERE file IN ({ids}) AND embedding IS NOT NULL");
                let mut stmt=db.connection().prepare(&sql).map_err(|_|"Visual lookup unavailable")?;
                let mut rows=stmt.query([]).map_err(|_|"Cancelled")?;
                while let Some(row)=rows.next().map_err(|_|"Cancelled")?{
                    let id:i64=row.get(0).map_err(|_|"Visual lookup unavailable")?;
                    if let Some(hit)=page.rows.iter_mut().find(|hit|hit.id==id){hit.visual_job=row.get(1).ok();}
                }
            }
            Ok(page)
        });
        db.connection().progress_handler(0, None::<fn() -> bool>);
        if q.smart && stop() {
            Err("Cancelled".into())
        } else {
            result
        }
    }
    pub fn authorized(&self, id: i64) -> Result<PathBuf> {
        Ok(self.preview_source(id)?.path)
    }
    pub fn interrupt(&self) -> Result<()> {
        self.privacy.stopping.store(true, Ordering::Release);
        self.policy.shutdown();
        self.close_preview(u64::MAX / 2, true);
        self.pdf_control(PdfAction::Cancel)?;
        self.stop_live();
        self.db.lock().unwrap().connection().execute("UPDATE locations SET generation=generation+1,state='Interrupted' WHERE state IN ('Queued','Indexing','Cancelling')",[])?;
        self.signal();
        self.ocr.close();
        self.vision.close();
        self.meaning.close();
        self.cancel_search();
        Ok(())
    }
    pub fn drain(&self, notify: impl Fn(Snapshot)) -> Result<()> {
        let Ok(worker) = self.worker.try_lock() else {
            return Ok(());
        };
        loop {
            let job = {
                let lock = self.db.lock().unwrap();
                let c = lock.connection();
                let cancelled = c.execute(
                    "UPDATE locations SET state='Cancelled' WHERE state='Cancelling'",
                    [],
                )?;
                let Some(job) = c
                    .query_row(
                        "SELECT locations.id,root,generation,rebuild,cap,exclusions,anchor,images,rules,patterns
                     FROM locations,settings WHERE enabled AND state='Queued'
                     AND NOT EXISTS(SELECT 1 FROM privacy_cleanup WHERE location=locations.id)
                     ORDER BY locations.id LIMIT 1",
                        [],
                        |r| {
                            Ok(Job {
                                id: r.get(0)?,
                                root: path(r.get(1)?),
                                generation: r.get(2)?,
                                rebuild: r.get(3)?,
                                cap: r.get(4)?,
                                rules: Filters::from_row(r,5,8)?,
                                anchor: r.get(6)?,
                                images: r.get(7)?,
                            })
                        },
                    )
                    .optional()?
                else {
                    // Release while holding the queue lock to avoid losing
                    // a concurrent enqueue. Completed jobs already notified.
                    drop(worker);
                    drop(lock);
                    if cancelled > 0 {
                        notify(self.snapshot()?);
                    }
                    return Ok(());
                };

                c.execute("UPDATE locations SET state='Indexing',processed=0,errors=0,changed=0 WHERE id=?",[job.id])?;
                job
            };
            notify(self.snapshot()?);
            let result = {
                let _guard = self.reserve(self.indexing.lock().unwrap(), Some(&job.root), true)?;
                self.db
                    .lock()
                    .unwrap()
                    .connection()
                    .execute_batch("DELETE FROM seen")?;
                self.scan(&job, &notify)
            };
            self.ocr.wake();
            self.meaning.wake();
            self.vision.wake();
            if let Err(e) = result {
                self.db.lock().unwrap().connection().execute(
                    "UPDATE locations SET state='Interrupted' WHERE id=? AND generation=?",
                    (job.id, job.generation),
                )?;
                notify(self.snapshot()?);
                return Err(e);
            }
            notify(self.snapshot()?);
        }
    }
    fn scan(&self, j: &Job, notify: &impl Fn(Snapshot)) -> Result<()> {
        let active = || {
            self.db.lock().unwrap().connection().prepare_cached("SELECT 1 FROM locations WHERE id=? AND generation=? AND enabled AND state='Indexing'").and_then(|mut q|q.exists((j.id,j.generation))).unwrap_or(false)
        };
        let mut revision = self.revision.load(Ordering::Acquire);
        let available = || {
            j.root
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir() && !unsafe_entry(&m) && identity(&m) == j.anchor)
                && j.root.canonicalize().ok().as_ref() == Some(&j.root)
        };
        let mut batch = Vec::new();
        let mut parsers = crate::photos::Batch::default();
        let mut bytes = 0;
        let mut errors = 0;
        let mut last = Instant::now();
        let mut complete = available();
        let uncertain = std::cell::Cell::new(false);
        if !active() {
            return Ok(());
        }
        if complete && !excluded(&j.root, "") && !j.rules.excludes(&j.root, &j.root, true) {
            let walk = WalkDir::new(&j.root)
                .follow_root_links(false)
                .max_open(32)
                .into_iter()
                .filter_entry(|e| {
                    if e.depth() == 0 {
                        return true;
                    }
                    if e.path() == self.file.parent().unwrap()
                        || excluded(e.path(), "")
                        || j.rules.excludes(&j.root, e.path(), e.file_type().is_dir())
                        || e.file_type().is_symlink()
                    {
                        return false;
                    }
                    if !e.file_type().is_dir() && cfg!(target_os = "linux") {
                        return true;
                    }
                    match e.metadata() {
                        #[cfg(unix)]
                        Ok(ref m)
                            if !j.anchor.starts_with(&format!(
                                "{}:",
                                std::os::unix::fs::MetadataExt::dev(m)
                            )) =>
                        {
                            uncertain.set(true);
                            return false;
                        }
                        Ok(m) if unsafe_entry(&m) => return false,
                        Err(_) => {
                            uncertain.set(true);
                            return false;
                        }
                        _ => {}
                    }
                    true
                });
            let mut turn = None;
            let mut count = 0;
            for item in walk {
                if self.policy.paused() {
                    parsers.close();
                    turn.take();
                }
                if count == 0 {
                    turn.take();
                }
                if turn.is_none() {
                    let Some(next) = self.policy.enter(Work::Scan, || !active()) else {
                        return Ok(());
                    };
                    count = next.limit;
                    turn = Some(next);
                }
                count -= 1;
                let current = self.revision.load(Ordering::Acquire);
                if current != revision {
                    if !active() {
                        return Ok(());
                    }
                    revision = current
                }
                let Ok(e) = item else {
                    errors += 1;
                    complete = false;
                    continue;
                };
                if !e.file_type().is_file() {
                    continue;
                }
                let p = e.path();
                let Ok(m) = p.symlink_metadata() else {
                    errors += 1;
                    complete = false;
                    continue;
                };
                if unsafe_entry(&m) || !m.is_file() {
                    continue;
                }
                let old = if j.rebuild || stamp(&m) == 0 {
                    None
                } else {
                    self.db.lock().unwrap().unchanged(
                        p,
                        m.len() as i64,
                        stamp(&m),
                        &identity(&m),
                    )?
                };
                if let Some(id) = old {
                    batch.push(Item::Known(id))
                } else {
                    if p.canonicalize().ok().as_deref() != Some(p) {
                        errors += 1;
                        complete = false;
                        continue;
                    }
                    let stop = || self.revision.load(Ordering::Acquire) != revision && !active();
                    let mut entry = extract(p, &m, j.cap, j.images, &mut parsers, stop);
                    // The open handle may have outlived the path. Retry a
                    // replacement once, never publishing the previous bytes.
                    if is_parsed(p) && entry.status == "Unreadable" && !stable(p, &m) {
                        if stop() {
                            return Ok(());
                        }
                        let new = match p.symlink_metadata() {
                            Ok(m) => m,
                            Err(err) => {
                                if err.kind() != std::io::ErrorKind::NotFound {
                                    complete = false;
                                    errors += 1;
                                }
                                continue;
                            }
                        };
                        if !new.is_file() || !stable(p, &new) || !available() {
                            complete = false;
                            continue;
                        }
                        entry = extract(p, &new, j.cap, j.images, &mut parsers, stop);
                    }
                    if entry.status == "Unreadable" {
                        errors += 1;
                    }
                    bytes += entry.text.as_ref().map_or(0, String::len);
                    batch.push(Item::New(entry))
                }
                let limit = turn.as_ref().unwrap().limit;
                // A metadata hit did no parsing. Charging a whole turn
                // per hit adds 20 ms per unchanged photo in Battery Saver.
                if (old.is_none() && ((j.images && is_photo(p)) || (j.cap > 0 && is_document(p))))
                    || self.policy.busy()
                {
                    count = 0;
                }
                if batch.len() >= limit
                    || bytes >= 2 * 1024 * 1024
                    || last.elapsed() >= Duration::from_millis(250)
                {
                    if !self.flush(j, &batch, errors)? {
                        return Ok(());
                    }
                    batch.clear();
                    bytes = 0;
                    if last.elapsed() >= Duration::from_millis(250) {
                        turn.take();
                        notify(self.snapshot()?);
                        last = Instant::now()
                    }
                }
            }
        }
        parsers.close();
        let Some(_turn) = self.policy.enter(Work::Scan, || !active()) else {
            return Ok(());
        };
        if !self.flush(j, &batch, errors)? {
            return Ok(());
        }
        if uncertain.get() {
            errors += 1;
            complete = false
        }
        let online = available();
        let mut lock = self.db.lock().unwrap();
        let tx = lock.transaction()?;
        let state = if !online {
            "Unavailable"
        } else if errors != 0 || !complete {
            "Completed with errors"
        } else {
            "Completed"
        };
        let current=tx.execute(
            "UPDATE locations SET state=?,errors=?,rebuild=0 WHERE id=? AND generation=? AND enabled",
            params![state,errors,j.id,j.generation],
        )?;
        if current > 0 && complete && online && errors == 0 {
            tx.execute(
                "DELETE FROM links WHERE location=? AND file NOT IN (SELECT id FROM seen)",
                [j.id],
            )?;
        }
        tx.commit()
    }
    fn flush(&self, j: &Job, batch: &[Item], errors: i64) -> Result<bool> {
        // Several other documents can be parsed before a batch fills. Do
        // the final filesystem checks before acquiring the SQLite writer.
        let mut invalid = Vec::new();
        for (i, item) in batch.iter().enumerate() {
            if let Item::New(entry) = item
                && is_parsed(&entry.path)
                && !entry.path.symlink_metadata().is_ok_and(|m| {
                    m.is_file()
                        && !unsafe_entry(&m)
                        && stamp(&m) == entry.stamp
                        && identity(&m) == entry.identity
                        && m.len() == entry.size as u64
                        && entry.path.canonicalize().as_deref().ok() == Some(&entry.path)
                })
            {
                invalid.push(i);
            }
        }
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let changed = batch.iter().filter(|i| matches!(i, Item::New(_))).count() - invalid.len();
        if tx.execute(
            "UPDATE locations SET processed=processed+?,changed=changed+?,errors=?
             WHERE id=? AND generation=? AND enabled AND state='Indexing'",
            params![batch.len(), changed, errors, j.id, j.generation],
        )? == 0
        {
            return Ok(false);
        }
        {
            let mut link = tx.prepare_cached("INSERT OR IGNORE INTO links VALUES(?,?)")?;
            let mut seen = tx.prepare_cached("INSERT OR IGNORE INTO seen VALUES(?)")?;
            for (i, item) in batch.iter().enumerate() {
                if invalid.contains(&i) {
                    continue;
                }
                let id = match item {
                    Item::New(e) => {
                        let id = storage::save(&tx, e)?;
                        self.previews.changed(id);
                        id
                    }
                    Item::Known(id) => *id,
                };
                link.execute((j.id, id))?;
                seen.execute([id])?;
            }
        }
        tx.commit()?;
        Ok(true)
    }
}
enum Item {
    Known(i64),
    New(Entry),
}
