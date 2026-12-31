//! Independent visual consent, durable jobs, and bounded foreground retrieval.
use super::*;
use image::{RgbaImage, imageops};
use rusqlite::{Connection, Transaction};
use semantic::visual::{BYTES, Clip, FILE, PROFILE};
use std::thread;

#[derive(Serialize, Debug)]
pub struct VisualStatus {
    pub state: String,
    pub roots: Vec<i64>,
    pub pending: usize,
    pub indexed: usize,
    pub failed: usize,
    pub discovering: bool,
    pub revision: u64,
    pub model_bytes: usize,
}
pub(super) fn status(c: &Connection) -> Result<VisualStatus> {
    let mut s = c
        .prepare_cached(
            "SELECT state,pending,indexed,failed,cursor IS NOT NULL,revision FROM visual_config",
        )?
        .query_row([], |r| {
            Ok(VisualStatus {
                state: r.get(0)?,
                pending: r.get(1)?,
                indexed: r.get(2)?,
                failed: r.get(3)?,
                discovering: r.get(4)?,
                revision: r.get(5)?,
                model_bytes: BYTES,
                roots: Vec::new(),
            })
        })?;
    if s.state != "Off" {
        s.roots = c
            .prepare_cached("SELECT location FROM visual_roots ORDER BY location")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_>>()?;
        if s.state == "Running" && !s.discovering && s.pending == 0 {
            s.state = "Ready".into()
        }
    }
    Ok(s)
}
pub(super) fn queue_disable(tx: &Transaction) -> Result<()> {
    optional::queue(tx, "visual_all")?;
    tx.execute_batch(
        "DROP TRIGGER IF EXISTS visual_replace;DROP TRIGGER IF EXISTS visual_link;
    DROP TRIGGER IF EXISTS visual_unlink;DELETE FROM visual_roots;
    UPDATE visual_config SET state='Off',profile='',cursor=NULL,revision=revision+1",
    )
}

impl meaning::Encoder for Clip {
    const NAME: &'static str = "visual";
    const ERROR: &'static str =
        "UPDATE visual_config SET state='Unavailable' WHERE state='Running'";
    const IDLE: Duration = Duration::from_secs(10);
    fn load(e: &Engine) -> std::io::Result<Self> {
        Clip::load(&e.model_file.with_file_name(FILE))
    }
    fn run(e: &Engine, epoch: u64) -> Result<()> {
        e.index_images(epoch)
    }
}

impl Engine {
    pub fn visual_bytes(&self) -> Result<u64> {
        Database::reader(&self.file)?.connection().query_row("SELECT coalesce(sum(pgsize),0) FROM dbstat WHERE aggregate=1 AND (name GLOB 'visual_*' OR name GLOB 'sqlite_autoindex_visual_*')",[],|r|r.get(0))
    }
    pub(super) fn start_vision(self: &Arc<Self>) -> Result<()> {
        self.vision.owner.get_or_init(|| Arc::downgrade(self));
        let mut db = self.db.lock().unwrap();
        let state = status(db.connection())?;
        if state.state != "Off" {
            let tx = db.transaction()?;
            if tx.execute(
                "UPDATE visual_config SET profile=?1,cursor=0 WHERE profile!=?1",
                [PROFILE],
            )? != 0
            {
                tx.execute("DELETE FROM visual_jobs", [])?;
            }
            tx.execute_batch(storage::VISION_ENABLED)?;
            tx.commit()?;
            self.vision
                .configure(true, matches!(state.state.as_str(), "Ready" | "Running"))?;
        }
        Ok(())
    }
    pub fn visual_control(self: &Arc<Self>, action: SemanticAction) -> Result<()> {
        use SemanticAction::*;
        let _change = self.privacy_change()?;
        self.vision.owner.get_or_init(|| Arc::downgrade(self));
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        match action {
            Clear | Disable => queue_disable(&tx)?,
            Enable { roots } => {
                if roots.is_empty() || roots.len() > 128 {
                    return Err(Error::InvalidQuery);
                }
                if status(&tx)?.roots.iter().any(|id| !roots.contains(id)) {
                    optional::queue(&tx, "visual_filter")?;
                }
                tx.execute("DELETE FROM visual_roots", [])?;
                for id in roots {
                    if tx.execute("INSERT INTO visual_roots SELECT id FROM locations WHERE enabled AND id=? AND (SELECT images FROM settings)",[id])?!=1{return Err(Error::InvalidQuery)}
                }
                tx.execute("UPDATE visual_config SET profile=?,state='Running',cursor=0,revision=revision+1",[PROFILE])?;
                tx.execute_batch(storage::VISION_ENABLED)?;
            }
            _ if status(&tx)?.state == "Off" => return Err(Error::InvalidQuery),
            Pause => {
                tx.execute("UPDATE visual_config SET state='Paused'", [])?;
            }
            Resume => {
                tx.execute("UPDATE visual_config SET state='Running'", [])?;
            }
            Rebuild => {
                optional::queue(&tx, "visual_all")?;
                tx.execute_batch(
                    "UPDATE visual_config SET cursor=0,state='Running',revision=revision+1",
                )?;
            }
        }
        let state: String = tx.query_row("SELECT state FROM visual_config", [], |r| r.get(0))?;
        tx.commit()?;
        self.vision.configure(state != "Off", state == "Running")?;
        self.previews.clear();
        drop(db);
        self.cancel_search();
        self.finish_optional()
    }

