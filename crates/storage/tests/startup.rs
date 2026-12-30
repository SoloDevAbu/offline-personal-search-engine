use std::{process::Command, sync::Barrier};
use storage::{Database, VERSION};

#[test]
fn published_database_and_fallback_have_the_same_safety_settings() {
    let dir = tempfile::tempdir().unwrap();
    let settings = |name: &str, existing: bool| {
        let path = dir.path().join(name);
        if existing {
            std::fs::File::create(&path).unwrap();
        }
        let mut migrated = false;
        let db = Database::open_observed(&path, |phase| {
            if phase == "schema" {
                migrated = true;
            }
        })
        .unwrap();
        assert_eq!(existing, migrated);
        assert_eq!(db.version().unwrap(), VERSION);
        let read = |sql| {
            db.connection()
                .query_row(sql, [], |r| r.get::<_, String>(0))
                .unwrap()
        };
        assert_eq!(read("PRAGMA integrity_check"), "ok");
        assert_eq!(read("PRAGMA journal_mode"), "wal");
        assert_eq!(
            read("SELECT printf('%s/%d/%d/%d', theme,cap,total,images) FROM settings"),
            "System/262144/0/1"
        );
        let checks = |sql| {
            db.connection()
                .query_row(sql, [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(checks("PRAGMA foreign_keys"), 1);
        assert_eq!(checks("PRAGMA cache_size"), -8192);
        assert_eq!(
            checks(
                "SELECT (SELECT count(*) FROM locations)+(SELECT count(*) FROM files)+(SELECT count(*) FROM docs)+(SELECT count(*) FROM recognized)+(SELECT count(*) FROM sem_jobs)+(SELECT count(*) FROM visual_jobs)"
            ),
            0
        );
        #[cfg(unix)]
        if !existing {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o077,
                0
            );
        }
        let sql = |query: &str| {
            db.connection()
                .prepare(query)
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        let definitions =
            sql("SELECT printf('%s:%s:%s', type, name, sql) FROM sqlite_schema ORDER BY type,name");
        // Compare all persistent default data, including FTS shadow tables,
        // byte for byte after SQLite quoting. No generated path or user rows.
        let mut dump = Vec::new();
        for table in sql("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name") {
            let columns = sql(&format!(
                "SELECT 'quote(' || name || ')' FROM pragma_table_info('{table}')"
            ))
            .join(" || ',' || ");
            let mut rows = sql(&format!("SELECT {columns} FROM {table}"));
            rows.sort();
            dump.push((table, rows));
        }
        (checks("PRAGMA synchronous"), definitions, dump)
    };
    let before = settings("fallback", true);
    assert!(before.0 >= 2);
    assert_eq!(before, settings("starter", false));
}

#[test]
fn concurrent_first_opens_never_replace_committed_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.sqlite");
    let ready = Barrier::new(4);
    std::thread::scope(|scope| {
        for n in 1..=4 {
            let path = &path;
            let ready = &ready;
            scope.spawn(move || {
                ready.wait();
                let db = Database::open(path).unwrap();
                db.connection()
                    .execute(
                        "INSERT INTO locations(root,anchor) VALUES(?, 'synthetic')",
                        [vec![n as u8]],
                    )
                    .unwrap();
            });
        }
    });
    let db = Database::open(&path).unwrap();
    assert_eq!(
        db.connection()
            .query_row("SELECT count(*) FROM locations", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        4
    );
}

#[test]
fn abrupt_exit_recovery() {
    // Exit a separate process, skipping SQLite close and Rust destructors.
    if let (Some(dir), Ok(stop)) = (
        std::env::var_os("STORAGE_CRASH_FIXTURE_DIR"),
        std::env::var("STORAGE_CRASH_FIXTURE_STAGE"),
    ) {
        let path = std::path::PathBuf::from(dir).join("abrupt.sqlite");
        let _ = Database::open_observed(&path, |stage| {
            if stage == stop {
                std::process::exit(73);
            }
        });
        panic!("missing interruption point");
    }
    for stop in ["seed", "schema", "commit"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abrupt.sqlite");
        if stop != "seed" {
            std::fs::File::create(&path).unwrap();
        }
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "abrupt_exit_recovery"])
            .env("STORAGE_CRASH_FIXTURE_DIR", dir.path())
            .env("STORAGE_CRASH_FIXTURE_STAGE", stop)
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(73));
        let raw = rusqlite::Connection::open(&path).unwrap();
        assert_eq!(
            raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            if stop == "schema" { 0 } else { VERSION }
        );
        drop(raw);
        let mut db = Database::open(&path).unwrap();
        assert_eq!(db.version().unwrap(), VERSION);
        assert_eq!(db.probe("local").unwrap(), "local diagnostics");
    }
}
