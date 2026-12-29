//! One FIFO of bounded turns for the existing workers. No scheduler thread.
use super::*;
use std::{collections::VecDeque, sync::Condvar};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub enum ResourceMode {
    #[default]
    Balanced,
    BatterySaver,
    Performance,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct ResourcePreferences {
    pub mode: ResourceMode,
    pub automatic: bool,
    pub paused: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub(super) enum Work {
    Scan,
    Live,
    Documents,
    Ocr,
    Semantic,
    Visual,
}
use Work::*;

#[derive(Debug, Serialize)]
pub struct Resources {
    #[serde(flatten)]
    pub preferences: ResourcePreferences,
    pub effective: ResourceMode,
    pub battery: Option<bool>,
    pub waiting: usize,
    active: Option<Work>,
    pub text_loaded: bool,
    pub visual_loaded: bool,
}

#[derive(Default)]
struct State {
    prefs: ResourcePreferences,
    battery: Option<bool>,
    closed: bool,
    active: Option<Work>,
    waiting: VecDeque<(u64, Work)>,
    ticket: u64,
    revision: u64,
    foreground: usize,
    next: Option<Instant>,
}
impl State {
    fn mode(&self) -> ResourceMode {
        if self.battery == Some(true) && self.prefs.automatic {
            ResourceMode::BatterySaver
        } else {
            self.prefs.mode
        }
    }
    fn deferred(&self) -> bool {
        self.prefs.paused || self.mode() == ResourceMode::BatterySaver
    }
}

#[derive(Default)]
pub(super) struct Policy {
    state: Mutex<State>,
    changed: Condvar,
}
pub(super) struct Turn<'a> {
    policy: &'a Policy,
    pub limit: usize,
}
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut s = self.policy.state.lock().unwrap();
        let task = s.active.take().unwrap();
        let ms = match (s.mode(), task) {
            (ResourceMode::BatterySaver, _) => 20,
            (ResourceMode::Balanced, Visual) => 6,
            (ResourceMode::Balanced, Semantic) => 2,
            _ => 0,
        };
        // A cool-down is enforced only if more work arrives.
        s.next = (ms > 0).then(|| Instant::now() + Duration::from_millis(ms));
        self.policy.changed.notify_all();
    }
}

pub(super) struct Interactive<'a>(&'a Policy);
impl Drop for Interactive<'_> {
    fn drop(&mut self) {
        let mut s = self.0.state.lock().unwrap();
        s.foreground -= 1;
        if s.foreground == 0 {
            self.0.changed.notify_all();
        }
    }
}
impl Policy {
    pub fn foreground(&self) -> Interactive<'_> {
        self.state.lock().unwrap().foreground += 1;
        Interactive(self)
    }
    pub fn busy(&self) -> bool {
        self.state.lock().unwrap().foreground != 0
    }
    pub fn paused(&self) -> bool {
        self.state.lock().unwrap().prefs.paused
    }
    pub fn signal(&self) {
        self.state.lock().unwrap().revision += 1;
        self.changed.notify_all();
    }
    pub fn shutdown(&self) {
        self.state.lock().unwrap().closed = true;
        self.signal();
    }
    // At most one waiting turn per existing worker. Never hold the writer,
    // a model mutex or the live queue lock while waiting for admission.
    pub fn enter(&self, work: Work, cancel: impl Fn() -> bool) -> Option<Turn<'_>> {
        let mut s = self.state.lock().unwrap();
        // Six producer classes. Extra retries after a generation change
        // wait outside the queue until an existing ticket is retired.
        while s.waiting.len() >= 6 && !s.closed {
            s = self.changed.wait(s).unwrap();
        }
        if s.closed {
            return None;
        }
        s.ticket += 1;
        let ticket = s.ticket;
        s.waiting.push_back((ticket, work));
        let patience = Instant::now() + Duration::from_millis(250);
        loop {
            // Cancellation checks may acquire the writer. Avoid lock inversion
            // and also avoid missing changes while the mutex was released.
            let revision = s.revision;
            drop(s);
            let cancelled = cancel();
            s = self.state.lock().unwrap();
            if s.revision != revision {
                continue;
            }
            if s.closed || cancelled || (matches!(work, Ocr | Semantic | Visual) && s.deferred()) {
                s.waiting.retain(|(id, _)| *id != ticket);
                self.changed.notify_all();
                return None;
            }
            if !s.prefs.paused && s.active.is_none() && s.waiting.front().unwrap().0 == ticket {
                let mut due = s.next;
                // Yield to foreground input, but never starve during continuous typing.
                if s.foreground > 0 {
                    due = Some(due.unwrap_or(patience).max(patience));
                }
                if let Some(delay) = due.and_then(|t| t.checked_duration_since(Instant::now())) {
                    s = self.changed.wait_timeout(s, delay).unwrap().0;
                    continue;
                }
                s.waiting.pop_front();
                self.changed.notify_all();
                s.active = Some(work);
                let limit = match s.mode() {
                    ResourceMode::BatterySaver => 32,
                    ResourceMode::Balanced if s.foreground != 0 || !s.waiting.is_empty() => 32,
                    _ => 128,
                };
                return Some(Turn {
                    policy: self,
                    limit,
                });
            }
            s = self.changed.wait(s).unwrap();
        }
    }
}

