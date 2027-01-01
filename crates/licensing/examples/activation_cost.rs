//! Local release microbenchmark, synthetic fixture only. No timers in the desktop app.
use licensing::{Store, Trust};
use std::{hint::black_box, time::Instant};

fn measure<T>(count: usize, mut operation: impl FnMut() -> T) -> serde_json::Value {
    let mut samples = Vec::with_capacity(count);
    for _ in 0..count {
        let start = Instant::now();
        black_box(operation());
        samples.push(start.elapsed().as_secs_f64() * 1e6);
    }
    let first = samples[0];
    samples.sort_by(f64::total_cmp);
    serde_json::json!({"samples":count,"firstUs":first,"p50Us":samples[count/2],"p95Us":samples[count*95/100]})
}
fn main() {
    let dir = tempfile::tempdir().unwrap();
    let trust = Trust::development();
    let store = Store::new(dir.path(), trust);
    let code = include_str!("../fixtures/bundle.txt");
    let empty = measure(200, || store.load().unwrap());
    let verify = measure(1000, || trust.verify(black_box(code)).unwrap());
    let install = measure(100, || store.install(code).unwrap());
    let reopen = measure(1000, || store.load().unwrap().unwrap());
    println!(
        "{}",
        serde_json::json!({"missing":empty,"verify":verify,"install":install,"reopen":reopen})
    );
}
