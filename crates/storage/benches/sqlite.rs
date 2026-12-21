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
}
