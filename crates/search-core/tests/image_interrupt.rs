// Separate executable so no other test can move the worker-start barrier.
use search_core::{Action::*, Engine, pdf};
use std::{
    fs, thread,
    time::{Duration, Instant},
};

#[test]
fn stop_an_inflight_batch_and_reuse_only_unchanged_images() {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    let t = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let t = tempfile::tempdir().unwrap();
    let folder = t.path().join("pictures");
    fs::create_dir(&folder).unwrap();
    let e = Engine::open(&t.path().join("index")).unwrap();
    let id = e.add(&folder).unwrap();
    let file = folder.join("large.png");
    let blue = include_bytes!("../../../fixtures/images/blue.png");
    fs::write(&file, blue).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len(24 << 20)
        .unwrap();
    thread::scope(|s| {
        let start = Instant::now();
        let job = s.spawn(|| e.drain(|_| {}).unwrap());
        while pdf::started() == 0 {
            assert!(start.elapsed() < Duration::from_secs(12) && !job.is_finished());
            thread::yield_now();
        }
        e.control(id, Cancel).unwrap();
        job.join().unwrap();
    });
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Cancelled");
    assert_eq!(e.snapshot().unwrap().total, 0);
    fs::write(file, blue).unwrap();
    for i in 0..39 {
        fs::write(folder.join(format!("color{i}.png")), blue).unwrap()
    }
    let count = pdf::started();
    e.control(id, Resume).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().total, 40);
    let used = pdf::started();
    assert!((2..=4).contains(&(used - count)));
    e.control(id, Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(used, pdf::started());
}
