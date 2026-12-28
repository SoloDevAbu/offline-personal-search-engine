use search_core::{Action::*, Engine};
use std::{fs, path::Path};
use storage::search::{Hit, Query};
fn fixture() -> tempfile::TempDir {
    // Avoid the AppData exclusion on Windows without changing the real scanner.
    #[cfg(windows)]
    return tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    tempfile::tempdir().unwrap()
}

fn hits(e: &Engine, s: &str) -> Vec<Hit> {
    e.search(&Query {
        text: s.into(),
        ..Default::default()
    })
    .unwrap()
    .rows
}
use search_core::LiveConfig;
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
fn open(dir: &Path, capacity: usize) -> Arc<Engine> {
    let e = Arc::new(Engine::open(&dir.join("data")).unwrap());
    e.listen(
        LiveConfig {
            capacity,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    e
}
fn start(dir: &Path, capacity: usize) -> (Arc<Engine>, std::path::PathBuf, i64) {
    let e = open(dir, capacity);
    let root = dir.join("work");
    fs::create_dir_all(&root).unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].live, "Off");
    e.control(id, Watch).unwrap();
    watching(&e);
    (e, root, id)
}
#[track_caller]
fn until(e: &Engine, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "live timeout {:?} {:?}",
            e.live_metrics(),
            e.snapshot()
                .unwrap()
                .locations
                .iter()
                .map(|l| l.live)
                .collect::<Vec<_>>()
        );
        thread::sleep(Duration::from_millis(20));
    }
}
fn watching(e: &Engine) {
    until(e, || {
        e.snapshot()
            .unwrap()
            .locations
            .iter()
            .all(|l| l.live == "Watching" && l.last_sync.is_some())
    })
}
#[test]
fn native_file_lifecycle() {
    let t = fixture();
    let (e, r, _) = start(t.path(), 4096);
    let file = r.join("Résumé.txt");
    fs::write(&file, "windmill").unwrap();
    until(&e, || hits(&e, "windmill").len() == 1);
    let old = file.metadata().unwrap().modified().unwrap();
    fs::write(&file, "wildfire").unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(old)
        .unwrap();
    until(&e, || {
        hits(&e, "wildfire").len() == 1 && hits(&e, "windmill").is_empty()
    });
    for _ in 0..30 {
        fs::write(&file, "draft").unwrap()
    }
    let tmp = r.join("save.tmp");
    fs::write(&tmp, "sunflower").unwrap();
    fs::rename(&tmp, &file).unwrap();
    until(&e, || {
        hits(&e, "sunflower").len() == 1 && hits(&e, "wildfire").is_empty()
    });
    let renamed = r.join("agenda.md");
    #[cfg(unix)]
    let stable = hits(&e, "sunflower")[0].id;
    fs::rename(&file, &renamed).unwrap();
    until(&e, || {
        hits(&e, "agenda").len() == 1 && hits(&e, "résumé").is_empty()
    });
    #[cfg(unix)]
    assert_eq!(hits(&e, "agenda")[0].id, stable);
    let out = t.path().join("outside.txt");
    fs::rename(&renamed, &out).unwrap();
    until(&e, || hits(&e, "sunflower").is_empty());
    fs::rename(&out, &file).unwrap();
    until(&e, || hits(&e, "sunflower").len() == 1);
    fs::remove_file(file).unwrap();
    until(&e, || hits(&e, "").is_empty());
    e.stop_live();
}
#[test]
fn populated_tree_move_delete_and_exclusions() {
    let t = fixture();
    let (e, r, _) = start(t.path(), 4096);
    let deep = "d".repeat(130);
    let nested = r.join("Projects").join(&deep).join(&deep);
    fs::create_dir_all(&nested).unwrap();
    for name in [".ssh", "node_modules", "target", "cache"] {
        fs::create_dir(r.join(name)).unwrap();
        fs::write(r.join(name).join("secret.txt"), "forbidden").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(t.path(), r.join("loop")).unwrap();
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(r.join("loop"))
            .arg(t.path())
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::write(nested.join("東京.txt"), "lantern").unwrap();
    fs::write(nested.join("extra.md"), "lighthouse").unwrap();
    until(&e, || {
        hits(&e, "lantern").len() == 1 && hits(&e, "lighthouse").len() == 1
    });
    fs::rename(r.join("Projects"), r.join("Archive")).unwrap();
    until(&e, || {
        hits(&e, "archive").len() == 2 && hits(&e, "projects").is_empty()
    });
    watching(&e);
    fs::write(
        r.join("Archive").join(&deep).join(&deep).join("東京.txt"),
        "origami",
    )
    .unwrap();
    until(&e, || {
        hits(&e, "origami").len() == 1 && hits(&e, "lantern").is_empty()
    });
    fs::remove_dir_all(r.join("Archive")).unwrap();
    until(&e, || hits(&e, "").is_empty());
    watching(&e);
    #[cfg(target_os = "linux")]
    assert_eq!(e.live_metrics().directories, 1);
    e.stop_live();
}
#[test]
fn persisted_opt_in_pause_recovery_and_retirement() {
    let t = fixture();
    let (e, r, id) = start(t.path(), 4096);
    let file = r.join("note.txt");
    for _ in 0..4 {
        e.control(id, PauseWatch).unwrap();
        until(&e, || e.live_metrics().registrations == 0);
        fs::write(&file, "missed").unwrap();
        e.control(id, Watch).unwrap();
        watching(&e);
        assert_eq!(hits(&e, "missed").len(), 1);
        e.control(id, Unwatch).unwrap();
        until(&e, || e.live_metrics().registrations == 0);
        fs::remove_file(&file).unwrap();
        e.control(id, Watch).unwrap();
        watching(&e);
        assert!(hits(&e, "missed").is_empty());
    }
    e.interrupt().unwrap();
    drop(e);
    fs::write(&file, "restarttoken").unwrap();
    let e = open(t.path(), 4096);
    watching(&e);
    assert_eq!(hits(&e, "restarttoken").len(), 1);
    fs::write(&file, "pending").unwrap();
    until(&e, || e.live_metrics().events > 0);
    e.control(id, Remove).unwrap();
    until(&e, || e.live_metrics().registrations == 0);
    assert!(hits(&e, "").is_empty());
    e.stop_live();
}
#[test]
fn overflow_and_overlapping_owners() {
    let t = fixture();
    let (e, r, id) = start(t.path(), 1);
    for i in 0..100 {
        fs::write(r.join(format!("{i}.txt")), "overflowtoken").unwrap()
    }
    until(&e, || {
        e.snapshot().unwrap().total == 100 && e.live_metrics().recoveries > 0
    });
    assert_eq!(e.live_metrics().peak, 1);
    let child = r.join("Second");
    fs::create_dir(&child).unwrap();
    let second = e.add(&child).unwrap();
    e.control(second, Watch).unwrap();
    e.drain(|_| {}).unwrap();
    watching(&e);
    fs::rename(r.join("0.txt"), child.join("moved.txt")).unwrap();
    until(&e, || {
        hits(&e, "moved").len() == 1 && e.snapshot().unwrap().total == 100
    });
    e.control(id, Disable).unwrap();
    until(&e, || {
        e.snapshot().unwrap().total == 1 && hits(&e, "moved").len() == 1
    });
    fs::remove_file(child.join("moved.txt")).unwrap();
    until(&e, || e.snapshot().unwrap().total == 0);
    e.stop_live();
}
#[test]
fn unavailable_root_never_implicitly_reauthorized() {
    let t = fixture();
    let (e, r, id) = start(t.path(), 4096);
    fs::write(r.join("original.txt"), "original").unwrap();
    until(&e, || hits(&e, "original").len() == 1);
    fs::rename(&r, t.path().join("disconnected")).unwrap();
    fs::create_dir(&r).unwrap();
    fs::write(r.join("foreign.txt"), "forbidden").unwrap();
    e.control(id, Watch).unwrap();
    until(&e, || {
        e.snapshot().unwrap().locations[0].live == "Unavailable"
    });
    assert_eq!(hits(&e, "original").len(), 1);
    assert!(hits(&e, "forbidden").is_empty());
    e.stop_live();
}
#[test]
fn changes_during_scans() {
    let t = fixture();
    let e = open(t.path(), 4096);
    let r = t.path().join("notes");
    fs::create_dir(&r).unwrap();
    let id = e.add(&r).unwrap();
    e.control(id, Watch).unwrap();
    for (i, action) in [None, Some(Rescan), Some(Rebuild)].into_iter().enumerate() {
        if let Some(action) = action {
            e.control(id, action).unwrap()
        }
        let token = format!("keyphrase{i}");
        e.drain(|s| {
            if s.locations[0].state == "Indexing" {
                fs::write(r.join("report.txt"), &token).unwrap()
            }
        })
        .unwrap();
        until(&e, || hits(&e, &token).len() == 1);
        watching(&e);
    }
    e.stop_live();
}
#[cfg(unix)]
#[test]
fn permission_loss_prevents_pruning() {
    use std::os::unix::fs::PermissionsExt;
    let t = fixture();
    let (e, r, id) = start(t.path(), 4096);
    let dir = r.join("restricted");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("memo.txt"), "restrictedtoken").unwrap();
    until(&e, || hits(&e, "restrictedtoken").len() == 1);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&dir).is_err() {
        e.control(id, Watch).unwrap();
        until(&e, || e.snapshot().unwrap().locations[0].live == "Error");
        assert_eq!(hits(&e, "restrictedtoken").len(), 1);
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    e.stop_live();
}

