use search_core::{Action::*, Engine, PdfAction, pdf};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::{Hit, Query};
const TILES: &[u8] = include_bytes!("../../../fixtures/images/tiles.png");
const BLUE: &[u8] = include_bytes!("../../../fixtures/images/blue.png");
const RED: &[u8] = include_bytes!("../../../fixtures/images/red.png");
fn fixture() -> tempfile::TempDir {
    pdf::register(env!("CARGO_BIN_EXE_pdf-worker").into());
    #[cfg(windows)]
    return tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    tempfile::tempdir().unwrap()
}
fn setup(dir: &Path) -> (Arc<Engine>, std::path::PathBuf, i64) {
    let path = dir.join("Scenery");
    fs::create_dir(&path).unwrap();
    let e = Arc::new(Engine::open(&dir.join("data")).unwrap());
    let id = e.add(&path).unwrap();
    (e, path, id)
}
fn hits(e: &Engine, text: &str) -> Vec<Hit> {
    e.search(&Query {
        text: text.into(),
        ..Default::default()
    })
    .unwrap_or_else(|err| panic!("{text}: {err}"))
    .rows
}
fn until(test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "image event timeout"
        );
        thread::sleep(Duration::from_millis(25));
    }
}
#[test]
fn real_images_color_metadata_and_scopes() {
    let t = fixture();
    let (e, root, id) = setup(t.path());
    for item in Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/images")
        .read_dir()
        .unwrap()
    {
        let f = item.unwrap();
        fs::copy(f.path(), root.join(f.file_name())).unwrap();
    }
    fs::write(root.join("false.jpg"), TILES).unwrap();
    fs::copy(root.join("tiles.tiff"), root.join("short.TIF")).unwrap();
    fs::write(root.join("truncated.png"), &TILES[..56]).unwrap();
    fs::write(
        root.join("unsafe.svg"),
        b"<!DOCTYPE svg><svg width='44' height='33'/>",
    )
    .unwrap();
    fs::write(root.join("unsupported.heic"), TILES).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(
        hits(&e, "type:image ext:tif color:blue")[0]
            .image
            .as_ref()
            .unwrap()
            .format,
        "TIFF"
    );
    let tiles = hits(&e, "name:tiles");
    assert_eq!(tiles.len(), 4);
    for h in tiles {
        assert_eq!(h.status, "Indexed", "{h:?}");
        let p = h.image.unwrap();
        assert_eq!(p.palette.len(), 2);
        assert_eq!((p.palette[0].rgb, p.palette[0].weight), (0xff, 7500));
        assert_eq!((p.palette[1].rgb, p.palette[1].weight), (0xff0000, 2500));
        assert_eq!(p.transparent, Some(false));
    }
    for q in [
        "color:red name:tiles",
        "dominant:blue name:tiles",
        "ratio:16:9 dimensions:160x90 name:tiles",
        "(color:green OR color:blue) name:tiles",
        "orientation:landscape -grayscale:true name:tiles",
    ] {
        assert_eq!(hits(&e, q).len(), 4, "{q}")
    }
    assert!(hits(&e, "dominant:red name:tiles").is_empty());
    let camera = hits(
        &e,
        "camera:\"Canon\" orientation:portrait taken:2026-01-01..2026-12-31 height:>=160 width:<100",
    );
    assert_eq!(camera.len(), 1, "{:?}", hits(&e, "ext:jpg"));
    let p = camera[0].image.as_ref().unwrap();
    assert_eq!(
        (p.rotation, p.width, p.height, p.iso),
        (7, 90, 160, Some(400))
    );
    assert_eq!(
        (p.focal, p.exposure, p.aperture),
        (Some(35.), Some(1. / 125.), Some(2.8))
    );
    assert_eq!(p.model.as_deref(), Some("Synthetic 6"));
    assert!(
        !serde_json::to_string(&camera)
            .unwrap()
            .contains("excluded-serial")
    );
    let gif = hits(&e, "animated:true color:red");
    assert_eq!(gif.len(), 1);
    assert_eq!(gif[0].image.as_ref().unwrap().frames, Some(2));
    assert_eq!(
        hits(&e, "name:false")[0].image.as_ref().unwrap().format,
        "PNG"
    );
    let alpha = hits(&e, "transparent:true ext:png");
    assert_eq!(alpha.len(), 1);
    assert_eq!(alpha[0].name, "alpha.png");
    assert!((7980..=8000).contains(&alpha[0].image.as_ref().unwrap().palette[0].weight));
    assert!(hits(&e, "name:alpha color:red").is_empty());
    assert_eq!(
        hits(&e, "name:gradient")[0]
            .image
            .as_ref()
            .unwrap()
            .palette
            .len(),
        5
    );
    assert_eq!(
        hits(&e, "orientation:square grayscale:true brightness:light")[0].name,
        "blank.png"
    );
    assert_eq!(
        hits(&e, "color:#0000ff brightness:dark")[0].name,
        "blue.png"
    );
    assert_eq!(hits(&e, "color:#0000ff~0 name:near").len(), 0);
    assert_eq!(hits(&e, "color:#0000ff name:near").len(), 1);
    assert_eq!(
        hits(&e, "name:oversize width:>=1920")[0].status,
        "Pixel limit"
    );
    assert_eq!(hits(&e, "width:1920 ext:svg")[0].status, "Dimensions only");
    assert_eq!(hits(&e, "name:unsafe")[0].status, "Failed");
    assert_eq!(hits(&e, "name:unsupported")[0].status, "Metadata only");
    assert!(hits(&e, "name:truncated color:blue").is_empty());
    assert!(hits(&e, "name:truncated")[0].image.is_some());
    e.control(id, Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].changed, 0);
}

