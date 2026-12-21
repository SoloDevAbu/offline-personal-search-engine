use search_core::{Action::*, Engine, pdf};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::{Hit, Query};
const RESEARCH: &[u8] = include_bytes!("../../../fixtures/pdf/research.pdf");
const RECEIPT: &[u8] = include_bytes!("../../../fixtures/pdf/receipt.pdf");
const IMAGE: &[u8] = include_bytes!("../../../fixtures/pdf/scan.pdf");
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
fn protected(password: &str) -> Vec<u8> {
    use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions};
    let mut doc = Document::load_mem(RECEIPT).unwrap();
    let id = Object::string_literal("synthetic-id-123");
    doc.trailer.set("ID", vec![id.clone(), id]);
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: password,
        key_length: 128,
        permissions: Permissions::empty(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut out = vec![];
    doc.save_to(&mut out).unwrap();
    out
}
#[test]
fn real_documents_and_filtered_excerpts() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    fs::write(r.join("Guide.PDF"), RESEARCH).unwrap();
    fs::write(r.join("notes.pdf"), RECEIPT).unwrap();
    fs::create_dir(r.join(".ssh")).unwrap();
    fs::write(r.join(".ssh/secret.pdf"), RESEARCH).unwrap();
    e.drain(|_| {}).unwrap();
    for (q, page) in [
        ("content:\"machine learning\" ext:pdf", 4),
        ("ext:pdf \"distributed systems\"", 1),
        ("path:Research content:\"database architecture\"", 2),
        ("café Ω", 2),
        ("firstleaf", 1),
    ] {
        let rows = hits(&e, q);
        assert_eq!(rows.len(), 1, "{q}");
        assert_eq!(rows[0].page, Some(page), "{q} {rows:?}");
        assert!(rows[0].snippet.as_ref().unwrap().len() < 300);
    }
    let h = &hits(&e, "\"across boundaries\"")[0];
    assert_eq!((h.page, h.through, h.pages), (Some(1), Some(2), Some(4)));
    assert_eq!(hits(&e, "(invoice OR receipt) ext:pdf").len(), 2);
    assert_eq!(
        hits(&e, "ext:pdf -draft modified:month size:<10MB").len(),
        2
    );
    assert!(hits(&e, "name:invoice").is_empty());
    assert_eq!(
        e.authorized(h.id).unwrap(),
        r.join("Guide.PDF").canonicalize().unwrap()
    );
    e.control(id, Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].changed, 0);
    drop(e);
    let e = Engine::open(&t.path().join("data")).unwrap();
    assert_eq!(hits(&e, "finalleaf")[0].id, h.id);
}
#[test]
fn statuses_and_caps() {
    let t = fixture();
    let (e, r, _) = setup(t.path());
    let locked = protected("test");
    let restricted = protected("");
    let cases: [(&str, &[u8], &str); 8] = [
        ("scan", IMAGE, "No extractable text"),
        ("locked", &locked, "Protected"),
        ("restricted", &restricted, "Protected"),
        ("damaged", b"invalid", "Failed"),
        ("unfinished", &RESEARCH[..600], "Failed"),
        (
            "unsupported",
            include_bytes!("../../../fixtures/pdf/unsupported.pdf"),
            "Unsupported",
        ),
        (
            "partial",
            include_bytes!("../../../fixtures/pdf/partial.pdf"),
            "Partial",
        ),
        ("guide", RESEARCH, "Indexed"),
    ];
    for (name, data, _) in cases {
        fs::write(r.join(format!("{name}.pdf")), data).unwrap();
    }
    fs::File::create(r.join("huge.pdf"))
        .unwrap()
        .set_len(33 * 1024 * 1024)
        .unwrap();
    e.drain(|_| {}).unwrap();
    for (name, _, status) in cases {
        assert_eq!(
            hits(&e, &format!("name:{name}"))[0].status,
            status,
            "{name}"
        );
    }
    assert!(hits(&e, "content:receipt").is_empty());
    assert_eq!(hits(&e, "name:huge")[0].status, "Input too large");
    e.configure("System", 15, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(hits(&e, "name:guide")[0].status, "Truncated");
    assert!(hits(&e, "finalleaf").is_empty());
    assert_eq!(hits(&e, "content:field").len(), 1);
    e.configure("System", 0, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert!(hits(&e, "content:field").is_empty());
    assert!(
        hits(&e, "ext:pdf")
            .iter()
            .all(|h| h.status == "Metadata only" && h.pages.is_none())
    );
}
fn until(test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "PDF live update timeout"
        );
        thread::sleep(Duration::from_millis(25));
    }
}
#[test]
fn native_pdf_events() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    e.listen(Default::default(), |_| {}).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(id, Watch).unwrap();
    until(|| e.snapshot().unwrap().locations[0].live == "Watching");
    let p = r.join("pending.pdf");
    fs::write(&p, &RESEARCH[..512]).unwrap();
    until(|| !hits(&e, "ext:pdf").is_empty());
    fs::write(&p, RESEARCH).unwrap();
    until(|| hits(&e, "content:finalleaf").len() == 1);
    let tmp = r.join("temp.tmp");
    fs::write(&tmp, RECEIPT).unwrap();
    fs::rename(tmp, &p).unwrap();
    until(|| hits(&e, "content:receipt").len() == 1 && hits(&e, "finalleaf").is_empty());
    let dir = r.join("sub");
    fs::create_dir(&dir).unwrap();
    let moved = dir.join("edition.pdf");
    fs::rename(&p, &moved).unwrap();
    until(|| {
        hits(&e, "name:edition path:sub content:receipt").len() == 1
            && hits(&e, "pending").is_empty()
    });
    fs::write(&moved, protected("test")).unwrap();
    until(|| {
        hits(&e, "ext:pdf")
            .first()
            .is_some_and(|h| h.status == "Protected")
            && hits(&e, "receipt").is_empty()
    });
    fs::write(&moved, RESEARCH).unwrap();
    until(|| hits(&e, "firstleaf").len() == 1);
    fs::write(&moved, IMAGE).unwrap();
    until(|| {
        hits(&e, "firstleaf").is_empty()
            && hits(&e, "ext:pdf")
                .first()
                .is_some_and(|h| h.status == "No extractable text")
    });
    fs::remove_file(moved).unwrap();
    until(|| hits(&e, "ext:pdf").is_empty());
    e.interrupt().unwrap();
}

