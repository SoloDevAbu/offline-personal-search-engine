//! Privacy changes fence every content-bearing reader across chunk commits.
//! A committed cleanup cursor keeps the fence closed across errors and restarts.
use super::*;
use crate::exclusions::Rules;
use rusqlite::{Connection, Transaction};
use std::sync::{MutexGuard, atomic::AtomicBool};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Filters {
    pub(super) global: Rules,
    pub(super) patterns: bool,
    pub(super) local: Rules,
}
impl Filters {
    pub fn from_row(r: &rusqlite::Row<'_>, global: usize, local: usize) -> Result<Self> {
        let value: String = r.get(global)?;
        let patterns = r.get::<_, bool>(local + 1)?;
        let global = if patterns {
            Rules::parse(&value).map_err(|_| Error::InvalidQuery)?
        } else {
            Rules::legacy(&value)
        };
        Ok(Self {
            global,
            patterns,
            local: Rules::parse(&r.get::<_, String>(local)?).map_err(|_| Error::InvalidQuery)?,
        })
    }
    pub fn excludes(&self, root: &Path, p: &Path, dir: bool) -> bool {
        (!self.global.is_empty()
            && if self.patterns {
                self.global.matches_global(root, p, dir)
            } else {
                self.global.matches(root, p, dir)
            })
            || (!self.local.is_empty() && self.local.matches(root, p, dir))
    }
}

pub(super) fn pending(db: &Connection) -> Result<bool> {
    db.prepare_cached(
        "SELECT 1 FROM privacy_cleanup UNION ALL SELECT 1 FROM optional_cleanup LIMIT 1",
    )?
    .exists([])
}
#[derive(Default)]
pub(super) struct Fence {
    pub epoch: Arc<AtomicU64>,
    pub failed: AtomicBool,
    pub stopping: Arc<AtomicBool>,
    pub serial: Mutex<()>,
    report: Mutex<()>,
    cancelled: Arc<AtomicU64>,
}
pub(super) struct Change<'a> {
    engine: &'a Engine,
    _serial: MutexGuard<'a, ()>,
}
impl Drop for Change<'_> {
    fn drop(&mut self) {
        let e = self.engine;
        let closed = pending(e.db.lock().unwrap().connection()).unwrap_or(true);
        e.privacy.failed.store(closed, Ordering::Release);
        e.signal();
        e.bump([true; 7]);
        if !closed {
            e.privacy.epoch.fetch_add(1, Ordering::AcqRel);
            e.ocr.wake();
            e.meaning.wake();
            e.vision.wake();
        }
        e.notify_ocr();
    }
}

#[derive(Deserialize)]
pub enum Maintenance {
    Check,
    Reclaim,
    Recover,
}

#[derive(Serialize)]
pub struct Inventory {
    pub directory: String,
    pub bytes: storage::maintenance::Usage,
    pub documents: i64,
    pub images: i64,
}

pub fn maintenance_message(error: Error) -> &'static str {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DiskFull) => {
            "Not enough free disk space. Free space on the data and temporary volumes and retry."
        }
        Some(rusqlite::ErrorCode::DatabaseCorrupt) => {
            "Integrity check failed. Close the app and preserve a copy of the index before recovery."
        }
        Some(rusqlite::ErrorCode::DatabaseBusy) | None => {
            "Index busy. Let other operations finish and retry."
        }
        _ => {
            "Could not finish maintenance. Check free space and permissions, then check integrity."
        }
    }
}

