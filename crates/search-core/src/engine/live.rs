// The watcher owns no database connection. Every update enters the scan worker's
// serialization gate and commits under the existing writer mutex.
use super::*;
use notify::{Config, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Condvar, Weak},
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy)]
pub struct LiveConfig {
    pub capacity: usize,
    pub debounce: Duration,
    pub max_delay: Duration,
}
impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            capacity: 4096,
            debounce: Duration::from_millis(100),
            max_delay: Duration::from_millis(400),
        }
    }
}
#[derive(Default, Clone, Copy, Serialize, Debug)]
pub struct LiveMetrics {
    pub events: u64,
    pub coalesced: u64,
    pub overflow: u64,
    pub recoveries: u64,
    pub peak: usize,
    pub batches: u64,
    pub changes: u64,
    pub registrations: usize,
    pub directories: usize,
}
#[derive(PartialEq)]
pub(super) struct Spec {
    pub id: i64,
    pub epoch: i64,
    pub root: PathBuf,
    pub anchor: String,
    pub cap: usize,
    pub images: bool,
    pub rules: Filters,
    pub data: PathBuf,
}
impl Spec {
    pub fn available(&self) -> bool {
        self.root
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && !unsafe_entry(&m) && identity(&m) == self.anchor)
            && self.root.canonicalize().as_ref().ok() == Some(&self.root)
    }
    pub fn accepts(&self, p: &Path) -> bool {
        if p.starts_with(&self.data)
            || excluded(&self.root, "")
            || (self.rules.excludes(&self.root, p, false)
                && self.rules.excludes(&self.root, p, true))
        {
            return false;
        }
        let Ok(relative) = p.strip_prefix(&self.root) else {
            return false;
        };
        relative.components().all(|part|matches!(part,std::path::Component::Normal(name) if !excluded(Path::new(name),"")))
    }
}
pub(super) struct Batch {
    pub paths: BTreeSet<PathBuf>,
    pub reconcile: bool,
    pub lost: bool,
    pub fault: bool,
    first: Instant,
    last: Instant,
}
impl Batch {
    fn new(now: Instant) -> Self {
        Self {
            paths: Default::default(),
            reconcile: false,
            lost: false,
            fault: false,
            first: now,
            last: now,
        }
    }
    fn due(&self, c: LiveConfig) -> Instant {
        (self.first + c.max_delay).min(self.last + c.debounce)
    }
}
#[derive(Default)]
struct Queue {
    paused: bool,
    desired: BTreeMap<i64, Arc<Spec>>,
    pending: BTreeMap<i64, Batch>,
    status: BTreeMap<i64, &'static str>,
    depth: usize,
    refresh: bool,
    closed: bool,
    running: bool,
    metrics: LiveMetrics,
}
struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    config: LiveConfig,
    notify: Box<dyn Fn(Snapshot) + Send + Sync>,
}
pub(super) struct Live {
    shared: Arc<Shared>,
    engine: Weak<Engine>,
    handle: Mutex<Option<JoinHandle<()>>>,
}
impl Engine {
    // Attach once. An empty set of opt-ins allocates no watcher or worker thread.
    pub fn listen(
        self: &Arc<Self>,
        config: LiveConfig,
        notify: impl Fn(Snapshot) + Send + Sync + 'static,
    ) -> Result<()> {
        if config.capacity == 0
            || config.capacity > 65536
            || config.debounce.is_zero()
            || config.max_delay > Duration::from_secs(10)
            || config.max_delay < config.debounce
        {
            return Err(Error::InvalidQuery);
        }
        self.live
            .set(Live {
                engine: Arc::downgrade(self),
                handle: Mutex::default(),
                shared: Arc::new(Shared {
                    queue: Mutex::default(),
                    wake: Condvar::new(),
                    config,
                    notify: Box::new(notify),
                }),
            })
            .map_err(|_| Error::InvalidQuery)?;
        self.wake_live();
        self.start_recognition()?;
        self.start_meaning()?;
        self.start_vision()?;
        self.refresh_live()
    }
    pub(super) fn notify_ocr(&self) {
        if let Some(live) = self.live.get()
            && let Ok(s) = self.snapshot()
        {
            (live.shared.notify)(s)
        }
    }
    pub(super) fn wake_live(&self) {
        if let Some(l) = self.live.get() {
            let mut q = l.shared.queue.lock().unwrap();
            q.paused = self.policy.paused();
            l.shared.wake.notify_one();
        }
    }
    pub fn live_metrics(&self) -> LiveMetrics {
        self.live
            .get()
            .map(|l| l.shared.queue.lock().unwrap().metrics)
            .unwrap_or_default()
    }
    pub fn stop_live(&self) {
        if let Some(l) = self.live.get() {
            l.close()
        }
    }
    pub(super) fn watch_status(
        &self,
        id: i64,
        mode: i64,
        epoch: i64,
    ) -> (&'static str, Option<usize>) {
        match mode {
            0 => return ("Off", None),
            2 => return ("Paused", None),
            _ => {}
        }
        let Some(l) = self.live.get() else {
            return ("Starting", None);
        };
        let q = l.shared.queue.lock().unwrap();
        if q.desired.get(&id).is_none_or(|s| s.epoch != epoch) {
            return ("Starting", None);
        }
        (
            *q.status.get(&id).unwrap_or(&"Starting"),
            q.pending
                .get(&id)
                .filter(|b| !b.reconcile)
                .map(|b| b.paths.len()),
        )
    }
    pub(super) fn refresh_live(&self) -> Result<()> {
        let Some(l) = self.live.get() else {
            return Ok(());
        };
        let mut handle = l.handle.lock().unwrap();
        let mut desired = BTreeMap::new();
        {
            let lock = self.db.lock().unwrap();
            let mut query=lock.connection().prepare_cached("SELECT locations.id,root,anchor,live_epoch,cap,exclusions,images,rules,patterns FROM locations,settings WHERE enabled AND live=1 AND NOT EXISTS(SELECT 1 FROM privacy_cleanup WHERE location=locations.id)")?;
            let mut rows = query.query([])?;
            while let Some(r) = rows.next()? {
                let id = r.get(0)?;
                desired.insert(
                    id,
                    Arc::new(Spec {
                        id,
                        root: path(r.get(1)?),
                        anchor: r.get(2)?,
                        epoch: r.get(3)?,
                        cap: r.get(4)?,
                        rules: Filters::from_row(r, 5, 7)?,
                        images: r.get(6)?,
                        data: self.file.parent().unwrap().to_owned(),
                    }),
                );
            }
        }
        let shared = &l.shared;
        let mut q = shared.queue.lock().unwrap();
        if q.closed || q.desired == desired {
            return Ok(());
        }
        let removed: Vec<_> = q
            .desired
            .iter()
            .filter(|(id, s)| desired.get(id) != Some(s))
            .map(|(id, _)| *id)
            .collect();
        for id in removed {
            if let Some(b) = q.pending.remove(&id) {
                q.depth -= b.paths.len()
            }
            q.status.remove(&id);
        }
        q.desired = desired;
        q.refresh = true;
        if !q.running && !q.desired.is_empty() {
            let weak = l.engine.clone();
            let inbox = shared.clone();
            let scopes = self.scopes.clone();
            match thread::Builder::new()
                .name("live-index".into())
                .spawn(move || run(weak, inbox, scopes))
            {
                Ok(h) => {
                    *handle = Some(h);
                    q.running = true
                }
                Err(_) => {
                    let ids: Vec<_> = q.desired.keys().copied().collect();
                    for id in ids {
                        q.status.insert(id, "Error");
                    }
                }
            }
        }
        shared.wake.notify_one();
        Ok(())
    }
}
impl Live {
    fn close(&self) {
        let mut h = self.handle.lock().unwrap();
        {
            let mut q = self.shared.queue.lock().unwrap();
            q.closed = true;
            q.pending.clear();
            q.desired.clear();
        }
        self.shared.wake.notify_one();
        if let Some(handle) = h.take()
            && handle.thread().id() != thread::current().id()
        {
            let _ = handle.join();
            let mut q = self.shared.queue.lock().unwrap();
            q.metrics.registrations = 0;
            q.metrics.directories = 0;
            q.running = false;
            q.depth = 0;
        }
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        self.close();
    }
}
impl Shared {
    fn enqueue(&self, s: &Spec, event: notify::Result<notify::Event>) {
        let now = Instant::now();
        let fault = event.is_err();
        let mut lost = fault
            || event
                .as_ref()
                .is_ok_and(|e| e.need_rescan() || e.paths.is_empty() || e.paths.len() > 2);
        let paths = event.map(|e| e.paths).unwrap_or_default();
        let mut q = self.queue.lock().unwrap();
        if !q.current(s) {
            return;
        }
        q.metrics.events += 1;
        let mut batch = q.pending.remove(&s.id).unwrap_or_else(|| Batch::new(now));
        batch.last = now;
        batch.fault |= fault;
        if !lost && !batch.reconcile {
            for p in paths {
                if !p.starts_with(&s.root) {
                    lost = true;
                    break;
                }
                if !s.accepts(&p) {
                    continue;
                }
                if batch.paths.contains(&p) {
                    q.metrics.coalesced += 1;
                    continue;
                }
                if q.depth >= self.config.capacity {
                    lost = true;
                    break;
                }
                batch.paths.insert(p);
                q.depth += 1;
                q.metrics.peak = q.metrics.peak.max(q.depth);
            }
        }
        if lost {
            q.depth -= batch.paths.len();
            batch.paths.clear();
            batch.reconcile = true;
            if !batch.lost {
                q.metrics.overflow += 1
            }
            batch.lost = true;
        }
        if !batch.paths.is_empty() || batch.reconcile {
            q.pending.insert(s.id, batch);
            self.wake.notify_one();
        }
    }
    fn emit(&self, e: &Engine) {
        if let Ok(snapshot) = e.snapshot() {
            (self.notify)(snapshot)
        }
    }
}
impl Queue {
    fn current(&self, s: &Spec) -> bool {
        !self.closed && self.desired.get(&s.id).is_some_and(|v| v.epoch == s.epoch)
    }
}
pub(super) struct Registration {
    pub spec: Arc<Spec>,
    watcher: RecommendedWatcher,
    pub dirs: BTreeMap<PathBuf, String>,
    retries: u8,
}
impl Registration {
    fn new(s: Arc<Spec>, shared: &Arc<Shared>) -> Result<Self> {
        if !cfg!(any(target_os = "linux", windows, target_os = "macos"))
            || !s.available()
            || !s.accepts(&s.root)
            || s.rules.excludes(&s.root, &s.root, true)
        {
            return Err(Error::InvalidQuery);
        }
        let weak = Arc::downgrade(shared);
        let spec = s.clone();
        let config = Config::default()
            .with_follow_symlinks(false)
            .with_event_kinds(EventKindMask::CORE | EventKindMask::ACCESS_CLOSE)
            .with_fsevent_latency(Duration::from_millis(50));
        let watcher = RecommendedWatcher::new(
            move |event| {
                if let Some(inbox) = weak.upgrade() {
                    inbox.enqueue(&spec, event)
                }
            },
            config,
        )
        .map_err(|_| Error::InvalidQuery)?;
        let mut reg = Self {
            watcher,
            spec: s.clone(),
            dirs: Default::default(),
            retries: 0,
        };
        reg.register(&s.root)?;
        Ok(reg)
    }
    pub fn register(&mut self, p: &Path) -> Result<()> {
        if !cfg!(target_os = "linux") && p != self.spec.root {
            return Ok(());
        }
        let m = p.symlink_metadata().map_err(|_| Error::InvalidQuery)?;
        if unsafe_entry(&m) || !m.is_dir() {
            return Err(Error::InvalidQuery);
        }
        let native = identity(&m);
        if self.dirs.get(p) == Some(&native) {
            return Ok(());
        }
        self.forget(p);
        #[cfg(target_os = "linux")]
        self.watcher
            .watch_with(
                p,
                notify::WatchPathConfig::new(RecursiveMode::NonRecursive)
                    .with_dereference_symlinks(false),
            )
            .map_err(|_| Error::InvalidQuery)?;
        #[cfg(not(target_os = "linux"))]
        {
            if p != self.spec.root {
                return Ok(());
            }
            self.watcher
                .watch(p, RecursiveMode::Recursive)
                .map_err(|_| Error::InvalidQuery)?;
        }
        self.dirs.insert(p.to_owned(), native);
        Ok(())
    }
    pub fn forget(&mut self, p: &Path) {
        if self.dirs.remove(p).is_some() {
            let _ = self.watcher.unwatch(p);
        }
    }
}