#[test]
fn move_across_roots_then_retire_one_watcher() {
    let t = fixture();
    let (e, r, first) = start(t.path(), 4096);
    let other = t.path().join("sibling");
    fs::create_dir(&other).unwrap();
    let second = e.add(&other).unwrap();
    e.control(second, Watch).unwrap();
    e.drain(|_| {}).unwrap();
    watching(&e);
    fs::write(r.join("original.txt"), "traveller").unwrap();
    until(&e, || hits(&e, "traveller").len() == 1);
    let dest = other.join("destination.md");
    fs::rename(r.join("original.txt"), &dest).unwrap();
    until(&e, || {
        hits(&e, "destination").len() == 1 && hits(&e, "original").is_empty()
    });
    e.control(first, Remove).unwrap();
    let found = hits(&e, "traveller");
    assert_eq!(found.len(), 1);
    assert_eq!(
        e.authorized(found[0].id).unwrap(),
        dest.canonicalize().unwrap()
    );
    fs::write(&dest, "arrived").unwrap();
    until(&e, || hits(&e, "arrived").len() == 1);
    e.stop_live();
}

#[test]
fn boolean_path_and_location_results_track_commits() {
    let t = fixture();
    let (e, r, id) = start(t.path(), 4096);
    let folder = r.join("Briefs");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("notes.txt");
    let q = format!(
        "(name:invoice OR content:\"client proposal\") NOT draft location:{id} path:briefs ext:txt,md"
    );
    fs::write(&file, "client proposal").unwrap();
    until(&e, || hits(&e, &q).len() == 1);
    let other = folder.join("invoice.md");
    fs::write(&other, "client proposal").unwrap();
    until(&e, || {
        hits(&e, &q).len() == 2 && hits(&e, &q)[0].name == "invoice.md"
    });
    let revision = e.snapshot().unwrap().updates[1];
    let renamed = folder.join("invoice draft.md");
    fs::rename(&other, &renamed).unwrap();
    until(&e, || {
        hits(&e, &q).len() == 1 && hits(&e, "NOT draft").len() == 1
    });
    assert!(e.snapshot().unwrap().updates[1] > revision);
    fs::write(&file, "revised").unwrap();
    until(&e, || {
        hits(&e, &q).is_empty() && hits(&e, "NOT revised").len() == 1
    });
    fs::rename(&renamed, &other).unwrap();
    until(&e, || hits(&e, &q).len() == 1);
    fs::remove_file(other).unwrap();
    until(&e, || hits(&e, &q).is_empty());
    e.stop_live();
}