impl Engine {
    /// Carry this epoch across deferred native actions, including OS clipboard delivery.
    pub fn privacy_read(&self) -> Result<u64> {
        let epoch = self.privacy.epoch.load(Ordering::Acquire);
        if epoch % 2 == 1 {
            Err(Error::InvalidQuery)
        } else {
            Ok(epoch)
        }
    }
    pub fn privacy_verify(&self, epoch: u64) -> Result<()> {
        if self.privacy_read()? == epoch {
            Ok(())
        } else {
            Err(Error::InvalidQuery)
        }
    }
    pub(super) fn privacy_change(&self) -> Result<Change<'_>> {
        let guard = self
            .privacy
            .serial
            .try_lock()
            .map_err(|_| Error::InvalidQuery)?;
        self.privacy_read()?;
        self.privacy.epoch.fetch_add(1, Ordering::AcqRel);
        self.signal();
        self.notify_ocr();
        Ok(Change {
            engine: self,
            _serial: guard,
        })
    }
    pub fn validate_exclusions(input: &str) -> std::result::Result<(), &'static str> {
        Rules::parse(input).map(|_| ())
    }
    pub fn location_rules(&self, id: i64, rules: &str) -> Result<()> {
        Rules::parse(rules).map_err(|_| Error::InvalidQuery)?;
        let _guard = self.privacy_change()?;
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let old: String =
            tx.query_row("SELECT rules FROM locations WHERE id=?", [id], |r| r.get(0))?;
        if old == rules {
            return Ok(());
        }
        tx.execute("UPDATE locations SET rules=? WHERE id=?", (rules, id))?;
        queue(&tx, Some(id), false, relaxed(&old, rules))?;
        tx.commit()?;
        drop(db);
        self.finish_privacy()
    }

    pub(super) fn remove_scope(&self, id: i64, op: Action) -> Result<()> {
        let _guard = self.privacy_change()?;
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let scope = (!matches!(op, Action::Clear)).then_some(id);
        let kind = if matches!(op, Action::Disable) {
            "disable"
        } else {
            "remove"
        };
        tx.execute("INSERT INTO privacy_cleanup(location,kind) SELECT id,?1 FROM locations WHERE ?2 IS NULL OR id=?2",(kind,scope))?;
        tx.execute("UPDATE locations SET enabled=0,live=0,live_epoch=live_epoch+1,state='Cancelled',generation=generation+1 WHERE ?1 IS NULL OR id=?1",[scope])?;
        for table in ["ocr_roots", "sem_roots", "visual_roots"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE ?1 IS NULL OR location=?1"),
                [scope],
            )?;
        }
        let ocr = recognition::status(&tx)?;
        let sem = meaning::status(&tx)?;
        let vis = vision::status(&tx)?;
        let stop_ocr = scope.is_none() && ocr.enabled;
        let stop_sem = scope.is_none() && sem.state != "Off";
        let stop_vis = scope.is_none() && vis.state != "Off";
        if stop_sem {
            meaning::queue_disable(&tx)?;
        }
        if stop_vis {
            vision::queue_disable(&tx)?;
        }
        if stop_ocr {
            recognition::queue_disable(&tx)?;
        }
        tx.commit()?;
        drop(db);
        if stop_ocr {
            self.ocr.running.store(false, Ordering::Release);
        }
        if stop_sem {
            self.meaning.configure(false, false)?;
        }
        if stop_vis {
            self.vision.configure(false, false)?;
        }
        self.finish_privacy()
    }

    pub fn recover_privacy(&self) -> Result<()> {
        let guard = self
            .privacy
            .serial
            .try_lock()
            .map_err(|_| Error::InvalidQuery)?;
        if self.privacy_read().is_ok() {
            return Ok(());
        }
        self.privacy.failed.store(false, Ordering::Release);
        let _change = Change {
            engine: self,
            _serial: guard,
        };
        self.notify_ocr();
        self.finish_privacy()
    }

    pub(super) fn finish_privacy(&self) -> Result<()> {
        self.refresh_live()?;
        self.finish_optional()?;
        loop {
            if self.privacy.stopping.load(Ordering::Acquire) {
                return Err(Error::InvalidQuery);
            }
            let mut db = self.db.lock().unwrap();
            let tx = db.transaction()?;
            if !cleanup(&tx)? {
                break;
            }
            tx.commit()?;
            drop(db);
            std::thread::yield_now();
        }
        self.refresh_live()
    }
    pub fn current_rules(&self, id: i64) -> Result<String> {
        self.db.lock().unwrap().connection().query_row(
            "SELECT rules FROM locations WHERE id=?",
            [id],
            |r| r.get(0),
        )
    }
    /// Appearance-only writes must never replay an old consent snapshot.
    pub fn set_theme(&self, theme: &str) -> Result<()> {
        if !matches!(theme, "Light" | "Dark" | "System") {
            return Err(Error::InvalidQuery);
        }
        self.db
            .lock()
            .unwrap()
            .connection()
            .execute("UPDATE settings SET theme=?", [theme])?;
        Ok(())
    }

    /// Sample ownership links, never resolve paths or return filenames to the UI.
    pub fn rule_impact(&self, location: Option<i64>, input: &str) -> Result<(usize, usize, bool)> {
        let epoch = self.privacy_read()?;
        let rules = Rules::parse(input).map_err(|_| Error::InvalidQuery)?;
        let db = Database::reader(&self.file)?;
        let sql = if location.is_some() {
            "SELECT root,path FROM links k CROSS JOIN locations l ON l.id=k.location CROSS JOIN files f ON f.id=k.file WHERE k.location=? LIMIT 257"
        } else {
            "SELECT root,path FROM links k CROSS JOIN locations l ON l.id=k.location CROSS JOIN files f ON f.id=k.file LIMIT 257"
        };
        let mut stmt = db.connection().prepare(sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(location))?;
        let (mut checked, mut matches) = (0, 0);
        while checked < 256 {
            let Some(row) = rows.next()? else { break };
            let root = path(row.get(0)?);
            let file = path(row.get(1)?);
            checked += 1;
            matches += usize::from(if location.is_some() {
                rules.matches(&root, &file, false)
            } else {
                rules.matches_global(&root, &file, false)
            });
        }
        let more = rows.next()?.is_some();
        self.privacy_verify(epoch)?;
        Ok((matches, checked, more))
    }

    pub fn usage(&self) -> Result<Inventory> {
        self.measure_usage(0)
    }

    pub fn cancel_usage(&self, request: u64) {
        self.privacy.cancelled.fetch_max(request, Ordering::AcqRel);
    }

    pub fn measure_usage(&self, request: u64) -> Result<Inventory> {
        let cancelled = self.privacy.cancelled.clone();
        let interrupted = move || request != 0 && cancelled.load(Ordering::Acquire) >= request;
        if interrupted() {
            return Err(Error::InvalidQuery);
        }
        let epoch = self.privacy_read()?;
        let _report = self
            .privacy
            .report
            .try_lock()
            .map_err(|_| Error::InvalidQuery)?;
        let db = Database::reader(&self.file)?;
        let stop = self.privacy.stopping.clone();
        let now = self.privacy.epoch.clone();
        // Aggregate dbstat can walk an entire b-tree in a single VM step.
        // Check between trees as well as during the remaining count queries.
        db.connection().progress_handler(
            16,
            Some(move || {
                interrupted()
                    || stop.load(Ordering::Acquire)
                    || now.load(Ordering::Acquire) != epoch
            }),
        );
        let bytes = storage::maintenance::usage(db.connection(), &self.file)?;
        let (documents, images) = db.connection().query_row(
            "SELECT (SELECT count(*) FROM docs_content),(SELECT count(*) FROM images)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        self.privacy_verify(epoch)?;
        if request != 0 && self.privacy.cancelled.load(Ordering::Acquire) >= request {
            return Err(Error::InvalidQuery);
        }
        Ok(Inventory {
            bytes,
            documents,
            images,
            directory: self.file.parent().unwrap().to_string_lossy().into_owned(),
        })
    }
    pub fn maintain(&self, operation: Maintenance) -> Result<()> {
        if matches!(operation, Maintenance::Recover) {
            return self.recover_privacy();
        }
        let _guard = self.privacy_change()?;
        // Drain the engine reader before taking the writer. Watch callbacks
        // continue feeding the existing bounded dirty-scope queue.
        let _report = self.privacy.report.lock().unwrap();
        let _reader = self.reader.lock().unwrap();
        let db = self.db.lock().unwrap();
        let c = db.connection();
        let stop = self.privacy.stopping.clone();
        c.progress_handler(2000, Some(move || stop.load(Ordering::Acquire)));
        let result = if matches!(operation, Maintenance::Check) {
            storage::maintenance::check(c)
        } else {
            storage::maintenance::reclaim(c, &self.file)
        };
        c.progress_handler(0, None::<fn() -> bool>);
        result
    }
}

