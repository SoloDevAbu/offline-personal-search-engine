// Schema 3 already records "Metadata only". Seek through the extension index
// on a background task. Each committed document status is its own durable checkpoint.
use super::*;

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Ready,
    Running,
    Paused,
    Cancelled,
    Complete,
    Interrupted,
}
#[derive(Serialize, Debug, Default, Clone, Copy)]
pub struct Upgrade {
    pub state: State,
    pub processed: usize,
    pub skipped: usize,
    #[serde(skip)]
    cursor: Option<(i64, i64)>,
    #[serde(skip)]
    format: usize,
    #[serde(skip)]
    epoch: u64,
}
#[derive(Deserialize, Copy, Clone)]
pub enum PdfAction {
    Pause,
    Resume,
    Cancel,
}

impl Upgrade {
    // Changing image eligibility invalidates the shared cursor and any old
    // worker, but only Resume (or a new session) may release a user hold.
    pub(super) fn reset_cursor(&mut self) {
        *self = Self {
            state: match self.state {
                State::Paused | State::Cancelled | State::Interrupted => self.state,
                _ => State::Ready,
            },
            epoch: self.epoch + 1,
            ..Default::default()
        }
    }
}
#[derive(Clone, Copy)]
enum Task {
    Upgrade(u64),
    Retry,
    Reindex,
}
impl Engine {
    pub fn pdf_control(&self, action: PdfAction) -> Result<()> {
        let mut progress = self.upgrade.lock().unwrap();
        progress.state = match (action, progress.state) {
            (PdfAction::Pause, State::Running) => State::Paused,
            (PdfAction::Cancel, _) => State::Cancelled,
            (PdfAction::Resume, State::Paused | State::Cancelled | State::Interrupted) => {
                State::Ready
            }
            _ => return Err(Error::InvalidQuery),
        };
        progress.epoch += 1;
        self.policy.signal();
        Ok(())
    }
    pub fn backfill(&self, notify: impl Fn(Snapshot)) -> Result<()> {
        let epoch = {
            let mut progress = self.upgrade.lock().unwrap();
            if progress.state != State::Ready {
                return Ok(());
            }
            progress.state = State::Running;
            progress.epoch
        };
        let result = self.walk_pending(epoch, &notify);
        {
            let mut progress = self.upgrade.lock().unwrap();
            if progress.epoch != epoch {
                return Ok(());
            }
            progress.state = if result.is_ok() {
                State::Complete
            } else {
                State::Interrupted
            };
        }
        notify(self.snapshot()?);
        result
    }

