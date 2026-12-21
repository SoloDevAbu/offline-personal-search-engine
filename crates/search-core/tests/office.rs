use search_core::{Action::*, Engine, pdf};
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
fn hits(e: &Engine, s: &str) -> Vec<Hit> {
    e.search(&Query {
        text: s.into(),
        ..Default::default()
    })
    .unwrap()
    .rows
}
fn setup(t: &Path) -> (Arc<Engine>, std::path::PathBuf, i64) {
    let root = t.join("Research");
    fs::create_dir_all(&root).unwrap();
    let e = Arc::new(Engine::open(&t.join("data")).unwrap());
    let id = e.add(&root).unwrap();
    (e, root, id)
}
const WORD: &[u8] = include_bytes!("../../../fixtures/office/Agreement.docx");
const BOOK: &[u8] = include_bytes!("../../../fixtures/office/Forecast.xlsx");
const DECK: &[u8] = include_bytes!("../../../fixtures/office/Architecture.pptx");
fn populate(root: &Path) {
    for (name, bytes) in [
        ("terms.DOCX", WORD),
        ("report.xlsx", BOOK),
        ("talk.pptx", DECK),
        ("~$report.xlsx", BOOK),
        (".~lock.talk.pptx#", DECK),
        ("old.doc", WORD),
    ] {
        fs::write(root.join(name), bytes).unwrap()
    }
}

