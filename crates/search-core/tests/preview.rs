use search_core::{Action, Engine, OcrAction, Preview, PreviewRequest, pdf};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::{Hit, Query};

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
            .join("../../fixtures")
            .join(name),
        dir.join(name.split('/').next_back().unwrap()),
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
fn request(e: &Engine, query: &str, request: u64) -> PreviewRequest {
    let hit = hits(e, query).remove(0);
    PreviewRequest {
        id: hit.id,
        request,
        location: hit.location,
        matched: hit.matched.or_else(|| Some(query.into())),
        part: hit.page.map(|x| x as usize),
        edge: 256,
    }
}

#[test]
fn documents_and_revocable_scans() {
    let (d, e) = setup();
    let root = d.path().join("documents");
    for file in [
        "office/Agreement.docx",
        "office/Forecast.xlsx",
        "office/Architecture.pptx",
        "ocr/mixed.pdf",
    ] {
        put(&root, file);
    }
    fs::write(
        root.join("sample.md"),
        format!("{}<script>needle</script>", "a line\n".repeat(242)),
    )
    .unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    for (i, (term, label)) in [
        ("employment", "Paragraph 2"),
        ("revenue", "Sheet Q4 · B17"),
        ("ext:pptx", "Slide 1"),
        ("needle", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let Preview::Document { sections, part, .. } =
            e.preview(request(&e, term, i as u64 + 1)).unwrap()
        else {
            panic!()
        };
        assert!(sections.iter().any(|s| s.label == label), "{sections:?}");
        if term == "needle" {
            assert_eq!(part, 2);
            assert!(sections[0].text.ends_with("<script>needle</script>"));
        }
    }
    let page = |n| {
        let mut q = request(&e, "ext:pdf", n);
        q.part = Some(2);
        let Preview::Document { sections, part, .. } = e.preview(q).unwrap() else {
            panic!()
        };
        assert_eq!(part, 2);
        sections
    };
    assert!(page(5).is_empty());
    consent(&e, vec![id]);
    ready(&e);
    assert_eq!(page(6)[0].label, "OCR");
    e.ocr_control(OcrAction::Disable).unwrap();
    assert!(page(7).is_empty());
    let note = request(&e, "ext:md", 8).id;
    fs::write(root.join("sample.md"), "amended").unwrap();
    e.reindex_file(note).unwrap();
    assert_eq!(hits(&e, "amended")[0].id, note);
    assert!(hits(&e, "needle").is_empty());
    e.configure_images("System", 262144, "", Some(false))
        .unwrap();
    e.configure("System", 0, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert!(e.preview(request(&e, "ext:md", 8)).is_err());
}

#[test]
fn isolated_pixels_cache_and_cancellation() {
    let (d, e) = setup();
    let root = d.path().join("pictures");
    for file in [
        "rotated.jpg",
        "oversize.png",
        "alpha.png",
        "tiles.bmp",
        "tiles.tiff",
        "tiles.webp",
        "tiles.png",
        "motion.gif",
        "vector.svg",
    ] {
        put(&root, &format!("images/{file}"));
    }
    fs::write(root.join("broken.png"), b"broken").unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    for (i, query) in [
        "rotated",
        "alpha",
        "ext:bmp",
        "ext:tiff",
        "ext:webp",
        "motion",
        "tiles ext:png",
    ]
    .into_iter()
    .enumerate()
    {
        let Preview::Image(bytes) = e.preview(request(&e, query, i as u64 + 1)).unwrap() else {
            panic!()
        };
        if i == 0 {
            assert_eq!(&bytes[..8], &[90, 0, 0, 0, 160, 0, 0, 0]);
        }
        if i == 1 {
            assert!(bytes[19..].iter().step_by(4).any(|b| *b == 0));
        }
    }
    assert_eq!(e.preview_cache().0, 6);
    e.release_idle();
    assert_eq!(e.preview_cache(), (0, 0));
    for (i, term) in ["oversize", "broken", "vector"].into_iter().enumerate() {
        assert!(e.preview(request(&e, term, 8 + i as u64)).is_err());
    }
    e.close_preview(12, false);
    assert!(e.preview(request(&e, "alpha", 11)).is_err());
    let q = request(&e, "alpha", 13);
    fs::write(root.join("alpha.png"), b"x").unwrap();
    assert!(e.preview(q).is_err());
    let q = request(&e, "rotated", 14);
    e.configure_images("System", 262144, "", Some(false))
        .unwrap();
    assert!(e.reindex_file(q.id).is_err());
    e.control(id, Action::Disable).unwrap();
    assert!(e.preview(q).is_err());
    assert_eq!(e.preview_cache(), (0, 0));
}
#[test]
fn ranges_are_bounded_and_revoked() {
    let (d, e) = setup();
    let root = d.path().join("music");
    fs::create_dir(&root).unwrap();
    let path = root.join("song.wav");
    fs::write(&path, b"RIFF1234WAVE").unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(2 << 20)
        .unwrap();
    fs::write(root.join("fake.mp4"), b"#EXTM3U\nplaylist").unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    assert!(e.preview(request(&e, "fake", 1)).is_err());
    let ticket = |i| {
        let Preview::Media { token, .. } = e.preview(request(&e, "song", i)).unwrap() else {
            panic!()
        };
        token
    };
    let token = ticket(2);
    let get = |h| e.media_chunk(&token, Some(h), false);
    assert!(e.media_chunk("song.wav", None, false).is_err());
    assert_eq!(get("bytes=8-11").unwrap().data, b"WAVE");
    assert_eq!(get("bytes=2-").unwrap().data.len(), 1 << 20);
    assert_eq!(get("bytes=-5").unwrap().data.len(), 5);
    assert!(get("bytes=3-0").is_err());
    assert!(get("bytes=0-1,3-4").is_err());
    let other = ticket(3);
    assert!(get("bytes=0-").is_err());
    e.close_preview(3, true);
    assert!(e.media_chunk(&other, None, true).is_err());
    let last = ticket(4);
    e.control(id, Action::Remove).unwrap();
    assert!(e.media_chunk(&last, None, false).is_err());
}
#[test]
fn live_change_and_deletion() {
    let (d, e) = setup();
    let root = d.path().join("files");
    put(&root, "images/red.png");
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    e.control(id, Action::Watch).unwrap();
    until(&e, || e.snapshot().unwrap().locations[0].live == "Watching");
    let first = e.preview(request(&e, "red", 1)).unwrap();
    fs::write(
        root.join("red.png"),
        include_bytes!("../../../fixtures/images/blue.png"),
    )
    .unwrap();
    until(&e, || {
        !hits(&e, "color:blue images since January 2000").is_empty()
    });
    let q = request(&e, "red", 3);
    let next = e.preview(request(&e, "red", 2)).unwrap();
    let (Preview::Image(a), Preview::Image(b)) = (first, next) else {
        panic!()
    };
    assert!(a != b);
    fs::remove_file(root.join("red.png")).unwrap();
    until(&e, || hits(&e, "red from this year").is_empty());
    assert!(e.preview(q).is_err());
    e.interrupt().unwrap();
}
