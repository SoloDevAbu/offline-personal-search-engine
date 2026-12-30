// Real native notifications during a synthetic, rate-limited import. No
// wall-time target on shared hosts. The ordering invariant is deterministic.
use search_core::{Action, Engine, ResourceMode, ResourcePreferences};
use std::{
    cell::Cell,
    fs,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

#[track_caller]
fn until(condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < Duration::from_secs(20), "live timeout");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn unrelated_live_commit_during_import_preserves_both_owners() {
    #[cfg(windows)]
    let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let dir = tempfile::tempdir().unwrap();
    let e = Arc::new(Engine::open(&dir.path().join("db")).unwrap());
    e.configure_images("System", 262144, "", Some(false))
        .unwrap();
    e.listen(Default::default(), |_| {}).unwrap();
    let live = dir.path().join("one");
    let import = dir.path().join("one-more");
    let subtree = import.join("a/b/c/d/e/f/g/h");
    let pictures = dir.path().join("pictures");
    for p in [&live, &subtree, &pictures] {
        fs::create_dir_all(p).unwrap();
    }
    let id = e.add(&live).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(id, Action::Watch).unwrap();
    until(|| e.snapshot().unwrap().locations[0].live == "Watching");

    // The monitor on a nested location must remain queued until the parent
    // scan completes. The unrelated location can still commit, including
    // while the manual worker is between two chunks of the same scan.
    const COUNT: i64 = 640;
    for i in 0..COUNT {
        fs::write(import.join(format!("note{i}.txt")), "duplicates").unwrap();
    }
    let root = e.add(&import).unwrap();
    let nested = e.add(&subtree).unwrap();
    e.set_resources(ResourcePreferences {
        mode: ResourceMode::BatterySaver,
        ..Default::default()
    });
    let live_latency = Cell::new(None);
    let start = Instant::now();
    e.drain(|state| {
        let job = &state.locations[1];
        if job.state != "Indexing"
            || job.processed == 0
            || job.processed >= COUNT
            || live_latency.get().is_some()
        {
            return;
        }
        e.control(nested, Action::Watch).unwrap();
        until(|| e.live_metrics().registrations == 2);
        let event = Instant::now();
        fs::write(live.join("event.txt"), "unrelatedcommit").unwrap();
        until(|| e.live_metrics().changes > 0);
        live_latency.set(Some(event.elapsed()));
        let query = Query {
            text: "unrelatedcommit".into(),
            ..Default::default()
        };
        e.cancel_request(1);
        assert!(e.search_request(1, &query).is_err());
        let a = e.launcher_request(1, &query).unwrap();
        let b = e.search_request(2, &query).unwrap();
        assert_eq!(a.rows.len(), 1);
        assert_eq!(a.rows[0].id, b.rows[0].id);
        assert_eq!(e.snapshot().unwrap().locations[2].live, "Starting");
    })
    .unwrap();
    let import_time = start.elapsed();
    assert_eq!(e.snapshot().unwrap().total, COUNT + 1);
    until(|| e.snapshot().unwrap().locations[2].live == "Watching");

    fs::write(subtree.join("shared.txt"), "sharedentry").unwrap();
    until(|| e.snapshot().unwrap().total == COUNT + 2);
    e.control(root, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(nested, Action::Remove).unwrap();
    assert_eq!(e.snapshot().unwrap().total, COUNT + 2);
    e.control(root, Action::Remove).unwrap();
    assert_eq!(e.snapshot().unwrap().total, 1);

    // Files are metadata-only by explicit preference. No image parser
    // starts during either pass. Exercise the cheap unchanged-file path.
    for i in 0..96 {
        fs::write(pictures.join(format!("{i}.jpg")), b"metadata").unwrap();
    }
    let picture_id = e.add(&pictures).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(picture_id, Action::Rescan).unwrap();
    let start = Instant::now();
    e.drain(|_| {}).unwrap();
    let rescan = start.elapsed();
    let s = e.snapshot().unwrap();
    let job = s.locations.iter().find(|l| l.id == picture_id).unwrap();
    assert_eq!((job.processed, job.changed, job.errors), (96, 0, 0));
    assert_eq!(s.total, 97);
    e.interrupt().unwrap();
    println!(
        "importLive files={COUNT} importMs={} disjointCommitMs={} unchangedImages=96 rescanMs={}",
        import_time.as_millis(),
        live_latency.get().unwrap().as_millis(),
        rescan.as_millis()
    );
}