#[test]
fn global_pause_keeps_bounded_events_and_respects_individual_controls() {
    use search_core::{ResourceMode, ResourcePreferences};
    let t = fixture();
    let (e, r, id) = start(t.path(), 4);
    let mut prefs = ResourcePreferences {
        automatic: true,
        paused: true,
        mode: ResourceMode::Performance,
    };
    e.set_resources(prefs);
    e.power_source(Some(true));
    assert_eq!(e.resources().effective, ResourceMode::BatterySaver);
    e.power_source(Some(false));
    assert!(e.resources().preferences.paused);
    assert_eq!(e.resources().effective, ResourceMode::Performance);
    e.power_source(None);
    for i in 0..48 {
        fs::write(r.join(format!("{i}.txt")), "deferredtext").unwrap();
    }
    until(&e, || e.live_metrics().events != 0);
    assert!(hits(&e, "deferredtext").is_empty());
    assert!(e.live_metrics().peak <= 4);
    prefs.paused = false;
    e.set_resources(prefs);
    until(&e, || hits(&e, "deferredtext").len() == 48);
    e.control(id, PauseWatch).unwrap();
    prefs.paused = true;
    e.set_resources(prefs);
    e.control(id, Rescan).unwrap();
    let task = e.clone();
    let worker = thread::spawn(move || task.drain(|_| {}).unwrap());
    until(&e, || e.resources().waiting > 0);
    e.control(id, Pause).unwrap();
    worker.join().unwrap();
    prefs.paused = false;
    e.set_resources(prefs);
    let s = e.snapshot().unwrap();
    assert_eq!(s.locations[0].state, "Paused");
    assert_eq!(s.locations[0].live, "Paused");
    assert_eq!(e.resources().waiting, 0);
    e.control(id, Remove).unwrap();
    assert!(hits(&e, "deferredtext").is_empty());
    e.interrupt().unwrap();
}

#[test]
fn paused_import_releases_on_interrupt_and_recovers() {
    let t = fixture();
    let (e, r, id) = start(t.path(), 4);
    e.control(id, Unwatch).unwrap();
    e.set_resources(search_core::ResourcePreferences {
        paused: true,
        ..Default::default()
    });
    fs::write(r.join("test.txt"), "resumable").unwrap();
    e.control(id, Rescan).unwrap();
    let task = e.clone();
    let worker = thread::spawn(move || task.drain(|_| {}).unwrap());
    until(&e, || e.resources().waiting > 0);
    e.interrupt().unwrap();
    worker.join().unwrap();
    drop(e);
    let e = open(t.path(), 4);
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Interrupted");
    e.control(id, Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(hits(&e, "resumable").len(), 1);
    e.interrupt().unwrap();
}
