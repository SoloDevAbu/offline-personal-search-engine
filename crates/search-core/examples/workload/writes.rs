//! Separate physical database for write amplification. No synthetic vector
//! data, no production checkpoint override. Reopen between passes so WAL size
//! reflects the current operation rather than a previously retained file.
use std::{path::Path, time::Instant};
use storage::{Database, Entry};

pub fn run() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("batch.sqlite");
    for (stage, stamp, version) in [
        ("initial", 1, "original"),
        ("touch", 2, "original"),
        ("edited", 3, "replacement"),
    ] {
        pass(&file, stage, stamp, version);
    }
}

fn pass(file: &Path, stage: &str, stamp: i64, version: &str) {
    let mut db = Database::open(file).unwrap();
    let body = format!("{} {}", version, "shared phrase repeated here ".repeat(64));
    let started = Instant::now();
    for base in (0..512).step_by(128) {
        let tx = db.transaction().unwrap();
        for i in base..base + 128 {
            let entry = Entry {
                path: format!("/fixture/a/b/c/d/e/f/g/h/document-{i}.txt").into(),
                category: "document",
                status: "Indexed".into(),
                identity: i.to_string(),
                stamp: stamp * 1_000_000_000,
                size: body.len() as i64,
                created: None,
                text: Some(body.clone()),
                image: None,
            };
            assert_eq!(storage::save(&tx, &entry).unwrap(), i + 1);
        }
        tx.commit().unwrap();
    }
    println!("{stage}Ms {}", started.elapsed().as_secs_f64() * 1e3);
    println!(
        "{stage}WalBytes {}",
        std::fs::metadata(file.with_extension("sqlite-wal"))
            .unwrap()
            .len()
    );
    let count = |s| {
        db.connection()
            .query_row("SELECT count(*) FROM docs WHERE docs MATCH ?", [s], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
    };
    assert_eq!(count(version), 512);
    if stamp == 3 {
        assert_eq!(count("original"), 0);
    }
    db.close().unwrap();
}
