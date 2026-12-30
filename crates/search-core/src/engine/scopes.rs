// Scans, backfills and manual retries already serialize on Engine::indexing.
// Publish that owner's scope before waiting, so an incoming stream of live
// batches cannot starve it. The live coordinator takes at most one batch.
// Neither side waits for admission, filesystem I/O or SQLite under this mutex.
use super::*;
use std::sync::{Condvar, MutexGuard};

enum Owner {
    Document,
    Scan(PathBuf),
}
#[derive(Default)]
pub(super) struct Slots {
    owner: Option<Owner>,
    live: Option<PathBuf>,
}
impl Slots {
    pub fn allows(&self, root: &Path) -> bool {
        match &self.owner {
            None => true,
            Some(Owner::Document) => false,
            Some(Owner::Scan(scan)) => !root.starts_with(scan) && !scan.starts_with(root),
        }
    }
    pub fn start_live<'a>(&mut self, scopes: &'a Scopes, root: &Path) -> LiveSlot<'a> {
        debug_assert!(self.live.is_none() && self.allows(root));
        self.live = Some(root.to_owned());
        LiveSlot(scopes)
    }
}
#[derive(Default)]
pub(super) struct Scopes {
    pub slots: Mutex<Slots>,
    finished: Condvar,
}
pub(super) struct LiveSlot<'a>(&'a Scopes);
impl Drop for LiveSlot<'_> {
    fn drop(&mut self) {
        self.0.slots.lock().unwrap().live = None;
        self.0.finished.notify_one();
    }
}
pub(super) struct IndexSlot<'a> {
    engine: &'a Engine,
    _serial: MutexGuard<'a, ()>,
}
impl Drop for IndexSlot<'_> {
    fn drop(&mut self) {
        self.engine.scopes.slots.lock().unwrap().owner = None;
        self.engine.wake_live();
    }
}
impl Engine {
    pub(super) fn reserve<'a>(
        &'a self,
        serial: MutexGuard<'a, ()>,
        root: Option<&Path>,
        wait: bool,
    ) -> Result<IndexSlot<'a>> {
        let mut slots = self.scopes.slots.lock().unwrap();
        debug_assert!(slots.owner.is_none());
        slots.owner = Some(root.map_or(Owner::Document, |p| Owner::Scan(p.to_owned())));
        while slots.live.as_deref().is_some_and(|p| !slots.allows(p)) {
            if !wait {
                slots.owner = None;
                return Err(Error::InvalidQuery);
            }
            slots = self.scopes.finished.wait(slots).unwrap();
        }
        Ok(IndexSlot {
            engine: self,
            _serial: serial,
        })
    }
}
