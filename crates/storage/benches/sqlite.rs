use std::time::Instant;
fn main() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..25 {
        let path = dir.path().join(i.to_string());
        let start = Instant::now();
        let mut db = storage::Database::open(&path).unwrap();
        let init = start.elapsed();
        assert_eq!(db.probe("local").unwrap(), "local diagnostics");
        let start = Instant::now();
        for _ in 0..100 {
            assert_eq!(db.version().unwrap(), storage::VERSION)
        }
        println!(
            "sqlite {} {}",
            init.as_secs_f64() * 1000.,
            start.elapsed().as_secs_f64() * 10.
        );
        db.close().unwrap();
    }
    for i in 0..15 {
        let p = dir.path().join(format!("fresh-{i}"));
        let empty = dir.path().join(format!("empty-{i}"));
        std::fs::File::create(&empty).unwrap();
        if i % 2 == 0 {
            measure(&empty, "empty");
        }
        measure(&p, "fresh");
        measure(&p, "reopen");
        if i % 2 == 1 {
            measure(&empty, "empty");
        }
    }
}

// Separate from the original fresh-open gate: measure both bootstrap paths
// and a normal reopen. Closing the last connection includes WAL checkpointing.
fn measure(path: &std::path::Path, kind: &str) {
    let mut times = Vec::with_capacity(7);
    let mut last = Instant::now();
    let start = last;
    let db = storage::Database::open_observed(path, |_| {
        let now = Instant::now();
        times.push((now - last).as_secs_f64() * 1000.);
        last = now;
    })
    .unwrap();
    let total = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(db.version().unwrap(), storage::VERSION);
    let start = Instant::now();
    db.close().unwrap();
    let close = start.elapsed().as_secs_f64() * 1000.;
    let migrated = times.len() == 7;
    assert!(migrated || times.len() == 4);
    if kind != "fresh" {
        assert_eq!(kind == "empty", migrated);
    }
    print!("sqliteStage {kind}");
    for ms in times {
        print!(" {ms}");
    }
    if !migrated {
        print!(" NA NA NA");
    }
    println!(" {total} {close}");
}
