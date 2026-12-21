use storage::Database;
#[test]
fn migrate_query_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = Database::open(&path).unwrap();
    assert_eq!(db.version().unwrap(), storage::VERSION);
    assert_eq!(db.probe("local").unwrap(), "local diagnostics");
    assert!(db.probe("absent").is_err());
    db.close().unwrap();
    let raw = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        storage::VERSION
    );
    assert_eq!(
        raw.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
    raw.execute_batch("PRAGMA user_version=4").unwrap();
    drop(raw);
    assert!(Database::open(&path).is_err());
    dir.close().unwrap();
}
#[test]
fn upgrade_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("db");
    let raw = rusqlite::Connection::open(&p).unwrap();
    raw.execute_batch("pragma user_version=1; create table files(dummy)")
        .unwrap();
    assert!(Database::open(&p).is_err());
    assert_eq!(
        raw.query_row("pragma user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(raw.prepare("select * from settings").is_err());
    raw.execute_batch("drop table files").unwrap();
    drop(raw);
    assert_eq!(
        Database::open(&p).unwrap().version().unwrap(),
        storage::VERSION
    );
}

#[test]
fn existing_folders_stay_manual_after_upgrade() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("existing.sqlite");
    let raw = rusqlite::Connection::open(&file).unwrap();
    raw.execute_batch(include_str!("../src/schema.sql"))
        .unwrap();
    raw.execute_batch("INSERT INTO locations(root,anchor) VALUES(x'01','existing')")
        .unwrap();
    drop(raw);
    let db = Database::open(&file).unwrap();
    assert!(
        db.connection()
            .query_row(
                "SELECT live=0 AND last_sync IS NULL FROM locations",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap()
    );
}