#[test]
fn searchable_passages_and_scopes() {
    let t = fixture();
    let (e, root, id) = setup(t.path());
    populate(&root);
    e.drain(|_| {}).unwrap();
    assert_eq!(hits(&e, "").len(), 4);
    for (q, place) in [
        ("ext:docx \"employment agreement\"", "Paragraph 2"),
        ("Café Ω", "Paragraph 2"),
        ("content:milestone", "Paragraph 4"),
        ("content:textbox", "Paragraph 7"),
        ("letterhead", "Header"),
        ("signature", "Footer"),
        ("citation", "Footnote"),
        ("addendum", "Endnote"),
        ("ext:xlsx \"annual revenue\"", "Sheet Q4 · B17"),
        ("content:TRUE", "Sheet Q4 · C17"),
        ("\"2024-01-01\"", "Sheet Q4 · D17"),
        ("\"2026-03-27 16:20:00\"", "Sheet Q4 · I17"),
        ("12346", "Sheet Q4 · E17"),
        ("sparseedge", "Sheet Q4 · XFD1048576"),
        ("content:summary", "Sheet Summary"),
        ("(invoice OR receipt) ext:xlsx", "Sheet Summary · A1"),
        ("ext:pptx \"distributed systems\"", "Slide 2"),
        ("ext:pptx timeline", "Slide 1"),
        ("replication", "Slide 2 · Speaker notes"),
    ] {
        let found = hits(&e, q);
        assert_eq!(found.len(), 1, "{q}");
        let h = &found[0];
        assert_eq!(h.status, "Indexed");
        assert_eq!(h.location.as_deref(), Some(place), "{q} {h:?}");
        assert_eq!(h.pages, None);
        let s = h.snippet.as_ref().unwrap();
        assert!(s.contains(h.matched.as_ref().unwrap()));
        assert!(!s.chars().any(char::is_control));
    }
    assert_eq!(
        hits(&e, "content:\"project timeline\" ext:docx,pptx").len(),
        2
    );
    assert_eq!(hits(&e, "ext:docx,xlsx,pptx modified:month").len(), 3);
    assert_eq!(hits(&e, "ext:doc")[0].status, "Metadata only");
    for q in [
        "invisible",
        "concealed",
        "confidential",
        "undisclosed",
        "98765",
        "uncached",
        "12345",
        "name:milestone",
        "path:timeline",
    ] {
        assert!(hits(&e, q).is_empty(), "{q}");
    }
    assert_eq!(hits(&e, "ext:xlsx")[0].units, Some(2));
    assert_eq!(hits(&e, "ext:pptx")[0].units, Some(2));
    let cross = &hits(&e, "\"milestone onboarding\"")[0];
    assert_eq!(cross.location, None);
    assert_eq!(cross.snippet.as_deref(), Some("Milestone Onboarding"));
    e.control(id, Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].changed, 0);
    e.configure("System", 30, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(hits(&e, "ext:docx")[0].status, "Truncated");
    assert!(hits(&e, "letterhead").is_empty());
    e.configure("System", 0, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert!(hits(&e, "timeline").is_empty());
    assert!(hits(&e, "").iter().all(|h| h.status == "Metadata only"));
}

#[test]
fn metadata_upgrade_resume_and_retry() {
    use search_core::PdfAction;
    let t = fixture();
    let (e, r, id) = setup(t.path());
    populate(&r);
    e.drain(|_| {}).unwrap();
    let key = hits(&e, "ext:xlsx")[0].id;
    drop(e);
    let dir = t.path().join("data");
    let db = rusqlite::Connection::open(dir.join("foundation.sqlite")).unwrap();
    db.execute_batch("DELETE FROM docs; UPDATE files SET status='Metadata only';")
        .unwrap();
    drop(db);
    let e = Engine::open(&dir).unwrap();
    e.backfill(|s| {
        if s.pdf.processed == 0 {
            e.pdf_control(PdfAction::Pause).unwrap()
        }
    })
    .unwrap();
    assert!(hits(&e, "timeline").is_empty());
    e.pdf_control(PdfAction::Resume).unwrap();
    e.backfill(|s| {
        if s.pdf.processed == 0 {
            e.pdf_control(PdfAction::Cancel).unwrap()
        }
    })
    .unwrap();
    drop(e);
    let e = Engine::open(&dir).unwrap();
    e.backfill(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().pdf.processed, 3);
    assert_eq!(hits(&e, "revenue")[0].id, key);
    drop(e);
    let e = Engine::open(&dir).unwrap();
    e.backfill(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().pdf.processed, 0);
    fs::write(r.join("report.xlsx"), &BOOK[..300]).unwrap();
    e.retry_pdf(key).unwrap();
    assert_eq!(hits(&e, "ext:xlsx")[0].status, "Failed");
    assert!(hits(&e, "revenue").is_empty());
    e.control(id, Remove).unwrap();
    assert!(e.retry_pdf(key).is_err());
}
fn until(test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "Office live update timeout"
        );
        thread::sleep(Duration::from_millis(25));
    }
}
#[test]
fn real_native_saves() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    e.listen(Default::default(), |_| {}).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(id, Watch).unwrap();
    until(|| e.snapshot().unwrap().locations[0].live == "Watching");
    let path = r.join("plan.docx");
    fs::write(&path, &WORD[..200]).unwrap();
    until(|| !hits(&e, "ext:docx").is_empty());
    let first = include_bytes!("../../../fixtures/office/Mercury.docx");
    let next = include_bytes!("../../../fixtures/office/Neptune.docx");
    assert_eq!(first.len(), next.len());
    fs::write(&path, first).unwrap();
    until(|| hits(&e, "Mercury").len() == 1);
    let stamp = path.metadata().unwrap().modified().unwrap();
    fs::write(&path, next).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    until(|| hits(&e, "Mercury").is_empty() && hits(&e, "Neptune").len() == 1);
    let tmp = r.join("save.tmp");
    fs::write(&tmp, WORD).unwrap();
    fs::rename(&tmp, &path).unwrap();
    until(|| hits(&e, "Neptune").is_empty() && hits(&e, "Mercury").len() == 1);
    let dir = r.join("sub");
    fs::create_dir(&dir).unwrap();
    let moved = dir.join("edition.docx");
    fs::rename(&path, &moved).unwrap();
    until(|| {
        hits(&e, "path:sub name:edition content:mercury").len() == 1 && hits(&e, "plan").is_empty()
    });
    let mut encrypted = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    encrypted.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
    fs::write(&moved, &encrypted).unwrap();
    until(|| {
        hits(&e, "mercury").is_empty()
            && hits(&e, "ext:docx")
                .first()
                .is_some_and(|h| h.status == "Protected")
    });
    fs::write(&moved, b"broken").unwrap();
    until(|| {
        hits(&e, "ext:docx")
            .first()
            .is_some_and(|h| h.status == "Failed")
    });
    fs::remove_file(moved).unwrap();
    until(|| hits(&e, "ext:docx").is_empty());
    for (file, data, term) in [
        ("active.xlsx", BOOK, "content:revenue ext:xlsx"),
        ("active.pptx", DECK, "content:replication ext:pptx"),
    ] {
        let p = r.join(file);
        fs::write(&p, data).unwrap();
        until(|| hits(&e, term).len() == 1);
        fs::write(&p, b"damaged").unwrap();
        until(|| hits(&e, term).is_empty());
        fs::remove_file(p).unwrap();
    }
    e.interrupt().unwrap();
}