#[test]
fn independent_setting_upgrade_and_privacy() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    fs::write(r.join("art.png"), TILES).unwrap();
    fs::write(r.join("note.txt"), "stillsearchable").unwrap();
    e.configure_images("System", 262144, "", Some(false))
        .unwrap();
    e.drain(|_| {}).unwrap();
    let key = hits(&e, "name:art")[0].id;
    assert!(hits(&e, "color:blue").is_empty());
    assert!(e.retry_pdf(key).is_err());
    e.configure_images("System", 262144, "", Some(true))
        .unwrap();
    e.backfill(|s| {
        if s.pdf.processed == 0 {
            e.pdf_control(PdfAction::Pause).unwrap()
        }
    })
    .unwrap();
    assert!(hits(&e, "color:blue").is_empty());
    e.pdf_control(PdfAction::Resume).unwrap();
    e.backfill(|s| {
        if s.pdf.processed == 0 {
            e.pdf_control(PdfAction::Cancel).unwrap()
        }
    })
    .unwrap();
    drop(e);
    let e = Engine::open(&t.path().join("data")).unwrap();
    e.backfill(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().pdf.processed, 1);
    assert_eq!(hits(&e, "color:blue")[0].id, key);
    fs::write(r.join("art.png"), RED).unwrap();
    e.retry_pdf(key).unwrap();
    assert!(hits(&e, "color:blue").is_empty());
    assert_eq!(hits(&e, "color:red")[0].id, key);
    e.configure_images("Dark", 262144, "", Some(false)).unwrap();
    assert!(hits(&e, "color:red").is_empty());
    assert_eq!(hits(&e, "stillsearchable").len(), 1);
    e.configure("Dark", 0, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert!(hits(&e, "width:64").is_empty());
    e.configure_images("Dark", 0, "", Some(true)).unwrap();
    e.backfill(|_| {}).unwrap();
    assert_eq!(hits(&e, "color:red").len(), 1);
    assert!(hits(&e, "stillsearchable").is_empty());
    e.control(id, Remove).unwrap();
    assert!(hits(&e, "width:64").is_empty());
}
#[test]
fn live_replacements_moves_and_deletion() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    e.listen(Default::default(), |_| {}).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(id, Watch).unwrap();
    until(|| e.snapshot().unwrap().locations[0].live == "Watching");
    let path = r.join("photo.png");
    let mut blue = BLUE.to_vec();
    blue.resize(RED.len(), 0);
    fs::write(&path, &blue).unwrap();
    until(|| hits(&e, "color:blue").len() == 1);
    let stamp = path.metadata().unwrap().modified().unwrap();
    fs::write(&path, RED).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    until(|| hits(&e, "color:red").len() == 1 && hits(&e, "color:blue").is_empty());
    let tmp = r.join("new.tmp");
    fs::write(&tmp, TILES).unwrap();
    fs::rename(&tmp, &path).unwrap();
    until(|| hits(&e, "dominant:blue").len() == 1);
    let sub = r.join("sub");
    fs::create_dir(&sub).unwrap();
    let moved = sub.join("moved.png");
    fs::rename(path, &moved).unwrap();
    until(|| {
        hits(&e, "path:sub name:moved color:red").len() == 1 && hits(&e, "name:photo").is_empty()
    });
    fs::write(&moved, b"corrupt").unwrap();
    until(|| hits(&e, "color:red").is_empty() && hits(&e, "width:160").is_empty());
    fs::remove_file(moved).unwrap();
    until(|| hits(&e, "ext:png").is_empty());
    e.interrupt().unwrap()
}

#[test]
fn changing_image_eligibility_does_not_release_document_upgrade_holds() {
    let t = fixture();
    let (e, root, _) = setup(t.path());
    fs::write(
        root.join("a.pdf"),
        include_bytes!("../../../fixtures/pdf/receipt.pdf"),
    )
    .unwrap();
    fs::write(
        root.join("b.xlsx"),
        include_bytes!("../../../fixtures/office/Forecast.xlsx"),
    )
    .unwrap();
    fs::write(root.join("c.png"), BLUE).unwrap();
    let cap = e.snapshot().unwrap().cap;
    e.configure_images("System", cap, "", Some(false)).unwrap();
    e.drain(|_| {}).unwrap();
    drop(e);
    // Simulate a pre-extraction index using the same fixture as the migration tests.
    let dir = t.path().join("data");
    let db = rusqlite::Connection::open(dir.join("foundation.sqlite")).unwrap();
    db.execute_batch("DELETE FROM docs; UPDATE files SET status='Metadata only'")
        .unwrap();
    drop(db);
    let e = Engine::open(&dir).unwrap();
    for action in [PdfAction::Pause, PdfAction::Cancel] {
        e.backfill(|s| {
            if s.pdf.processed == 0 {
                e.pdf_control(action).unwrap();
            }
        })
        .unwrap();
        let held = e.snapshot().unwrap().pdf.state;
        for analysis in [true, false, true] {
            e.configure_images("System", cap, "", Some(analysis))
                .unwrap();
            // Settings schedules this even when the upgrade is held.
            e.backfill(|_| panic!("upgrade ran without Resume"))
                .unwrap();
            let now = e.snapshot().unwrap().pdf;
            assert_eq!(now.state, held);
            assert_eq!(now.processed, 0);
            assert!(hits(&e, "content:receipt OR content:revenue OR color:blue").is_empty());
        }
        e.pdf_control(PdfAction::Resume).unwrap();
    }
    e.backfill(|_| {}).unwrap();
    for query in ["content:receipt", "content:revenue", "color:blue"] {
        assert_eq!(hits(&e, query).len(), 1, "{query}");
    }
    assert_eq!(e.snapshot().unwrap().pdf.processed, 3);
}
