use super::live::{Batch, Registration, Spec};
use super::*;
use std::{collections::BTreeSet, io::ErrorKind};

impl Spec {
    // Check every component below the authorized anchor before opening anything.
    // A missing descendant can be removed only while the root remains accessible.
    pub(super) fn inspect(&self, p: &Path) -> Result<Option<fs::Metadata>> {
        if !self.accepts(p) {
            return Err(Error::InvalidQuery);
        }
        let mut here = self.root.clone();
        for name in p.strip_prefix(&self.root).unwrap() {
            here.push(name);
            match here.symlink_metadata() {
                #[cfg(unix)]
                Ok(ref m)
                    if !self
                        .anchor
                        .starts_with(&format!("{}:", std::os::unix::fs::MetadataExt::dev(m))) =>
                {
                    return Err(Error::InvalidQuery);
                }
                Ok(m) if unsafe_entry(&m) => return Ok(None),
                Ok(m) if here == p => {
                    return Ok((!self.rules.excludes(&self.root, p, m.is_dir())).then_some(m));
                }
                Ok(m) if !m.is_dir() => return Ok(None),
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(Error::InvalidQuery),
            }
        }
        if self.rules.excludes(&self.root, p, true) {
            return Ok(None);
        }
        self.root
            .symlink_metadata()
            .map(Some)
            .map_err(|_| Error::InvalidQuery)
    }
    fn guard(&self, c: &rusqlite::Connection) -> Result<()> {
        c.query_row("SELECT 1 FROM locations WHERE enabled AND live=1 AND id=? AND live_epoch=? AND anchor=?",(self.id,self.epoch,&self.anchor),|_|Ok(()))
    }
}

pub(super) fn invalidate(changed: &mut [bool; 7], category: &str) {
    changed[0] = true;
    changed[match category {
        "document" => 1,
        "image" => 2,
        "video" => 3,
        "audio" => 4,
        "archive" => 5,
        _ => 6,
    }] = true;
}