    fn walk_pending(&self, epoch: u64, notify: &impl Fn(Snapshot)) -> Result<()> {
        let settings = self.snapshot()?;
        if settings.cap == 0 && !settings.images {
            return Ok(());
        }
        let mut last = None;
        let mut parsers = crate::photos::Batch::default();
        let formats = [
            "pdf", "docx", "xlsx", "pptx", "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif",
            "tiff", "svg",
        ];
        loop {
            let (format, cursor) = {
                let progress = self.upgrade.lock().unwrap();
                if progress.epoch != epoch {
                    return Ok(());
                }
                (progress.format, progress.cursor.unwrap_or((i64::MIN, 0)))
            };
            let Some(ext) = formats.get(format) else {
                return Ok(());
            };
            if (format < 4 && settings.cap == 0) || (format >= 4 && !settings.images) {
                let mut progress = self.upgrade.lock().unwrap();
                if progress.epoch != epoch {
                    return Ok(());
                }
                progress.format += 1;
                continue;
            }
            // LIMIT applies before testing status, keeping even a fully
            // upgraded library from monopolizing the writer connection.
            if self.policy.paused() {
                parsers.close();
            }
            let cancelled = || self.upgrade.lock().unwrap().epoch != epoch;
            let Some(turn) = self.policy.enter(Work::Documents, cancelled) else {
                return Ok(());
            };
            let batch = self
                .db
                .lock()
                .unwrap()
                .connection()
                .prepare_cached(
                    "SELECT modified,id,status='Metadata only' FROM files INDEXED BY extension
                 WHERE ext=? AND (modified,id)>(?,?) ORDER BY modified,id LIMIT 64",
                )?
                .query_map((ext, cursor.0, cursor.1), |r| {
                    Ok((
                        (r.get::<_, i64>(0)?, r.get::<_, i64>(1)?),
                        r.get::<_, bool>(2)?,
                    ))
                })?
                .collect::<Result<Vec<_>>>()?;
            drop(turn);
            if batch.is_empty() {
                let mut progress = self.upgrade.lock().unwrap();
                if progress.epoch != epoch {
                    return Ok(());
                }
                progress.format += 1;
                progress.cursor = None;
                continue;
            }
            for (key, pending) in batch {
                if pending && last.is_none() {
                    notify(self.snapshot()?);
                    last = Some(Instant::now());
                }
                let updated = if pending {
                    let serial = self.indexing.try_lock().unwrap_or_else(|_| {
                        parsers.close();
                        self.indexing.lock().unwrap()
                    });
                    let _slot = self.reserve(serial, None, true)?;
                    if self.upgrade.lock().unwrap().epoch != epoch {
                        return Ok(());
                    }
                    if self.policy.paused() {
                        parsers.close();
                    }
                    let Some(_turn) = self.policy.enter(Work::Documents, cancelled) else {
                        return Ok(());
                    };
                    self.process_document(key.1, Task::Upgrade(epoch), &mut parsers)?
                } else {
                    false
                };
                {
                    let mut progress = self.upgrade.lock().unwrap();
                    if progress.epoch != epoch {
                        return Ok(());
                    }
                    progress.cursor = Some(key);
                    if pending {
                        progress.processed += 1;
                        progress.skipped += usize::from(!updated);
                    }
                }
                if last.is_some_and(|t| t.elapsed() >= Duration::from_millis(250)) {
                    notify(self.snapshot()?);
                    last = Some(Instant::now());
                }
            }
            std::thread::yield_now();
        }
    }
    pub fn retry_pdf(&self, id: i64) -> Result<()> {
        self.targeted(id, Task::Retry)
    }
    pub fn reindex_file(&self, id: i64) -> Result<()> {
        self.targeted(id, Task::Reindex)
    }
    fn targeted(&self, id: i64, task: Task) -> Result<()> {
        self.privacy_read()?;
        let serial = self.indexing.try_lock().map_err(|_| Error::InvalidQuery)?;
        let _slot = self.reserve(serial, None, false)?;
        if !self.process_document(id, task, &mut Default::default())? {
            return Err(Error::InvalidQuery);
        }
        Ok(())
    }
    fn process_document(
        &self,
        id: i64,
        task: Task,
        parsers: &mut crate::photos::Batch,
    ) -> Result<bool> {
        let record=self.db.lock().unwrap().connection().query_row(
            "SELECT f.path,l.root,l.anchor,l.id,l.generation,s.exclusions,s.cap,f.status,s.images,l.rules,s.patterns
             FROM files f JOIN links k ON k.file=f.id JOIN locations l ON k.location=l.id CROSS JOIN settings s
             WHERE f.id=? AND l.enabled ORDER BY length(l.root) DESC LIMIT 1",
            [id],|r| Ok((path(r.get(0)?), live::Spec{
                root:path(r.get(1)?),anchor:r.get(2)?,id:r.get(3)?,epoch:r.get(4)?,
                rules:Filters::from_row(r,5,9)?,cap:r.get(6)?,images:r.get(8)?,data:self.file.parent().unwrap().to_owned()
            },r.get::<_,String>(7)?))).optional()?;
        let Some((p, spec, old)) = record else {
            return Ok(false);
        };
        let eligible = if is_document(&p) {
            spec.cap > 0
        } else if is_photo(&p) {
            spec.images
        } else {
            matches!(task, Task::Reindex)
        };
        if !eligible
            || (matches!(task, Task::Upgrade(_)) && old != "Metadata only")
            || !spec.available()
            || !spec.accepts(&p)
        {
            return Ok(false);
        }
        let Ok(Some(m)) = spec.inspect(&p) else {
            return Ok(false);
        };
        if !m.is_file() || !stable(&p, &m) {
            return Ok(false);
        }
        let revision = self.revision.load(Ordering::Acquire);
        let stop = || {
            self.revision.load(Ordering::Acquire) != revision
                || matches!(task,Task::Upgrade(epoch) if self.upgrade.lock().unwrap().epoch != epoch)
        };
        let entry = extract(&p, &m, spec.cap, spec.images, parsers, stop);
        if stop() || !spec.available() || !stable(&p, &m) {
            return Ok(false);
        }
        let mut lock = self.db.lock().unwrap();
        let tx = lock.transaction()?;
        if stop() || !tx.prepare_cached(
            "SELECT 1 FROM files f JOIN links k ON k.file=f.id JOIN locations l ON k.location=l.id CROSS JOIN settings s
             WHERE f.id=? AND f.path=? AND f.status=? AND l.id=? AND l.enabled AND l.generation=? AND s.cap=? AND s.images=?"
        )?.exists(params![id,key(&p),old,spec.id,spec.epoch,spec.cap,spec.images])? {
            return Ok(false)
        }
        storage::save(&tx, &entry)?;
        tx.commit()?;
        self.ocr.wake();
        self.meaning.wake();
        self.vision.wake();
        let mut changed = [false; 7];
        super::changes::invalidate(&mut changed, entry.category);
        self.previews.changed(id);
        self.bump(changed);
        Ok(true)
    }
}