#[test]
fn upgrade_pause_cancel_restart_and_targeted_retry() {
    use search_core::PdfAction;
    let t = fixture();
    let (e, r, id) = setup(t.path());
    let sub = r.join("sub");
    fs::create_dir(&sub).unwrap();
    let second = e.add(&sub).unwrap();
    let p = sub.join("guide.pdf");
    fs::write(&p, RESEARCH).unwrap();
    fs::write(r.join("old.pdf"), RECEIPT).unwrap();
    fs::write(r.join("plain.txt"), "content").unwrap();
    e.drain(|_| {}).unwrap();
    let guide = hits(&e, "name:guide")[0].id;
    let txt = hits(&e, "ext:txt")[0].id;
    assert!(e.retry_pdf(txt).is_err());
    drop(e);
    let dir = t.path().join("data");
    let db = rusqlite::Connection::open(dir.join("foundation.sqlite")).unwrap();
    db.execute_batch(
        "DELETE FROM docs WHERE rowid IN (SELECT id FROM files WHERE ext='pdf');
      UPDATE files SET status='Metadata only' WHERE ext='pdf';",
    )
    .unwrap();
    let e = Engine::open(&dir).unwrap();
    e.backfill(|s| {
        if s.pdf.processed == 0 {
            e.pdf_control(PdfAction::Pause).unwrap()
        }
    })
    .unwrap();
    assert!(hits(&e, "content:invoice").is_empty());
    e.pdf_control(PdfAction::Resume).unwrap();
    e.backfill(|s| {
        if s.pdf.processed == 0 {
            e.pdf_control(PdfAction::Cancel).unwrap()
        }
    })
    .unwrap();
    assert!(hits(&e, "content:receipt").is_empty());
    // Upgrade the unchanged file via an ordinary rescan of the overlapping root.
    e.control(second, Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(hits(&e, "invoice")[0].id, guide);
    drop(e);
    let e = Engine::open(&dir).unwrap();
    e.backfill(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().pdf.processed, 1);
    assert_eq!(hits(&e, "receipt").len(), 1);
    e.control(id, Remove).unwrap();
    assert_eq!(hits(&e, "invoice")[0].id, guide);
    fs::write(&p, RECEIPT).unwrap();
    e.retry_pdf(guide).unwrap();
    assert!(hits(&e, "invoice").is_empty());
    assert_eq!(hits(&e, "receipt")[0].pages, Some(1));
    drop(e);
    let e = Engine::open(&dir).unwrap();
    e.backfill(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().pdf.processed, 0);
    e.control(second, Remove).unwrap();
    assert!(e.retry_pdf(guide).is_err());
    assert!(hits(&e, "receipt").is_empty());
}

#[test]
fn invalidation_during_extraction_cannot_publish() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    let p = r.join("edition.pdf");
    fs::write(&p, RECEIPT).unwrap();
    e.drain(|_| {}).unwrap();
    let key = hits(&e, "receipt")[0].id;
    e.configure("Dark", 262144, "edition.pdf").unwrap();
    e.drain(|_| {}).unwrap();
    assert!(e.retry_pdf(key).is_err());
    assert!(hits(&e, "receipt").is_empty());
    e.control(id, Remove).unwrap();
}