pub(super) fn relaxed(old: &str, new: &str) -> bool {
    old.lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !new.lines().any(|s| s.trim() == line))
}
pub(super) fn queue(tx: &Transaction, scope: Option<i64>, reset: bool, rescan: bool) -> Result<()> {
    // Start affected scans again only if admission widened, limits changed
    // or we interrupted an active import. Preserve individual pauses.
    tx.execute("INSERT INTO privacy_cleanup(location,kind) SELECT id,?1 FROM locations WHERE enabled AND (?2 IS NULL OR id=?2)",(if reset {"reset"} else {"filter"},scope))?;
    tx.execute("UPDATE locations SET live_epoch=live_epoch+1,generation=generation+1,
      state=CASE WHEN state='Indexing' OR (?1 AND state NOT IN ('Paused','Cancelled','Cancelling')) THEN 'Queued' ELSE state END
      WHERE enabled AND (?2 IS NULL OR id=?2)",(reset||rescan,scope))?;
    Ok(())
}

fn cleanup(tx: &Transaction) -> Result<bool> {
    let Some((id, kind, cursor)) = tx
        .prepare_cached(
            "SELECT location,kind,cursor FROM privacy_cleanup ORDER BY location LIMIT 1",
        )?
        .query_row([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .optional()?
    else {
        return Ok(false);
    };
    let end = if kind == "images" {
        let end: Option<i64> = tx
            .prepare_cached(
                "SELECT max(id) FROM (SELECT id FROM files WHERE id>? ORDER BY id LIMIT 512)",
            )?
            .query_row([cursor], |r| r.get(0))?;
        if let Some(last) = end {
            tx.execute(
                "DELETE FROM images WHERE file>? AND file<=?",
                (cursor, last),
            )?;
            tx.execute("UPDATE files SET status='Metadata only' WHERE id>? AND id<=? AND category='image' AND status!='Metadata only'",(cursor,last))?;
        }
        end
    } else if kind == "filter" {
        let (root,filters)=tx.prepare_cached("SELECT root,exclusions,rules,patterns FROM locations,settings WHERE locations.id=?")?
            .query_row([id],|r|Ok((path(r.get(0)?),Filters::from_row(r,1,2)?)))?;
        let mut stmt = tx.prepare_cached(
            "SELECT k.file,f.path FROM links k CROSS JOIN files f ON f.id=k.file
          WHERE k.location=? AND k.file>? ORDER BY k.file LIMIT 256",
        )?;
        let mut rows = stmt.query((id, cursor))?;
        let mut end = None;
        let mut remove = Vec::new();
        while let Some(r) = rows.next()? {
            let file = r.get(0)?;
            end = Some(file);
            if filters.excludes(&root, &path(r.get(1)?), false) {
                remove.push(file);
            }
        }
        drop(rows);
        let mut del = tx.prepare_cached("DELETE FROM links WHERE location=? AND file=?")?;
        for file in remove {
            del.execute((id, file))?;
        }
        end
    } else {
        // No filesystem reads are needed, even for disconnected volumes.
        let removed = tx
            .prepare_cached(
                "DELETE FROM links WHERE location=?1 AND file IN
          (SELECT file FROM links WHERE location=?1 ORDER BY file LIMIT 256)",
            )?
            .execute([id])?;
        if removed > 0 {
            return Ok(true);
        }
        if kind == "remove" {
            tx.execute("DELETE FROM locations WHERE id=?", [id])?;
        }
        None
    };
    if let Some(last) = end {
        tx.execute(
            "UPDATE privacy_cleanup SET cursor=? WHERE location=?",
            (last, id),
        )?;
    } else {
        tx.execute("DELETE FROM privacy_cleanup WHERE location=?", [id])?;
    }
    Ok(true)
}