impl Engine {
    pub fn resources(&self) -> Resources {
        let s = self.policy.state.lock().unwrap();
        Resources {
            preferences: s.prefs,
            effective: s.mode(),
            battery: s.battery,
            active: s.active,
            waiting: s.waiting.len(),
            text_loaded: self.meaning.resident(),
            visual_loaded: self.vision.resident(),
        }
    }
    pub fn set_resources(&self, prefs: ResourcePreferences) {
        self.change_policy(|s| s.prefs = prefs)
    }
    pub fn power_source(&self, battery: Option<bool>) {
        if self.resources().battery != battery {
            self.change_policy(|s| s.battery = battery);
            self.notify_ocr();
        }
    }
    fn change_policy(&self, change: impl FnOnce(&mut State)) {
        let mut s = self.policy.state.lock().unwrap();
        let prev = (s.prefs, s.battery);
        change(&mut s);
        if prev == (s.prefs, s.battery) {
            return;
        }
        let defer = s.deferred();
        s.next = None;
        drop(s);
        self.policy.signal();
        self.wake_live();
        if defer {
            self.release_idle();
        } else {
            // These wakes never change individual epochs, grants or pause states.
            self.ocr.wake();
            self.meaning.wake();
            self.vision.wake();
        }
    }
    pub fn release_idle(&self) {
        self.previews.clear();
        self.meaning.release_idle();
        self.vision.release_idle();
        for db in [&self.reader, &self.db] {
            if let Ok(db) = db.try_lock() {
                let _ = db.connection().execute_batch("PRAGMA shrink_memory");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, thread};

    fn queued(p: &Policy, n: usize) {
        let start = Instant::now();
        while p.state.lock().unwrap().waiting.len() != n {
            assert!(start.elapsed() < Duration::from_secs(3));
            thread::yield_now();
        }
    }

    #[test]
    fn foreground_priority_fifo_and_starvation_limit() {
        let p = Policy::default();
        let initial = p.enter(Scan, || false).unwrap();
        let foreground = p.foreground();
        let (tx, rx) = mpsc::channel();
        thread::scope(|scope| {
            let tasks = [Live, Ocr, Visual, Semantic, Documents];
            for (i, work) in tasks.into_iter().enumerate() {
                let sender = tx.clone();
                let policy = &p;
                scope.spawn(move || {
                    let turn = policy.enter(work, || false).unwrap();
                    sender.send((work, turn.limit)).unwrap();
                });
                queued(&p, i + 1);
            }
            assert!(rx.try_recv().is_err());
            drop(initial);
            // Continuous foreground activity cannot suppress queued work forever.
            for task in tasks {
                assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), (task, 32));
            }
            drop(foreground);
        });
    }

    #[test]
    fn pause_cancellation_and_shutdown_wake_waiters() {
        let p = Policy::default();
        p.state.lock().unwrap().prefs.paused = true;
        for job in [Visual, Semantic, Ocr] {
            assert!(p.enter(job, || false).is_none());
        }
        thread::scope(|scope| {
            let handle = scope.spawn(|| p.enter(Scan, || false).is_none());
            queued(&p, 1);
            p.shutdown();
            assert!(handle.join().unwrap());
            queued(&p, 0);
        });
    }
}
