use search_core::{Action, Engine, OcrAction, pdf};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::{Hit, Query, Scope};

fn setup() -> (tempfile::TempDir, Arc<Engine>) {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    let d = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let d = tempfile::tempdir().unwrap();
    let e = open(d.path());
    (d, e)
}
fn open(dir: &Path) -> Arc<Engine> {
    let e = Arc::new(Engine::open(&dir.join("database")).unwrap());
    e.listen(Default::default(), |_| {}).unwrap();
    e
}
fn put(dir: &Path, name: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/ocr")
            .join(name),
        dir.join(name),
    )
    .unwrap();
}
fn hits(e: &Engine, text: &str) -> Vec<Hit> {
    e.search(&Query {
        text: text.into(),
        ..Default::default()
    })
    .unwrap()
    .rows
}
fn until(e: &Engine, test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "{:?}",
            e.snapshot().unwrap().ocr
        );
        thread::sleep(Duration::from_millis(25));
    }
}
fn ready(e: &Engine) {
    until(e, || e.snapshot().unwrap().ocr.state == "Ready")
}
fn consent(e: &Engine, roots: Vec<i64>) {
    e.ocr_control(OcrAction::Enable {
        roots,
        raster: true,
        scans: true,
    })
    .unwrap();
}
#[test]
fn real_consent_mixed_pages_search_and_purge() {
    let (d, e) = setup();
    let root = d.path().join("screens");
    let other = d.path().join("excluded");
    for name in [
        "light.png",
        "mixed.pdf",
        "scans.pdf",
        "single.pdf",
        "dark.png",
        "rotated.jpg",
    ] {
        put(&root, name)
    }
    put(&other, "light.png");
    fs::write(root.join("invoice.txt"), "native document remains").unwrap();
    fs::write(root.join("bad.png"), b"invalid").unwrap();
    fs::write(
        root.join("empty.png"),
        include_bytes!("../../../fixtures/images/blank.png"),
    )
    .unwrap();
    fs::write(
        root.join("oversized.png"),
        include_bytes!("../../../fixtures/images/oversize.png"),
    )
    .unwrap();
    let mut clipped = include_bytes!("../../../fixtures/ocr/single.pdf").to_vec();
    let start = clipped.windows(6).position(|w| w == b"480 12").unwrap();
    clipped[start] = b'2';
    fs::write(root.join("clipped.pdf"), clipped).unwrap();
    let id = e.add(&root).unwrap();
    e.add(&other).unwrap();
    e.drain(|_| {}).unwrap();
    assert!(!e.snapshot().unwrap().ocr.enabled);
    assert!(hits(&e, "ocr:payment").is_empty());
    consent(&e, vec![id]);
    ready(&e);
    assert_eq!(
        hits(&e, "name:oversized")[0].ocr.as_deref(),
        Some("Invalid or unsupported")
    );
    assert_eq!(
        hits(&e, "name:clipped")[0].ocr.as_deref(),
        Some("Unsupported layout")
    );
    let selected = hits(&e, "ocr:\"GitHub Actions\" color:blue");
    assert_eq!(selected.len(), 1);
    let hit = &selected[0];
    assert!(hit.ocr_match && hit.matched.is_some());
    assert!(e.recognized_for_copy(hit.id).unwrap().contains("4729"));
    assert_eq!(hits(&e, "ocr:\"payment successful\"").len(), 2);
    assert_eq!(hits(&e, "content:payment").len(), 4);
    assert_eq!(hits(&e, "invoice")[0].name, "invoice.txt");
    assert_eq!(hits(&e, "name:payment").len(), 0);
    assert_eq!(
        hits(&e, "(ocr:invoice OR ocr:receipt) modified:month").len(),
        5
    );
    assert_eq!(hits(&e, "ocr:invoice ext:pdf").len(), 3);
    assert_eq!(hits(&e, "ocr:dashboard width:>=900").len(), 1);
    assert_eq!(hits(&e, "ocr:error ext:png").len(), 1);
    assert_eq!(
        e.search(&Query {
            text: "receipt".into(),
            scope: Scope::Ocr,
            ..Default::default()
        })
        .unwrap()
        .rows
        .len(),
        1
    );
    let m = hits(&e, "ocr:monthly name:mixed")[0].page;
    assert_eq!(m, Some(2));
    assert_eq!(hits(&e, "name:mixed content:original ocr:monthly").len(), 1);
    assert!(hits(&e, "ocr:original").is_empty());
    assert_eq!(hits(&e, "name:empty")[0].ocr.as_deref(), Some("No text"));
    assert_eq!(
        hits(&e, "name:bad")[0].ocr.as_deref(),
        Some("Invalid or unsupported")
    );
    e.ocr_control(OcrAction::Retry { id: hit.id }).unwrap();
    ready(&e);
    e.interrupt().unwrap();
    drop(e);
    let e = open(d.path());
    ready(&e);
    assert_eq!(hits(&e, "ocr:error").len(), 1);
    e.ocr_control(OcrAction::Disable).unwrap();
    assert!(hits(&e, "ocr:monthly").is_empty());
    assert!(e.recognized_for_copy(hit.id).is_err());
    assert_eq!(hits(&e, "content:original")[0].page, Some(1));
    assert_eq!(hits(&e, "content:native").len(), 1);
    assert_eq!(hits(&e, "name:light color:blue").len(), 2);
    e.configure("System", 0, "").unwrap();
    assert!(
        e.ocr_control(OcrAction::Enable {
            roots: vec![id],
            raster: true,
            scans: false
        })
        .is_err()
    );
}
#[test]
fn interrupted_backfill_scoped_ownership_and_cancellation() {
    let (d, e) = setup();
    let parent = d.path().join("parent");
    let root = parent.join("nested");
    put(&root, "light.png");
    let id = e.add(&root).unwrap();
    let other = e.add(&parent).unwrap();
    e.drain(|_| {}).unwrap();
    consent(&e, vec![id]);
    e.ocr_control(OcrAction::Pause).unwrap();
    e.interrupt().unwrap();
    drop(e);
    let e = open(d.path());
    assert_eq!(e.snapshot().unwrap().ocr.state, "Paused");
    e.ocr_control(OcrAction::Cancel).unwrap();
    assert_eq!(e.snapshot().unwrap().ocr.pending, 0);
    e.ocr_control(OcrAction::Resume).unwrap();
    ready(&e);
    assert_eq!(hits(&e, "ocr:github").len(), 1);
    e.control(id, Action::Remove).unwrap();
    assert!(hits(&e, "ocr:github").is_empty());
    assert_eq!(hits(&e, "name:light").len(), 1);
    consent(&e, vec![other]);
    ready(&e);
    assert_eq!(hits(&e, "ocr:github").len(), 1);
    e.configure("System", 0, "").unwrap();
    assert!(!e.snapshot().unwrap().ocr.enabled);
    assert!(hits(&e, "ocr:github").is_empty());
}
#[test]
fn live_replacements_do_not_retain_recognized_text() {
    let (d, e) = setup();
    let root = d.path().join("screens");
    fs::create_dir(&root).unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    e.configure_images("System", 1 << 20, "", Some(false))
        .unwrap();
    e.drain(|_| {}).unwrap();
    consent(&e, vec![id]);
    ready(&e);
    e.control(id, Action::Watch).unwrap();
    until(&e, || e.snapshot().unwrap().locations[0].live == "Watching");
    put(&root, "light.png");
    until(&e, || hits(&e, "ocr:github").len() == 1);
    let tmp = d.path().join("tmp");
    put(&tmp, "dark.png");
    fs::rename(tmp.join("dark.png"), root.join("light.png")).unwrap();
    until(&e, || {
        hits(&e, "ocr:error").len() == 1 && hits(&e, "ocr:github").is_empty()
    });
    fs::rename(root.join("light.png"), root.join("renamed.png")).unwrap();
    until(&e, || hits(&e, "name:renamed ocr:error").len() == 1);
    fs::remove_file(root.join("renamed.png")).unwrap();
    until(&e, || hits(&e, "ocr:error").is_empty());
    put(&root, "scans.pdf");
    until(&e, || hits(&e, "ocr:payment ext:pdf").len() == 1);
    fs::write(
        root.join("scans.pdf"),
        include_bytes!("../../../fixtures/ocr/mixed.pdf"),
    )
    .unwrap();
    until(&e, || {
        hits(&e, "ocr:github").is_empty()
            && hits(&e, "ocr:monthly").first().and_then(|h| h.page) == Some(2)
            && hits(&e, "content:original").len() == 1
    });
    e.interrupt().unwrap();
}