fn run(owner: Weak<Engine>, shared: Arc<Shared>, scopes: Arc<scopes::Scopes>) {
    let mut registered = BTreeMap::<i64, Registration>::new();
    let mut last = Instant::now() - Duration::from_secs(1);
    loop {
        let mut q = shared.queue.lock().unwrap();
        if q.closed {
            return;
        }
        if q.refresh {
            q.refresh = false;
            let desired = q.desired.clone();
            drop(q);
            // Never join a native callback thread under its queue lock.
            registered.retain(|id, r| desired.get(id) == Some(&r.spec));
            for (id, s) in desired {
                if registered.contains_key(&id) {
                    continue;
                }
                let result = Registration::new(s.clone(), &shared);
                let mut q = shared.queue.lock().unwrap();
                if !q.current(&s) {
                    continue;
                }
                if let Ok(reg) = result {
                    registered.insert(id, reg);
                    q.status.insert(id, "Starting");
                    let mut batch = Batch::new(Instant::now());
                    batch.reconcile = true;
                    if let Some(old) = q.pending.insert(id, batch) {
                        q.depth -= old.paths.len();
                    }
                } else {
                    drop(q);
                    let status = if s.available() {
                        "Error"
                    } else {
                        "Unavailable"
                    };
                    let mut q = shared.queue.lock().unwrap();
                    if q.current(&s) {
                        q.status.insert(id, status);
                    }
                }
            }
            let mut q = shared.queue.lock().unwrap();
            q.metrics.registrations = registered.len();
            q.metrics.directories = registered.values().map(|r| r.dirs.len()).sum();
            if q.desired.is_empty() && !q.refresh {
                q.running = false;
                return;
            }
            drop(q);
            if let Some(e) = owner.upgrade() {
                shared.emit(&e)
            }
            continue;
        }
        if q.paused {
            drop(shared.wake.wait(q).unwrap());
            continue;
        }
        // Select the oldest eligible batch. A parent or descendant waiting
        // on a scan must not also block disjoint locations. Check and claim
        // under the queue lock so a release notification cannot be lost.
        let mut slots = scopes.slots.lock().unwrap();
        let Some((id, due)) = q
            .pending
            .iter()
            .filter(|(id, _)| q.desired.get(id).is_some_and(|s| slots.allows(&s.root)))
            .map(|(&id, b)| (id, b.due(shared.config)))
            .min_by_key(|(_, due)| *due)
        else {
            drop(slots);
            drop(shared.wake.wait(q).unwrap());
            continue;
        };
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            drop(slots);
            drop(shared.wake.wait_timeout(q, wait).unwrap());
            continue;
        }
        let batch = q.pending.remove(&id).unwrap();
        q.depth -= batch.paths.len();
        let Some(reg) = registered.get_mut(&id) else {
            continue;
        };
        let s = reg.spec.clone();
        let slot = slots.start_live(&scopes, &s.root);
        drop(slots);
        q.status.insert(
            id,
            if batch.reconcile {
                "Reconciling"
            } else {
                "Updating"
            },
        );
        drop(q);
        let Some(e) = owner.upgrade() else { return };
        let current = || shared.queue.lock().unwrap().current(&s);
        let mut progress = || {
            if last.elapsed() >= Duration::from_millis(250) {
                shared.emit(&e);
                last = Instant::now();
            }
        };
        progress();
        let paused = std::cell::Cell::new(false);
        let permitted = || {
            if e.policy.paused() {
                paused.set(true);
                return false;
            }
            current()
        };
        let result = e.apply_changes(reg, &batch, &permitted, &mut progress);
        drop(slot);
        if !current() {
            continue;
        }
        // A file may have changed between extraction and commit. Recover with
        // a bounded number of debounced passes, then require explicit retry.
        if paused.get() || (result.is_err() && !batch.fault && reg.retries < 2 && s.available()) {
            if !paused.get() {
                reg.retries += 1;
            }
            let mut q = shared.queue.lock().unwrap();
            if q.current(&s) {
                let mut retry = Batch::new(Instant::now());
                retry.reconcile = true;
                retry.lost = true;
                retry.fault = batch.fault;
                if let Some(old) = q.pending.insert(id, retry) {
                    q.depth -= old.paths.len();
                    q.pending.get_mut(&id).unwrap().fault |= old.fault;
                }
            }
            continue;
        }
        reg.retries = 0;
        let status = if !s.available() {
            "Unavailable"
        } else if batch.fault || result.is_err() {
            "Error"
        } else {
            "Watching"
        };
        if status != "Watching" {
            registered.remove(&id);
        }
        {
            let mut q = shared.queue.lock().unwrap();
            if !q.current(&s) {
                continue;
            }
            q.status.insert(id, status);
            q.metrics.batches += 1;
            q.metrics.registrations = registered.len();
            q.metrics.directories = registered.values().map(|r| r.dirs.len()).sum();
            if let Ok(n) = result {
                q.metrics.changes += n;
                if batch.lost {
                    q.metrics.recoveries += 1;
                }
            }
        }
        shared.emit(&e);
        last = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::{
        Event, EventKind,
        event::{ModifyKind, RenameMode},
    };
    #[test]
    fn unpaired_renames_and_duplicates_have_bounded_delay() {
        let s = Arc::new(Spec {
            id: 1,
            epoch: 2,
            root: "work".into(),
            anchor: String::new(),
            cap: 32,
            images: true,
            rules: Filters {
                global: Default::default(),
                patterns: false,
                local: crate::exclusions::Rules::legacy("hidden"),
            },
            data: "database".into(),
        });
        let inbox = Shared {
            queue: Default::default(),
            wake: Condvar::new(),
            config: LiveConfig {
                capacity: 2,
                ..Default::default()
            },
            notify: Box::new(|_| {}),
        };
        inbox.queue.lock().unwrap().desired.insert(1, s.clone());
        for (path, mode) in [
            ("new", RenameMode::To),
            ("hidden", RenameMode::To),
            ("old", RenameMode::From),
            ("new", RenameMode::To),
        ] {
            inbox.enqueue(
                &s,
                Ok(Event::new(EventKind::Modify(ModifyKind::Name(mode)))
                    .add_path(s.root.join(path))),
            );
        }
        {
            let mut q = inbox.queue.lock().unwrap();
            assert_eq!(q.depth, 2);
            assert_eq!(q.metrics.coalesced, 1);
            let b = q.pending.get_mut(&1).unwrap();
            b.last = b.first + Duration::from_secs(2);
            assert_eq!(b.due(inbox.config), b.first + inbox.config.max_delay);
        }
        inbox.enqueue(&s, Ok(Event::default().add_path(s.root.join("another"))));
        let mut q = inbox.queue.lock().unwrap();
        assert!(q.pending[&1].lost);
        assert_eq!(q.depth, 0);
        q.desired.clear();
        drop(q);
        inbox.enqueue(&s, Err(notify::Error::generic("stale")));
        assert!(!inbox.queue.lock().unwrap().pending[&1].fault);
    }
}
