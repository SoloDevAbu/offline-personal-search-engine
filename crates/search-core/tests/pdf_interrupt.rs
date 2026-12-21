// One process for these checks so an unrelated worker cannot trip the barrier.
use search_core::{Action::*, Engine, pdf};
use std::{
    fs, thread,
    time::{Duration, Instant},
};
use storage::search::Query;

#[test]
fn cancel_replace_and_delete_while_reading() {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    let t = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("papers");
    fs::create_dir(&root).unwrap();
    let p = root.join("book.pdf");
    let e = Engine::open(&t.path().join("data")).unwrap();
    let id = e.add(&root).unwrap();
    let hits = |s: &str| {
        e.search(&Query {
            text: s.into(),
            ..Default::default()
        })
        .unwrap()
        .rows
    };
    let large = || {
        let mut data = include_bytes!("../../../fixtures/pdf/research.pdf").to_vec();
        data.resize(16 * 1024 * 1024, b' ');
        data.extend_from_slice(b"%%EOF\n");
        fs::write(&p, data).unwrap();
    };
    let during = |action: &dyn Fn()| {
        let before = pdf::started();
        thread::scope(|scope| {
            let scan = scope.spawn(|| e.drain(|_| {}).unwrap());
            let begin = Instant::now();
            while pdf::started() == before {
                assert!(!scan.is_finished() && begin.elapsed() < Duration::from_secs(10));
                thread::yield_now()
            }
            action();
            scan.join().unwrap()
        });
    };
    large();
    during(&|| e.control(id, Cancel).unwrap());
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Cancelled");
    assert!(hits("").is_empty());
    e.control(id, Resume).unwrap();
    let tmp = root.join("swap.tmp");
    fs::write(&tmp, include_bytes!("../../../fixtures/pdf/receipt.pdf")).unwrap();
    during(&|| fs::rename(&tmp, &p).unwrap());
    assert!(hits("firstleaf").is_empty());
    assert_eq!(hits("receipt").len(), 1);
    large();
    e.control(id, Rescan).unwrap();
    during(&|| fs::remove_file(&p).unwrap());
    assert!(hits("").is_empty());
}
