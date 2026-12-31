//! Runs only against a disposable copy of the existing seeded tier.
use super::*;
use search_core::Maintenance;

fn measure<T>(name: &str, task: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = task();
    println!("{name}Ms {}", start.elapsed().as_secs_f64() * 1000.);
    result
}

pub(super) fn run(dir: &Path, size: usize) {
    let db = Database::open(&dir.join("foundation.sqlite")).unwrap();
    // A second owner shares a bounded prefix of the existing library.
    db.connection()
        .execute_batch(
            "BEGIN;
      INSERT INTO locations(root,anchor,state) VALUES(x'61006200', 'synthetic','Completed');
      INSERT INTO links SELECT 2,id FROM files ORDER BY id LIMIT 10000;
      COMMIT;",
        )
        .unwrap();
    db.close().unwrap();
    let e = Engine::open(dir).unwrap();
    let usage = measure("report", || e.usage().unwrap());
    println!("logicalBytes {}", usage.bytes.logical);
    measure("revoke", || e.control(2, Action::Remove).unwrap());
    assert_eq!(e.snapshot().unwrap().total as usize, size);
    measure("exclude", || e.location_rules(1, "folder:group-0").unwrap());
    assert_eq!(e.snapshot().unwrap().total as usize, size - 100);
    if size <= 10000 {
        measure("integrity", || e.maintain(Maintenance::Check).unwrap());
        measure("clear", || e.control(0, Action::Clear).unwrap());
        assert_eq!(e.snapshot().unwrap().total, 0);
        measure("compact", || e.maintain(Maintenance::Reclaim).unwrap());
    }
}