struct Work<'a> {
    engine: &'a Engine,
    spec: &'a Spec,
    parsers: crate::photos::Batch,
    active: &'a dyn Fn() -> bool,
    progress: &'a mut dyn FnMut(),
    turn: Option<resources::Turn<'a>>,
    remaining: usize,
    batch: Vec<Item>,
    bytes: usize,
    changes: u64,
    unreadable: bool,
    started: Instant,
}
impl Work<'_> {
    fn validate(&self) -> Result<()> {
        if !(self.active)() || !self.spec.available() {
            return Err(Error::InvalidQuery);
        }
        Ok(())
    }
    // Charge cheap work per bounded turn, including traversing directories
    // and missing paths. Previously each file incurred its own cooldown even
    // when reconciliation only had to confirm an unchanged row.
    fn admit(&mut self) -> Result<()> {
        if self.remaining == 0 || self.engine.policy.busy() {
            self.turn.take();
        }
        if self.turn.is_none() {
            let turn = self
                .engine
                .policy
                .enter(resources::Work::Live, || !(self.active)())
                .ok_or(Error::InvalidQuery)?;
            self.remaining = turn.limit;
            self.turn = Some(turn);
        }
        self.remaining -= 1;
        Ok(())
    }
    fn stage(&mut self, p: &Path, m: &fs::Metadata, force: bool) -> Result<()> {
        if !m.is_file() || unsafe_entry(m) {
            return Ok(());
        }
        let known =
            self.engine
                .db
                .lock()
                .unwrap()
                .unchanged(p, m.len() as i64, stamp(m), &identity(m))?;
        if let Some(id) = known
            && stamp(m) != 0
            && (!force
                || (((is_document(p) && self.spec.cap > 0) || (is_photo(p) && self.spec.images))
                    && p.canonicalize().ok().as_deref() == Some(p)
                    && {
                        let status = self.engine.db.lock().unwrap().connection().query_row(
                            "SELECT status FROM files WHERE id=?",
                            [id],
                            |r| r.get::<_, String>(0),
                        )?;
                        matches_parsed(p, m, &status, self.active)
                    }))
        {
            self.batch.push(Item::Known(id))
        } else {
            if p.canonicalize().ok().as_deref() != Some(p) {
                return Err(Error::InvalidQuery);
            }
            self.validate()?;
            let mut entry = extract(
                p,
                m,
                self.spec.cap,
                self.spec.images,
                &mut self.parsers,
                || !(self.active)(),
            );
            // A direct write may arrive before the document trailer has landed.
            if is_parsed(p)
                && (entry.status.ends_with("|Failed")
                    || entry.status.ends_with("|Color unavailable")
                    || entry.status == "Unreadable")
            {
                std::thread::sleep(Duration::from_millis(120));
                self.validate()?;
                if stable(p, m) {
                    entry = extract(
                        p,
                        m,
                        self.spec.cap,
                        self.spec.images,
                        &mut self.parsers,
                        || !(self.active)(),
                    );
                }
            }
            self.unreadable |= entry.status == "Unreadable";
            // OCR is independent of palette extraction. A same-stamp image
            // write still invalidates text, but duplicate events can reuse it.
            let mut changed_ocr = false;
            if force
                && is_photo(p)
                && !self.spec.images
                && let Some(id) = known
            {
                let digest = self
                    .engine
                    .db
                    .lock()
                    .unwrap()
                    .connection()
                    .prepare_cached("SELECT coalesce(digest,'') FROM ocr_jobs WHERE file=?")?
                    .query_row([id], |r| r.get::<_, String>(0))
                    .optional()?;
                changed_ocr = digest.is_some_and(|hash| {
                    !matches_parsed(p, m, &format!("IMG1|0|{hash}|Indexed"), self.active)
                });
            }
            if !changed_ocr && let Some(id)=known && self.engine.db.lock().unwrap().connection().prepare_cached(
                "SELECT status=? AND (SELECT body FROM docs WHERE rowid=?) IS ? FROM files WHERE id=?")?.query_row(params![entry.status,id,&entry.text,id], |r|r.get::<_,bool>(0))? {
                self.batch.push(Item::Known(id));
            } else {
                self.bytes += entry.text.as_ref().map_or(0, String::len);
                self.batch.push(Item::New(entry));
            }
        }
        if (self.spec.images && is_photo(p)) || (self.spec.cap > 0 && is_document(p)) {
            self.remaining = 0;
        }
        if self.batch.len() >= self.turn.as_ref().unwrap().limit
            || self.bytes >= 2 * 1024 * 1024
            || self.started.elapsed() >= Duration::from_millis(250)
        {
            self.flush()?
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        if self.batch.is_empty() {
            return Ok(());
        }
        self.validate()?;
        // Resolve rename candidates outside the transaction. Only an unambiguous
        // absent Unix inode with one owner can transfer its stable search ID.
        let mut moves = Vec::with_capacity(self.batch.len());
        for item in &self.batch {
            #[cfg(unix)]
            let mut moved = None;
            #[cfg(not(unix))]
            let moved: Option<(i64, String)> = None;
            if let Item::New(entry) = item {
                let Some(m) = self.spec.inspect(&entry.path)? else {
                    return Err(Error::InvalidQuery);
                };
                if !m.is_file()
                    || identity(&m) != entry.identity
                    || stamp(&m) != entry.stamp
                    || m.len() != entry.size as u64
                {
                    return Err(Error::InvalidQuery);
                }
                #[cfg(unix)]
                if std::os::unix::fs::MetadataExt::nlink(&m) == 1 {
                    let previous=self.engine.db.lock().unwrap().connection().prepare_cached(
             "SELECT f.id,f.path,f.category FROM files f JOIN links l ON l.file=f.id WHERE f.identity=? AND f.size=? AND f.stamp=? AND l.location=?
              AND NOT EXISTS(SELECT 1 FROM files WHERE path=?) AND NOT EXISTS(SELECT 1 FROM links WHERE file=f.id AND location!=?)
              AND (SELECT count(*) FROM files WHERE identity=f.identity)=1")?
             .query_row(params![entry.identity,entry.size,entry.stamp,self.spec.id,key(&entry.path),self.spec.id],|r|Ok((r.get::<_,i64>(0)?,path(r.get(1)?),r.get::<_,String>(2)?))).optional()?;
                    if let Some((id, old, category)) = previous
                        && self.spec.accepts(&old)
                        && self.spec.inspect(&old)?.is_none()
                    {
                        moved = Some((id, category))
                    }
                }
            }
            moves.push(moved)
        }
        self.validate()?;
        let mut lock = self.engine.db.lock().unwrap();
        let tx = lock.transaction()?;
        self.spec.guard(&tx)?;
        let mut changed = [false; 7];
        {
            let mut link = tx.prepare_cached("INSERT OR IGNORE INTO links VALUES(?,?)")?;
            let mut seen = tx.prepare_cached("INSERT OR IGNORE INTO live_seen VALUES(?)")?;
            for (item, rename) in self.batch.drain(..).zip(moves) {
                let known = matches!(item, Item::Known(_));
                let id = match item {
                    Item::Known(id) => id,
                    Item::New(entry) => {
                        if let Some((id, category)) = rename {
                            storage::relocate(&tx, id, &entry)?;
                            invalidate(&mut changed, &category);
                        }
                        invalidate(&mut changed, entry.category);
                        self.changes += 1;
                        let id = storage::save(&tx, &entry)?;
                        self.engine.previews.changed(id);
                        id
                    }
                };
                // Membership alone can change a location-filtered result.
                if link.execute((self.spec.id, id))? != 0 && known {
                    changed.fill(true)
                }
                seen.execute([id])?;
            }
        }
        tx.commit()?;
        self.engine.bump(changed);
        self.engine.meaning.wake();
        self.engine.vision.wake();
        if changed[1] || changed[2] {
            self.engine.ocr.wake();
        }
        drop(lock);
        self.turn.take();
        self.bytes = 0;
        self.started = Instant::now();
        (self.progress)();
        Ok(())
    }
    // Group unrelated deletions in one commit. Look up candidates using the
    // path index before probing ownership, including a former directory's children.
    fn prune(&mut self, scopes: &[PathBuf]) -> Result<()> {
        let mut offset = 0;
        while offset < scopes.len() {
            let Some(_turn) = self
                .engine
                .policy
                .enter(resources::Work::Live, || !(self.active)())
            else {
                return Err(Error::InvalidQuery);
            };
            self.validate()?;
            let mut lock = self.engine.db.lock().unwrap();
            let tx = lock.transaction()?;
            self.spec.guard(&tx)?;
            let mut count = 0;
            let mut changed = [false; 7];
            while offset < scopes.len() && count < 128 {
                let p = &scopes[offset];
                let (lower, upper) = storage::descendants(p);
                let limit = 128 - count;
                let rows = tx
                    .prepare_cached(
                        "SELECT f.id, f.category
                     FROM files f CROSS JOIN links l ON f.id=l.file
                     WHERE (f.path=? OR (f.path>=? AND f.path<?)) AND l.location=?
                     AND NOT EXISTS(SELECT 1 FROM live_seen WHERE id=f.id) LIMIT ?",
                    )?
                    .query_map(params![key(p), lower, upper, self.spec.id, limit], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<Result<Vec<_>>>()?;
                let n = rows.len();
                let mut remove =
                    tx.prepare_cached("DELETE FROM links WHERE location=? AND file=?")?;
                for (id, category) in rows {
                    remove.execute((self.spec.id, id))?;
                    self.engine.previews.changed(id);
                    invalidate(&mut changed, &category);
                }
                count += n;
                if n < limit {
                    offset += 1
                }
            }
            tx.commit()?;
            if count > 0 {
                self.changes += count as u64;
                self.engine.bump(changed);
            }
            drop(lock);
            (self.progress)();
        }
        Ok(())
    }
}
impl Engine {
    pub(super) fn bump(&self, changed: [bool; 7]) {
        let mut rev = self.updates.lock().unwrap();
        for (n, affected) in rev.iter_mut().zip(changed) {
            *n += u64::from(affected)
        }
    }
    pub(super) fn apply_changes(
        &self,
        reg: &mut Registration,
        batch: &Batch,
        active: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(),
    ) -> Result<u64> {
        let spec = reg.spec.clone();
        let mut work = Work {
            engine: self,
            spec: &spec,
            parsers: Default::default(),
            active,
            progress,
            turn: None,
            remaining: 0,
            batch: Vec::new(),
            bytes: 0,
            changes: 0,
            unreadable: false,
            started: Instant::now(),
        };
        work.validate()?;
        self.db
            .lock()
            .unwrap()
            .connection()
            .execute_batch("CREATE TEMP TABLE IF NOT EXISTS live_seen(id INTEGER PRIMARY KEY); DELETE FROM live_seen")?;
        let mut scopes = Vec::<PathBuf>::new();
        let mut missing = Vec::new();
        let mut visited = BTreeSet::new();
        let paths = if batch.reconcile {
            BTreeSet::from([spec.root.clone()])
        } else {
            batch.paths.clone()
        };
        // Remove stale watch descriptors before adding new paths for a moved inode.
        if cfg!(target_os = "linux") {
            for p in &paths {
                let stale: Vec<_> = reg
                    .dirs
                    .range(p.clone()..)
                    .take_while(|(d, _)| d.starts_with(p))
                    .filter(|(d, _)| **d != spec.root)
                    .map(|(d, id)| (d.clone(), id.clone()))
                    .collect();
                for (dir, id) in stale {
                    if !active() {
                        return Err(Error::InvalidQuery);
                    }
                    if !spec
                        .inspect(&dir)?
                        .is_some_and(|m| m.is_dir() && identity(&m) == id)
                    {
                        reg.forget(&dir);
                    }
                }
            }
        }
        for p in &paths {
            if !active() {
                return Err(Error::InvalidQuery);
            }
            if scopes.last().is_some_and(|parent| p.starts_with(parent)) {
                continue;
            }
            work.admit()?;
            match spec.inspect(p)? {
                Some(m) if m.is_dir() => {
                    scopes.push(p.clone());
                    // Register each directory before listing children. Never enter
                    // excluded, reparse, placeholder or inaccessible subtrees.
                    reg.register(p)?;
                    let list = |dir: &Path| fs::read_dir(dir).map_err(|_| Error::InvalidQuery);
                    let mut stack = vec![list(p)?];
                    while let Some(dir) = stack.last_mut() {
                        if !active() {
                            return Err(Error::InvalidQuery);
                        }
                        work.admit()?;
                        let Some(item) = dir.next() else {
                            stack.pop();
                            continue;
                        };
                        let file = item.map_err(|_| Error::InvalidQuery)?.path();
                        if !spec.accepts(&file) {
                            continue;
                        }
                        let Some(m) = spec.inspect(&file)? else {
                            continue;
                        };
                        if m.is_dir() {
                            if file.canonicalize().ok().as_deref() != Some(&file) {
                                return Err(Error::InvalidQuery);
                            }
                            reg.register(&file)?;
                            stack.push(list(&file)?);
                        } else {
                            work.stage(&file, &m, batch.reconcile || batch.paths.contains(&file))?;
                        }
                    }
                }
                Some(m) if m.is_file() => {
                    work.stage(p, &m, true)?;
                    if !batch.reconcile {
                        visited.insert(p.clone());
                    }
                }
                _ => {
                    missing.push(p.clone());
                    scopes.push(p.clone())
                }
            }
        }
        work.flush()?;
        work.turn.take();
        for p in missing {
            if spec.inspect(&p)?.is_some() {
                return Err(Error::InvalidQuery);
            }
        }
        // If a regular file replaced a directory, remove the old descendants.
        scopes.extend(visited);
        for chunk in scopes.chunks(128) {
            work.prune(chunk)?
        }
        work.validate()?;
        if batch.fault || work.unreadable {
            return Err(Error::InvalidQuery);
        }
        self.db.lock().unwrap().connection().execute("UPDATE locations SET last_sync=unixepoch() WHERE id=? AND live_epoch=? AND enabled AND live=1",(spec.id,spec.epoch))?;
        Ok(work.changes)
    }
}
