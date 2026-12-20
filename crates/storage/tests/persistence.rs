use storage::Database;
#[test]
fn migrate_query_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = Database::open(&path).unwrap();
    assert_eq!(db.version().unwrap(), 1);
    assert_eq!(db.probe("local").unwrap(), "local diagnostics");
    assert!(db.probe("absent").is_err());
    db.close().unwrap();
    let raw = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        raw.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
    raw.execute_batch("PRAGMA user_version=2").unwrap();
    drop(raw);
    assert!(Database::open(&path).is_err());
    dir.close().unwrap();
}
