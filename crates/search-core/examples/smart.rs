//! End-to-end file workload. No synthetic vectors or timing-only shortcuts.
#[path = "smart/fixture.rs"]
mod fixture;
use fixture::*;
use search_core::SemanticAction;
use std::{
    env,
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn stage(s: &str) {
    println!("{s}");
    thread::sleep(Duration::from_millis(80));
}
fn percentile(mut v: Vec<f64>, p: usize) -> f64 {
    v.sort_by(f64::total_cmp);
    v[(v.len() * p - 1) / 100]
}
fn main() {
    search_core::ocr::fixture_model(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src-tauri/eng.traineddata"
    ));
    search_core::pdf::init();
    let path = env::args_os().nth(1).unwrap();
    let full = env::args().nth(2).unwrap() == "full";
    let (e, id) = populate(Path::new(&path), Path::new("."));
    let query = q("getting my money back");
    stage("disabled");
    enable(&e, id);
    ready(&e);
    let mut metrics = measure(&e);
    stage("active");
    if full {
        thread::sleep(Duration::from_secs(21));
        stage("unloaded");
        metrics["coldMs"] = e.search(&query).unwrap().ms.into();
    }
    stage("warm");
    let mut times = vec![];
    let mut fusion = vec![];
    for _ in 0..if full { 5 } else { 1 } {
        for text in [
            "getting my money back",
            "screenshot of a dark editor",
            "employee compensation",
            "red car parked outside",
        ] {
            let page = e.search(&q(text)).unwrap();
            assert!(!page.rows.is_empty());
            times.push(page.ms);
            fusion.push(page.fusion_ms);
        }
    }
    metrics["warmP50Ms"] = percentile(times.clone(), 50).into();
    metrics["warmP95Ms"] = percentile(times, 95).into();
    metrics["fusionP95Ms"] = percentile(fusion, 95).into();
    let t = Instant::now();
    thread::scope(|scope| {
        let mut calls = vec![];
        for i in 0..8 {
            let e = &e;
            calls.push(scope.spawn(move || {
                e.search_request(1000 + i, &q(&"employee compensation"[..7 + i as usize]))
            }));
        }
        for h in calls {
            match h.join().unwrap() {
                Ok(_) => (),
                Err(s) => assert_eq!(s, "Cancelled"),
            }
        }
    });
    metrics["burstMs"] = (t.elapsed().as_secs_f64() * 1000.).into();
    e.visual_control(SemanticAction::Rebuild).unwrap();
    let mut concurrent = vec![];
    let start = Instant::now();
    while e.snapshot().unwrap().visual.state != "Ready" {
        assert!(start.elapsed() < Duration::from_secs(60));
        concurrent.push(e.search(&query).unwrap().ms);
        thread::sleep(Duration::from_millis(55));
    }
    metrics["duringP95Ms"] = percentile(concurrent, 95).into();
    e.visual_control(SemanticAction::Clear).unwrap();
    e.semantic_control(SemanticAction::Clear).unwrap();
    stage("cleared");
    e.interrupt().unwrap();
    println!("{metrics}");
}
