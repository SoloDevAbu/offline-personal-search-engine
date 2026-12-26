// Real decoder and database paths. No renderer or UI time in these measurements.
use search_core::{Engine, Preview, PreviewRequest, pdf};
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn main() {
    pdf::init();
    let base = PathBuf::from(env::args_os().nth(1).unwrap());
    let loops = env::args().nth(2).unwrap().parse::<u64>().unwrap();
    let root = base.join("files");
    fs::create_dir(&root).unwrap();
    for i in 0..8 {
        fs::copy("fixtures/ocr/light.png", root.join(format!("{i}.png"))).unwrap();
    }
    fs::copy("fixtures/pdf/research.pdf", root.join("notes.pdf")).unwrap();
    let engine = Arc::new(Engine::open(&base.join("db")).unwrap());
    engine.add(&root).unwrap();
    engine.drain(|_| {}).unwrap();
    let q = Query {
        text: "ext:png".into(),
        ..Default::default()
    };
    let hits = engine.search(&q).unwrap().rows;
    let doc = engine
        .search(&Query {
            text: "ext:pdf".into(),
            ..Default::default()
        })
        .unwrap()
        .rows[0]
        .id;
    let load = |request, id| {
        let t = Instant::now();
        let out = engine
            .preview(PreviewRequest {
                id,
                request,
                edge: 680,
                part: Some(2),
                ..Default::default()
            })
            .unwrap();
        if id == doc {
            assert!(matches!(out, Preview::Document { part: 2, .. }))
        } else {
            assert!(matches!(out, Preview::Image(_)))
        }
        ms(t)
    };
    let pause = || thread::sleep(Duration::from_millis(250));
    println!("before");
    pause();
    let first = load(1, hits[0].id);
    let count = pdf::started();
    let warm = load(2, hits[0].id);
    assert_eq!(count, pdf::started());
    let page = load(3, doc);
    for (i, hit) in hits.iter().enumerate() {
        load(i as u64 + 4, hit.id);
    }
    let (entries, bytes) = engine.preview_cache();
    assert!(entries <= 6 && bytes <= 12 << 20 && entries > 0);
    let count = pdf::started();
    load(12, hits[0].id);
    assert_eq!(count + 1, pdf::started());
    let mut times = vec![];
    let mut reads = vec![];
    thread::scope(|scope| {
        let task = scope.spawn(|| {
            for i in 0..loops {
                engine.close_preview(13 + i * 2, true);
                times.push(load(14 + i * 2, hits[i as usize % 8].id));
            }
        });
        while !task.is_finished() {
            let t = Instant::now();
            engine.search(&q).unwrap();
            reads.push(ms(t));
            thread::sleep(Duration::from_millis(2));
        }
    });
    let start = Instant::now();
    for i in 0..100 {
        engine.close_preview(1000 + i, false);
        assert!(
            engine
                .preview(PreviewRequest {
                    request: 1000 + i,
                    id: hits[0].id,
                    edge: 680,
                    ..Default::default()
                })
                .is_err()
        );
    }
    let rapid = ms(start);
    let last = load(1100, hits[1].id);
    engine.close_preview(1100, true);
    assert_eq!(engine.preview_cache(), (0, 0));
    println!("closed");
    pause();
    reads.sort_by(f64::total_cmp);
    times.sort_by(f64::total_cmp);
    println!(
        "{}",
        serde_json::json!({"coldMs":first,"cacheMs":warm,"pdfPageMs":page,"cacheBytes":bytes,"entries":entries,"cycles":loops,"imageP50Ms":times[times.len()/2],"imageP95Ms":times[times.len()*95/100],"discard100Ms":rapid,"latestMs":last,"searchP95Ms":reads[reads.len()*95/100],"searchSamples":reads.len()})
    );
}