    fn index_images(&self, epoch: u64) -> Result<()> {
        let bg = &self.vision;
        let Ok(privacy) = self.privacy_read() else {
            return Ok(());
        };
        let stop = || {
            bg.epoch.load(Ordering::Acquire) != epoch
                || !bg.running.load(Ordering::Acquire)
                || self.privacy_verify(privacy).is_err()
        };
        let mut last = Instant::now();
        while !stop() {
            let Some(_turn) = self.policy.enter(Work::Visual, stop) else {
                break;
            };

            if last.elapsed() > Duration::from_millis(450) {
                self.notify_ocr();
                last = Instant::now()
            }
            let next = {
                let mut db = self.db.lock().unwrap();
                if stop() {
                    break;
                }
                let tx = db.transaction()?;
                let cursor: Option<i64> =
                    tx.query_row("SELECT cursor FROM visual_config", [], |r| r.get(0))?;
                if let Some(cursor) = cursor {
                    let end:Option<i64>=tx.query_row("SELECT max(id) FROM (SELECT id FROM files WHERE id>? ORDER BY id LIMIT 256)",[cursor],|r|r.get(0))?;
                    if let Some(end) = end {
                        tx.execute("INSERT OR IGNORE INTO visual_jobs(file) SELECT id FROM files WHERE id>? AND id<=?
                          AND EXISTS(SELECT 1 FROM visual_eligible WHERE id=files.id)",(cursor,end))?;
                    }
                    tx.execute("UPDATE visual_config SET cursor=?", [end])?;
                    tx.commit()?;
                    drop(db);
                    thread::yield_now();
                    continue;
                }
                tx.query_row(
                    "SELECT job,file FROM visual_jobs WHERE status='Pending' ORDER BY job LIMIT 1",
                    [],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
                )
                .optional()?
            };
            let Some((job, id)) = next else { break };

            let vector = if let Some((src, pixels)) = self.visual_pixels(id, job, &stop) {
                if stop() {
                    break;
                }
                let v = bg.model(epoch)?.image(&pixels, &stop);
                v.filter(|_| {
                    self.authorized_source(id, Some(job))
                        .is_ok_and(|s| s == src)
                })
            } else {
                None
            };

            let mut db = self.db.lock().unwrap();
            if stop() {
                break;
            }
            let tx = db.transaction()?;
            storage::search::store_image(&tx, job, id, vector.as_ref())?;
            tx.commit()?;
            drop(db);
        }
        Ok(())
    }
    fn visual_pixels(
        &self,
        id: i64,
        job: i64,
        stop: &impl Fn() -> bool,
    ) -> Option<(preview::Source, Vec<u8>)> {
        let src = self.authorized_source(id, Some(job)).ok()?;
        let file = open(&src.path, &src.identity)?;
        let meta = file.metadata().ok()?;
        let frame = crate::photos::preview::render(file, src.size, 512, stop)?;
        if !matches_parsed(&src.path, &meta, &src.status, &|| !stop()) {
            return None;
        }
        let width = u32::from_le_bytes(frame[..4].try_into().ok()?);
        let height = u32::from_le_bytes(frame[4..8].try_into().ok()?);
        let image = RgbaImage::from_raw(width, height, frame[16..].to_vec())?;
        let dim = width.min(height);
        let cropped = imageops::crop_imm(&image, (width - dim) / 2, (height - dim) / 2, dim, dim);
        let resized = imageops::resize(&*cropped, 224, 224, imageops::FilterType::CatmullRom);
        let mut rgb = Vec::with_capacity(224 * 224 * 3);
        for pixel in resized.pixels() {
            let a = u32::from(pixel[3]);
            for channel in &pixel.0[..3] {
                rgb.push(((a * u32::from(*channel) + (255 - a) * 255 + 127) / 255) as u8);
            }
        }
        Some((src, rgb))
    }

    pub(super) fn visual_query(
        &self,
        latest: &Arc<AtomicU64>,
        serial: u64,
        q: &Query,
    ) -> std::result::Result<Page, String> {
        let start = Instant::now();
        let prompt = storage::search::semantic_prompt(q)?;
        let bg = &self.vision;
        let epoch = bg.epoch.load(Ordering::Acquire);
        let rev = self.revision.load(Ordering::Acquire);
        let cancelled = || {
            latest.load(Ordering::Acquire) != serial
                || bg.epoch.load(Ordering::Acquire) != epoch
                || self.revision.load(Ordering::Acquire) != rev
        };
        let _guard = bg.foreground.lock().unwrap();
        if cancelled() {
            return Err("Cancelled".into());
        }
        if !bg.slot.lock().unwrap().active {
            return Err("Enable visual search in Settings first.".into());
        }
        let encoded = if q.similar.is_none() {
            let model = bg
                .model(epoch)
                .map_err(|_| "Visual model unavailable. Verify the installed resources.")?;
            {
                let _slot = bg.slot.lock().unwrap();
                bg.ready.notify_one();
            }
            Some(
                model
                    .text(&prompt.prompt, &cancelled)
                    .ok_or("Use a shorter description (up to 75 visual tokens).")?,
            )
        } else {
            None
        };
        let reader = Database::reader(&self.file).map_err(|_| "Cannot open the visual index.")?;
        let latest = latest.clone();
        reader
            .connection()
            .progress_handler(1000, Some(move || latest.load(Ordering::Acquire) != serial));
        let result = storage::search::visual_search(
            &reader,
            prompt,
            encoded.as_ref(),
            q.similar,
            q.offset,
            &cancelled,
        );
        if cancelled() {
            return Err("Cancelled".into());
        }
        let mut page = result.map_err(|_| {
            if q.similar.is_some() {
                "Reference image unavailable. Choose another indexed image."
            } else {
                "Cannot read the visual index."
            }
        })?;
        page.ms = start.elapsed().as_secs_f64() * 1000.;
        Ok(page)
    }

    // The client supplies only an indexed ID, immutable job and request token.
    pub fn visual_thumbnail(&self, id: i64, job: i64, request: u64) -> Result<Vec<u8>> {
        self.thumbnail(&self.latest, id, job, request)
    }
    pub fn launcher_thumbnail(&self, id: i64, job: i64, request: u64) -> Result<Vec<u8>> {
        self.thumbnail(&self.launcher, id, job, request)
    }
    fn thumbnail(&self, latest: &AtomicU64, id: i64, job: i64, request: u64) -> Result<Vec<u8>> {
        let privacy = self.privacy_read()?;
        let _permit = self.thumbnails.lock().unwrap();
        let _urgent = self.policy.foreground();
        let epoch = self.vision.epoch.load(Ordering::Acquire);
        let stop = || {
            latest.load(Ordering::Acquire) != request.saturating_mul(2)
                || self.vision.epoch.load(Ordering::Acquire) != epoch
                || self.privacy_verify(privacy).is_err()
        };
        if stop() {
            return Err(Error::InvalidQuery);
        }
        let src = self.authorized_source(id, Some(job))?;
        if let Some(frame) = self.previews.lookup(&src, 80) {
            if stop() {
                return Err(Error::InvalidQuery);
            }
            return Ok(frame);
        }
        let file = open(&src.path, &src.identity).ok_or(Error::InvalidQuery)?;
        let frame =
            crate::photos::preview::render(file, src.size, 80, &stop).ok_or(Error::InvalidQuery)?;
        if self.authorized_source(id, Some(job))? != src || stop() {
            return Err(Error::InvalidQuery);
        }
        // Serialize cache publication with revocation and file replacement.
        // A job ID cannot be reused, even for an identical path and mtime.
        let db = self.db.lock().unwrap();
        if stop()
            || !db
                .connection()
                .prepare_cached(
                    "SELECT 1 FROM visual_jobs WHERE job=? AND file=? AND embedding IS NOT NULL
             AND EXISTS(SELECT 1 FROM visual_owners WHERE file=visual_jobs.file)",
                )?
                .exists((job, id))?
        {
            return Err(Error::InvalidQuery);
        }
        self.previews.remember(src, 80, &frame);
        if let Err(e) = self.privacy_verify(privacy) {
            self.previews.clear();
            return Err(e);
        }
        Ok(frame)
    }
}
