use search_core::{Action, Engine, OcrAction, SemanticAction::*, pdf};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::{Hit, Query};

fn fixture() -> tempfile::TempDir {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    return tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    tempfile::tempdir().unwrap()
}
fn open(root: &Path) -> Arc<Engine> {
    let e = Arc::new(
        Engine::open_with_model(
            &root.join("db"),
            Path::new("../../src-tauri/minilm.q8").into(),
        )
        .unwrap(),
    );
    e.listen(Default::default(), |_| {}).unwrap();
    e
}
fn q(s: &str) -> Query {
    Query {
        text: s.into(),
        semantic: true,
        ..Default::default()
    }
}
fn hits(e: &Engine, s: &str) -> Vec<Hit> {
    e.search(&q(s)).unwrap().rows
}
fn until(test: impl Fn() -> bool) {
    let t = Instant::now();
    while !test() {
        assert!(t.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(25));
    }
}
fn ready(e: &Engine) {
    until(|| {
        let status = e.snapshot().unwrap().semantic;
        assert_ne!(status.state, "Unavailable", "{status:?}");
        status.state == "Ready"
    });
}
#[test]
fn consent_ranking_dates_restart_and_revocation() {
    let dir = fixture();
    let e = open(dir.path());
    let root = dir.path().join("notes");
    let private = dir.path().join("elsewhere");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&private).unwrap();
    fs::write(root.join("rules.md"),"Refund policy for customer purchases and returns. Reimbursement is issued to the original card. ".repeat(10)).unwrap();
    fs::write(root.join("recipe.txt"), "How to prepare a lemon cake").unwrap();
    fs::write(private.join("secret.md"), "Getting my money back").unwrap();
    let id = e.add(&root).unwrap();
    let other = e.add(&private).unwrap();
    e.drain(|_| {}).unwrap();
    let text = "Getting my money back";
    assert!(e.search(&q(text)).is_err());
    assert_eq!(
        e.search(&Query {
            text: "reimbursement".into(),
            ..Default::default()
        })
        .unwrap()
        .rows
        .len(),
        1
    );
    e.semantic_control(Enable { roots: vec![id] }).unwrap();
    ready(&e);
    let page = e
        .search(&q(&format!(
            "{text} ext:md modified this year location:{id}"
        )))
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.rows[0].name, "rules.md");
    assert!(page.rows[0].matched.is_some());
    assert_eq!(page.interpretation.unwrap().chips.len(), 1);
    assert_eq!(hits(&e, text).len(), 1);
    for filter in [
        "modified last year",
        "ext:pdf",
        "path:elsewhere",
        &format!("location:{other}"),
    ] {
        assert!(hits(&e, &format!("{text} {filter}")).is_empty())
    }
    assert!(e.search(&q("income OR tuition")).is_err());
    let before = e.snapshot().unwrap().semantic;
    assert!(before.chunks > 2);
    e.control(id, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    ready(&e);
    assert_eq!(before.revision, e.snapshot().unwrap().semantic.revision);
    e.semantic_control(Pause).unwrap();
    fs::write(
        root.join("rules.md"),
        "Payroll schedule, salaries, wages and staff benefits.",
    )
    .unwrap();
    e.control(id, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert!(hits(&e, text).is_empty());
    e.interrupt().unwrap();
    drop(e);
    let e = open(dir.path());
    assert_eq!(e.snapshot().unwrap().semantic.state, "Paused");
    e.semantic_control(Resume).unwrap();
    ready(&e);
    assert_eq!(hits(&e, "Employee compensation")[0].name, "rules.md");
    e.semantic_control(Rebuild).unwrap();
    e.semantic_control(Disable).unwrap();
    assert_eq!(e.snapshot().unwrap().semantic.chunks, 0);
    assert!(e.search(&q(text)).is_err());
    e.semantic_control(Enable { roots: vec![id] }).unwrap();
    ready(&e);
    e.control(id, Action::Disable).unwrap();
    assert_eq!(e.snapshot().unwrap().semantic.chunks, 0);
    e.configure("System", 0, "").unwrap();
    assert_eq!(e.snapshot().unwrap().semantic.state, "Off");
    assert!(e.semantic_control(Enable { roots: vec![other] }).is_err());
    e.interrupt().unwrap();
}
#[test]
fn documents_and_ocr_have_separate_lifetimes() {
    let d = fixture();
    let e = open(d.path());
    let parent = d.path().join("samples");
    let root = parent.join("docs");
    fs::create_dir_all(&root).unwrap();
    for file in [
        "ocr/light.png",
        "office/Architecture.pptx",
        "office/Agreement.docx",
        "office/Forecast.xlsx",
        "pdf/research.pdf",
    ] {
        fs::copy(
            Path::new("../../fixtures").join(file),
            root.join(file.split('/').next_back().unwrap()),
        )
        .unwrap();
    }
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    e.semantic_control(Enable { roots: vec![id] }).unwrap();
    ready(&e);
    let native = e.snapshot().unwrap().semantic.chunks;
    assert!(
        !hits(&e, "payment successful ext:png")
            .iter()
            .any(|h| h.ocr_match)
    );
    for (query, label) in [
        ("replication strategy ext:pptx", "Slide 2"),
        ("employment agreement ext:docx", "Paragraph"),
        ("annual revenue ext:xlsx", "Sheet"),
    ] {
        let h = hits(&e, query);
        assert!(h[0].location.as_ref().unwrap().contains(label), "{h:?}");
    }
    assert!(hits(&e, "machine learning ext:pdf")[0].page.is_some());
    e.ocr_control(OcrAction::Enable {
        roots: vec![id],
        raster: true,
        scans: false,
    })
    .unwrap();
    until(|| e.snapshot().unwrap().ocr.state == "Ready");
    ready(&e);
    assert!(hits(&e, "payment successful ext:png")[0].ocr_match);
    let other = e.add(&parent).unwrap();
    e.drain(|_| {}).unwrap();
    let select = |owner| {
        e.ocr_control(OcrAction::Enable {
            roots: vec![owner],
            raster: true,
            scans: false,
        })
        .unwrap();
        until(|| e.snapshot().unwrap().ocr.state == "Ready");
        ready(&e);
    };
    select(other);
    assert_eq!(e.snapshot().unwrap().semantic.chunks, native);
    assert!(
        !e.search(&Query {
            text: "ocr:payment".into(),
            ..Default::default()
        })
        .unwrap()
        .rows
        .is_empty()
    );
    select(id);
    assert!(hits(&e, "payment successful ext:png")[0].ocr_match);
    e.ocr_control(OcrAction::Disable).unwrap();
    assert!(hits(&e, "payment successful ext:png").is_empty());
    assert_eq!(e.snapshot().unwrap().semantic.chunks, native);
    e.semantic_control(Clear).unwrap();
    assert_eq!(e.snapshot().unwrap().semantic.chunks, 0);
    e.interrupt().unwrap();
}
#[test]
fn live_and_exclusions() {
    let d = fixture();
    let e = open(d.path());
    let root = d.path().join("public");
    fs::create_dir_all(root.join("node_modules")).unwrap();
    let s = "Web performance optimization guide for reducing page load time and caching HTML resources.";
    fs::write(root.join("node_modules/hidden.md"), s).unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    e.semantic_control(Enable { roots: vec![id] }).unwrap();
    ready(&e);
    e.control(id, Action::Watch).unwrap();
    until(|| e.snapshot().unwrap().locations[0].live == "Watching");
    fs::write(root.join("guide.md"), s).unwrap();
    until(|| e.snapshot().unwrap().semantic.chunks == 1);
    let query = "Making websites faster";
    assert_eq!(hits(&e, query)[0].name, "guide.md");
    fs::remove_file(root.join("guide.md")).unwrap();
    until(|| e.snapshot().unwrap().semantic.chunks == 0);
    assert!(hits(&e, query).is_empty());
    e.interrupt().unwrap();
}
