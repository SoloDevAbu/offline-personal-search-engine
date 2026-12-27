use search_core::{Action, Engine, SemanticAction::*, pdf};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;
fn fixture() -> tempfile::TempDir {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    return tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    tempfile::tempdir().unwrap()
}
fn start(t: &Path) -> Arc<Engine> {
    let e = Arc::new(
        Engine::open_with_model(&t.join("db"), "../../src-tauri/minilm.q8".into()).unwrap(),
    );
    e.listen(Default::default(), |_| {}).unwrap();
    e
}
fn q(text: &str) -> Query {
    Query {
        text: text.to_owned(),
        visual: true,
        ..Default::default()
    }
}
fn until(f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(90));
        thread::sleep(Duration::from_millis(25));
    }
}
fn ready(e: &Engine) {
    until(|| {
        let s = e.snapshot().unwrap().visual;
        assert_ne!(s.state, "Unavailable");
        s.state == "Ready"
    })
}

#[test]
fn paired_towers_and_permission_boundaries() {
    let dir = fixture();
    let root = dir.path().join("samples");
    fs::create_dir(&root).unwrap();
    let e = start(dir.path());
    let queries = include_str!("../../../fixtures/visual/queries.txt")
        .lines()
        .collect::<Vec<_>>();
    for i in 0..queries.len() {
        fs::copy(
            format!("../../fixtures/visual/{i}.png"),
            root.join(format!("{i}.png")),
        )
        .unwrap();
    }
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    assert!(e.search(&q("a cat")).is_err());
    assert_eq!(e.snapshot().unwrap().visual.state, "Off");
    assert!(
        e.visual_control(Enable {
            roots: vec![id + 100]
        })
        .is_err()
    );
    e.visual_control(Enable { roots: vec![id] }).unwrap();
    ready(&e);
    let state = e.snapshot().unwrap();
    assert_eq!(state.visual.indexed, queries.len(), "{state:?}");
    assert_eq!(state.semantic.state, "Off");
    assert!(!state.ocr.enabled);
    let mut recall = 0;
    let mut rr = 0.;
    for (i, query) in queries.iter().enumerate() {
        let page = e.search(&q(query)).unwrap();
        if let Some(rank) = page.rows.iter().position(|h| h.name == format!("{i}.png")) {
            recall += usize::from(rank < 3);
            rr += 1. / (1 + rank) as f64;
        }
    }
    println!(
        "Recall@3 {recall}/{} MRR {}",
        queries.len(),
        rr / queries.len() as f64
    );
    assert!(recall >= 11 && rr / queries.len() as f64 > 0.8);
    let page = e
        .search(&q(&format!(
            "a dark-themed code editor ext:png modified this year width:>=400 location:{id}"
        )))
        .unwrap();
    assert_eq!(page.rows[0].name, "2.png");
    assert!(page.interpretation.is_some());
    assert!(e.search(&q("a cat ext:jpg")).unwrap().rows.is_empty());
    assert!(
        e.search(&q("a cat taken last year"))
            .unwrap()
            .rows
            .is_empty()
    );
    assert!(
        e.search(&q("dashboard location:999"))
            .unwrap()
            .rows
            .is_empty()
    );
    assert!(e.search(&q("a cat OR coffee")).is_err());
    let h = &e.search_request(100, &q("a cup of coffee")).unwrap().rows[0];
    assert_eq!(h.name, "10.png");
    let job = h.visual_job.unwrap();
    assert!(e.visual_thumbnail(h.id, job, 100).unwrap().len() <= 16 + 80 * 80 * 4);
    e.cancel_request(100);
    assert!(e.visual_thumbnail(h.id, job, 100).is_err());
    let mut seed = q("");
    seed.similar = Some(h.id);
    let before = e.snapshot().unwrap().visual.revision;
    e.control(id, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    ready(&e);
    assert_eq!(before, e.snapshot().unwrap().visual.revision);
    e.visual_control(Pause).unwrap();
    fs::copy(root.join("10.png"), root.join("13.png")).unwrap();
    e.control(id, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    e.interrupt().unwrap();
    drop(e);
    let e = start(dir.path());
    assert_eq!(e.snapshot().unwrap().visual.state, "Paused");
    e.visual_control(Resume).unwrap();
    ready(&e);
    let similar = e.search(&seed).unwrap();
    assert_eq!(similar.rows[0].name, "13.png");
    assert!(!similar.rows.iter().any(|r| r.id == h.id));
    e.visual_control(Rebuild).unwrap();
    e.control(id, Action::Remove).unwrap();
    ready(&e);
    assert_eq!(e.snapshot().unwrap().visual.indexed, 0);
    assert!(e.search(&seed).is_err());
    e.visual_control(Disable).unwrap();
    e.interrupt().unwrap();
}

#[test]
fn formats_damage_and_live_changes() {
    let dir = fixture();
    let root = dir.path().join("samples");
    fs::create_dir_all(root.join("node_modules")).unwrap();
    let e = start(dir.path());
    for name in [
        "rotated.jpg",
        "tiles.webp",
        "motion.gif",
        "tiles.bmp",
        "tiles.tiff",
        "red.png",
        "oversize.png",
    ] {
        fs::copy(
            Path::new("../../fixtures/images").join(name),
            root.join(name),
        )
        .unwrap();
    }
    fs::write(root.join("bad.png"), b"oops").unwrap();
    fs::copy(root.join("red.png"), root.join("node_modules/hidden.png")).unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    e.visual_control(Enable { roots: vec![id] }).unwrap();
    ready(&e);
    let s = e.snapshot().unwrap();
    assert_eq!(s.visual.indexed, 6, "{s:?}");
    assert_eq!(s.visual.failed, 2);
    assert_eq!(
        e.search(&q("red color:red ext:png")).unwrap().rows[0].name,
        "red.png"
    );
    e.control(id, Action::Watch).unwrap();
    until(|| e.snapshot().unwrap().locations[0].live == "Watching");
    fs::copy("../../fixtures/visual/11.png", root.join("red.png")).unwrap();
    until(|| {
        e.snapshot().unwrap().visual.revision > s.visual.revision
            && e.snapshot().unwrap().visual.indexed == 6
    });
    assert!(
        e.search(&q("red color:red ext:png"))
            .unwrap()
            .rows
            .is_empty()
    );
    assert_eq!(e.search(&q("cat ext:png")).unwrap().rows[0].name, "red.png");
    fs::remove_file(root.join("red.png")).unwrap();
    until(|| e.snapshot().unwrap().visual.indexed == 5);
    e.configure_images("System", 262144, "", Some(false))
        .unwrap();
    assert_eq!(e.snapshot().unwrap().visual.state, "Off");
    assert!(e.visual_control(Enable { roots: vec![id] }).is_err());
    e.interrupt().unwrap();
}
