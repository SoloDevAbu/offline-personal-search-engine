// Synthetic pixels, the real recognition worker and both packaged encoders.
use search_core::{Action, Engine, OcrAction, PreviewRequest, SemanticAction, pdf};
use std::{
    fs,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

fn settled(engine: &Engine) {
    let start = Instant::now();
    loop {
        let snap = engine.snapshot().unwrap();
        let states = [&snap.ocr.state, &snap.semantic.state, &snap.visual.state];
        if states.iter().all(|s| s.as_str() == "Ready") {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "worker states {states:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn grants_for_different_owners_cannot_be_combined() {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let dir = tempfile::tempdir().unwrap();
    let engine = Arc::new(
        Engine::open_with_model(&dir.path().join("db"), "../../src-tauri/minilm.q8".into())
            .unwrap(),
    );
    engine.listen(Default::default(), |_| {}).unwrap();
    let outer = dir.path().join("outer");
    let inner = outer.join("inner");
    let other = dir.path().join("empty");
    fs::create_dir_all(&inner).unwrap();
    fs::create_dir(&other).unwrap();
    let source = inner.join("notice.png");
    let pixels = include_bytes!("../../../fixtures/ocr/light.png");
    fs::write(&source, pixels).unwrap();
    let a = engine.add(&outer).unwrap();
    let b = engine.add(&inner).unwrap();
    let c = engine.add(&other).unwrap();
    engine.drain(|_| {}).unwrap();

    let grants = |roots| SemanticAction::Enable { roots };
    engine
        .ocr_control(OcrAction::Enable {
            roots: vec![a],
            raster: true,
            scans: false,
        })
        .unwrap();
    engine.semantic_control(grants(vec![a, b])).unwrap();
    engine.visual_control(grants(vec![b])).unwrap();
    settled(&engine);
    let word = Query {
        text: "ocr:payment".into(),
        ..Default::default()
    };
    let meaning = Query {
        text: "payment successful".into(),
        semantic: true,
        ..Default::default()
    };
    let hit = &engine.search_request(100, &word).unwrap().rows[0];
    let id = hit.id;
    let job = hit.visual_job.unwrap();
    assert_eq!(engine.search(&meaning).unwrap().rows[0].id, id);
    assert!(engine.recognized_for_copy(id).is_ok());

    // OCR and visual remain accessible via different links, but no location
    // grants both OCR and semantic. Retire the OCR-derived posting lists.
    engine.semantic_control(grants(vec![b])).unwrap();
    settled(&engine);
    assert_eq!(engine.snapshot().unwrap().semantic.chunks, 0);
    assert!(engine.search(&meaning).unwrap().rows.is_empty());
    assert_eq!(engine.launcher_request(200, &word).unwrap().rows.len(), 1);
    assert!(engine.launcher_thumbnail(id, job, 200).is_ok());
    assert!(engine.search_request(200, &word).is_ok());
    assert!(engine.visual_thumbnail(id, job, 200).is_ok());
    assert_ne!(engine.preview_cache().0, 0);

    // A visual grant on another valid folder cannot keep a previous image
    // alive. The same thumbnail job is inaccessible on both surfaces.
    engine.visual_control(grants(vec![c])).unwrap();
    settled(&engine);
    assert_eq!(engine.snapshot().unwrap().visual.indexed, 0);
    assert_eq!(engine.preview_cache().0, 0);
    assert_eq!(
        engine.search_request(300, &word).unwrap().rows[0].visual_job,
        None
    );
    assert_eq!(engine.launcher_request(300, &word).unwrap().rows.len(), 1);
    assert!(engine.launcher_thumbnail(id, job, 300).is_err());
    assert!(engine.visual_thumbnail(id, job, 300).is_err());
    let similar = Query {
        visual: true,
        similar: Some(id),
        ..Default::default()
    };
    assert!(engine.search(&similar).is_err());
    assert!(engine.authorized(id).is_ok());

    engine.ocr_control(OcrAction::Disable).unwrap();
    assert!(engine.recognized_for_copy(id).is_err());
    assert!(engine.search(&word).unwrap().rows.is_empty());
    assert!(engine.launcher_request(400, &word).unwrap().rows.is_empty());
    assert_eq!(engine.snapshot().unwrap().total, 1);
    engine.control(a, Action::Remove).unwrap();
    assert!(engine.authorized(id).is_ok());
    engine.control(b, Action::Remove).unwrap();
    assert!(engine.authorized(id).is_err());
    assert!(
        engine
            .preview(PreviewRequest {
                id,
                request: 1,
                edge: 80,
                part: None,
                location: None,
                matched: None
            })
            .is_err()
    );
    assert!(engine.extensions().unwrap().is_empty());
    assert_eq!(fs::read(&source).unwrap(), pixels);
    engine.interrupt().unwrap();
}

#[test]
fn deferred_jobs_resume_only_for_the_remaining_grant() {
    use search_core::{ResourceMode, ResourcePreferences};
    #[cfg(windows)]
    let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("parent");
    let empty = root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let engine = Arc::new(Engine::open(&dir.path().join("db")).unwrap());
    engine.listen(Default::default(), |_| {}).unwrap();
    let initial = engine.add(&root).unwrap();
    let retained = engine.add(&empty).unwrap();
    engine.drain(|_| {}).unwrap();
    let grant = |id| {
        engine
            .ocr_control(OcrAction::Enable {
                roots: vec![id],
                raster: true,
                scans: false,
            })
            .unwrap();
        engine
            .semantic_control(SemanticAction::Enable { roots: vec![id] })
            .unwrap();
        engine
            .visual_control(SemanticAction::Enable { roots: vec![id] })
            .unwrap();
    };
    // Allow scans to enqueue real OCR and embedding jobs while deferring
    // their processing. Revoke every relevant grant during global pause.
    engine.set_resources(ResourcePreferences {
        mode: ResourceMode::BatterySaver,
        ..Default::default()
    });
    grant(initial);
    fs::write(root.join("outside.txt"), "synthetic article").unwrap();
    fs::write(root.join("outside.png"), b"synthetic").unwrap();
    engine.control(initial, Action::Rescan).unwrap();
    engine.drain(|_| {}).unwrap();
    let queued = engine.snapshot().unwrap();
    assert_eq!(
        (
            queued.ocr.pending,
            queued.semantic.pending,
            queued.visual.pending
        ),
        (1, 1, 1)
    );
    engine.set_resources(ResourcePreferences {
        paused: true,
        ..Default::default()
    });
    grant(retained);
    let revoked = engine.snapshot().unwrap();
    assert_eq!(
        (
            revoked.ocr.pending,
            revoked.semantic.pending,
            revoked.visual.pending
        ),
        (0, 0, 0)
    );
    engine.set_resources(Default::default());
    settled(&engine);
    let s = engine.snapshot().unwrap();
    assert_eq!(s.total, 2);
    assert_eq!(
        s.ocr.completed + s.semantic.completed + s.visual.indexed + s.visual.failed,
        0
    );
    assert!(!s.resources.text_loaded && !s.resources.visual_loaded);
    engine.interrupt().unwrap();
}
