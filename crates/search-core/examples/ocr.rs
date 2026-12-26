// Physical files, real consent, worker reuse, FTS writes and foreground reads.
use search_core::{Action, Engine, OcrAction, ocr, pdf};
use std::{
    env,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn main() {
    ocr::fixture_model(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/eng.traineddata"
    ));
    pdf::init();
    let base = PathBuf::from(env::args_os().nth(1).unwrap());
    let e = Arc::new(Engine::open(&base.join("data")).unwrap());
    e.listen(Default::default(), |_| {}).unwrap();
    let root = base.join("receipts");
    let count = root.read_dir().unwrap().count();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    let size = || {
        let db = storage::Database::reader(&base.join("data/foundation.sqlite")).unwrap();
        db.connection()
            .query_row(
                "SELECT page_size*(page_count-freelist_count)
            FROM pragma_page_size,pragma_page_count,pragma_freelist_count",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap()
    };
    let pages = size();
    let start_bytes = e.snapshot().unwrap().bytes;
    println!("off");
    thread::sleep(Duration::from_secs(2));
    let workers = pdf::started();
    let query = Query {
        text: "ocr:payment".into(),
        ..Default::default()
    };
    assert!(e.search(&query).unwrap().rows.is_empty());
    println!("batch");
    let start = Instant::now();
    e.ocr_control(OcrAction::Enable {
        roots: vec![id],
        raster: true,
        scans: true,
    })
    .unwrap();
    let mut latency = vec![];
    while e.snapshot().unwrap().ocr.state != "Ready" {
        let t = Instant::now();
        e.search(&query).unwrap();
        latency.push(ms(t));
        assert!(ms(start) < 120000.);
        thread::sleep(Duration::from_millis(10));
    }
    let elapsed = ms(start);
    let hits = e.search(&query).unwrap().rows;
    assert_eq!(hits.len(), count);
    let growth = e.snapshot().unwrap().bytes as i64 - start_bytes as i64;
    let allocated = size() - pages;
    let used = pdf::started() - workers;
    assert!(used < count);
    println!("on");
    thread::sleep(Duration::from_secs(2));
    println!("rescan");
    let start = Instant::now();
    e.control(id, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    let rescan = ms(start);
    assert_eq!(pdf::started() - workers, used);
    assert_eq!(e.snapshot().unwrap().ocr.completed, count);
    e.ocr_control(OcrAction::Retry { id: hits[0].id }).unwrap();
    while pdf::started() == workers + used {
        assert!(ms(start) < 5000.);
        thread::sleep(Duration::from_millis(1));
    }
    let start = Instant::now();
    e.ocr_control(OcrAction::Cancel).unwrap();
    e.interrupt().unwrap();
    let cancel = ms(start);
    let state = e.snapshot().unwrap().ocr;
    assert_eq!(state.state, "Cancelled");
    assert_eq!(state.pending, 0);
    latency.sort_by(f64::total_cmp);
    println!(
        "{}",
        serde_json::json!({
            "files":count,
            "elapsedMs":elapsed,
            "workers":used,
            "filesPerSec":count as f64*1000./elapsed,
            "dbAndWalBytes":growth,
            "allocatedBytes":allocated,
            "unchangedMs":rescan,
            "cancelAndJoinMs":cancel,
            "searchCount":latency.len(),
            "searchP95Ms":latency[latency.len()*95/100]
        })
    );
}
