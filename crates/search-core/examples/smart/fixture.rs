use image::{
    ImageDecoder, ImageEncoder, ImageReader, codecs::jpeg::JpegEncoder, metadata::Orientation,
};
use search_core::{Engine, OcrAction, SemanticAction::*};
use std::{
    fs,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

fn at(s: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp()
}
pub fn q(text: &str) -> Query {
    let mut q = Query {
        text: text.into(),
        smart: true,
        ..Default::default()
    };
    q.dates.reference = Some(at("2027-04-21T12:00:00Z"));
    q
}
pub fn populate(dir: &Path, repo: &Path) -> (Arc<Engine>, i64) {
    let root = dir.join("collection");
    let src = repo.join("fixtures");
    fs::create_dir(&root).unwrap();
    for (input, name) in [
        ("pdf/research.pdf", "01.pdf"),
        ("pdf/receipt.pdf", "02.pdf"),
        ("office/Architecture.pptx", "03.pptx"),
        ("office/Forecast.xlsx", "04.xlsx"),
        ("office/Agreement.docx", "08.docx"),
        ("ocr/light.png", "19.png"),
        ("ocr/dark.png", "20.png"),
    ] {
        fs::copy(src.join(input), root.join(name)).unwrap();
    }
    for id in [0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12] {
        fs::copy(
            src.join(format!("visual/{id}.png")),
            root.join(format!("{id:02}.png")),
        )
        .unwrap();
    }
    // Copy the synthetic camera date but strip the mirror/rotation flag.
    let mut exif = ImageReader::open(src.join("images/rotated.jpg"))
        .unwrap()
        .into_decoder()
        .unwrap()
        .exif_metadata()
        .unwrap()
        .unwrap();
    let _ = Orientation::remove_from_exif_chunk(&mut exif);
    let mut out = JpegEncoder::new(fs::File::create(root.join("07.jpg")).unwrap());
    out.set_exif_metadata(exif).unwrap();
    out.encode_image(&image::open(src.join("visual/7.png")).unwrap().to_rgb8())
        .unwrap();
    drop(out);
    for (file, body) in [
        (
            "02-other.md",
            "Staff parking permits, cafeteria and meeting room access for employees.",
        ),
        (
            "05.txt",
            "Refund policy for customer purchases and returns. Reimbursement is issued to the original card.",
        ),
        (
            "07.txt",
            "How to get a bank loan and save money for the future.",
        ),
        (
            "Amazon invoice.txt",
            "Amazon invoice total including delivery costs",
        ),
        ("Amazon invoice draft.txt", "Provisional amounts"),
        (
            "invoice-notes.txt",
            "Preparing invoices for the next quarter",
        ),
        (
            "Amazon.txt",
            "The Amazon rainforest is a tropical rainforest.",
        ),
    ] {
        fs::write(root.join(file), body).unwrap();
    }
    fs::copy(root.join("05.txt"), root.join("06.txt")).unwrap();
    for (file, stamp) in [
        ("03.pptx", "2027-04-20T12:00:00Z"),
        ("Amazon invoice.txt", "2027-03-05T12:00:00Z"),
        ("Amazon invoice draft.txt", "2026-03-05T12:00:00Z"),
    ] {
        fs::OpenOptions::new()
            .write(true)
            .open(root.join(file))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(at(stamp) as u64))
            .unwrap();
    }
    let e = Arc::new(
        Engine::open_with_model(&dir.join("db"), repo.join("src-tauri/minilm.q8")).unwrap(),
    );
    e.listen(Default::default(), |_| {}).unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    // Index the payroll passage after all images. A visual neighbor then
    // has a smaller ID regardless of the host's directory enumeration order.
    fs::write(
        root.join("02.md"),
        "Payroll schedule, salaries, wages and staff benefits.",
    )
    .unwrap();
    e.control(id, search_core::Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    (e, id)
}
pub fn enable(e: &Arc<Engine>, id: i64) {
    e.ocr_control(OcrAction::Enable {
        roots: vec![id],
        raster: true,
        scans: false,
    })
    .unwrap();
    e.semantic_control(Enable { roots: vec![id] }).unwrap();
    e.visual_control(Enable { roots: vec![id] }).unwrap();
}
pub fn ready(e: &Engine) {
    let t = Instant::now();
    loop {
        let s = e.snapshot().unwrap();
        if s.semantic.state == "Ready" && s.visual.state == "Ready" && s.ocr.state == "Ready" {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(120));
        thread::sleep(Duration::from_millis(30));
    }
}
pub fn measure(e: &Engine) -> serde_json::Value {
    let mut scores = serde_json::Map::new();
    for split in ["dev", "held"] {
        for mode in ["keyword", "semantic", "visual", "smart"] {
            let mut total = [0.; 5];
            let mut count = 0.;
            for row in include_str!("../../../../fixtures/smart/judgments.tsv").lines() {
                let mut parts = row.split('\t');
                if parts.next() != Some(split) {
                    continue;
                }
                let mut query = q(parts.next().unwrap());
                let targets = parts.next().unwrap().split(',').collect::<Vec<_>>();
                query.smart = mode == "smart";
                query.visual = mode == "visual";
                query.semantic = mode == "semantic";
                let page = e.search(&query).unwrap();
                let ranks = page
                    .rows
                    .iter()
                    .take(10)
                    .enumerate()
                    .filter(|(_, h)| targets.contains(&h.name.as_str()))
                    .map(|(i, _)| i + 1)
                    .collect::<Vec<_>>();
                for (i, k) in [1, 3, 10].into_iter().enumerate() {
                    total[i] += ranks.iter().filter(|&&rank| rank <= k).count() as f64
                        / targets.len() as f64;
                }
                let gain = |r: usize| 1. / ((r + 1) as f64).log2();
                if let Some(&r) = ranks.first() {
                    total[3] += 1. / r as f64;
                }
                total[4] += ranks.iter().copied().map(gain).sum::<f64>()
                    / (1..=targets.len()).map(gain).sum::<f64>();
                count += 1.;
                if split == "dev" && mode == "smart" {
                    assert!(
                        ranks.first().is_some_and(|&r| r <= 3),
                        "missing target {targets:?}"
                    );
                }
            }
            for (k, v) in ["R1", "R3", "R10", "MRR", "NDCG10"].iter().zip(total) {
                scores.insert(format!("{split}_{mode}_{k}"), (v / count).into());
            }
        }
    }
    scores.into()
}
