// A separate executable keeps the worker-start barrier exclusive to this test.
use search_core::{Engine, OcrAction, pdf};
use std::{
    fs,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

#[test]
fn revoke_while_reading_and_restart_with_a_small_budget() {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    let t = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let t = tempfile::tempdir().unwrap();
    let folder = t.path().join("screens");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("alert.png");
    let light = include_bytes!("../../../fixtures/ocr/light.png");
    fs::write(&file, light).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len(24 << 20)
        .unwrap();
    let open = || {
        let e = Arc::new(Engine::open(&t.path().join("data")).unwrap());
        e.listen(Default::default(), |_| {}).unwrap();
        e
    };
    let e = open();
    e.configure_images("System", 12, "", Some(false)).unwrap();
    let id = e.add(&folder).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(pdf::started(), 0);
    let enable = || OcrAction::Enable {
        roots: vec![id],
        raster: true,
        scans: false,
    };
    e.ocr_control(enable()).unwrap();
    let start = Instant::now();
    while pdf::started() == 0 {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::yield_now();
    }
    e.ocr_control(OcrAction::Disable).unwrap();
    e.interrupt().unwrap();
    drop(e);
    let e = open();
    let q = Query {
        text: "ocr:payment".into(),
        ..Default::default()
    };
    assert!(!e.snapshot().unwrap().ocr.enabled);
    assert!(e.search(&q).unwrap().rows.is_empty());
    fs::write(&file, light).unwrap();
    e.control(id, search_core::Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    e.ocr_control(enable()).unwrap();
    let start = Instant::now();
    while e.snapshot().unwrap().ocr.state != "Ready" {
        assert!(start.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(10));
    }
    let hit = e.search(&q).unwrap().rows.remove(0);
    assert_eq!(hit.ocr.as_deref(), Some("Truncated"));
    assert_eq!(e.recognized_for_copy(hit.id).unwrap().len(), 12);
    e.interrupt().unwrap();
}
