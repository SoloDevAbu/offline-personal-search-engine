use rusqlite::{Connection, ErrorCode};
use storage::{
    Database, Entry,
    maintenance::{check, reclaim, usage},
    save,
    search::Query,
};

fn populate(db: &mut Database) {
    let tx = db.transaction().unwrap();
    for id in 1..=400 {
        let e = Entry {
            path: format!("a/report-{id}.txt").into(),
            category: "document",
            size: 1024,
            created: None,
            stamp: 1000,
            identity: id.to_string(),
            text: Some("synthetic document ".repeat(96)),
            status: "Indexed".into(),
            image: None,
        };
        assert_eq!(save(&tx, &e).unwrap(), id);
    }
    tx.commit().unwrap();
}

#[test]
fn page_groups_are_disjoint_and_reclaim_preserves_results() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("søurce.sqlite");
    let untouched = tmp.path().join("sample.txt");
    std::fs::write(&untouched, b"original").unwrap();
    let mut writer = Database::open(&path).unwrap();
    populate(&mut writer);
    let reader = Database::reader(&path).unwrap();
    let db = writer.connection();
    db.execute_batch("DELETE FROM files WHERE id < 400")
        .unwrap();
    check(db).unwrap();
    let b = usage(reader.connection(), &path).unwrap();
    assert_eq!(b.total, b.database + b.shm + b.wal + b.journal);
    assert_eq!(b.database, std::fs::metadata(&path).unwrap().len());
    assert_eq!(
        b.wal,
        std::fs::metadata(tmp.path().join("søurce.sqlite-wal"))
            .unwrap()
            .len()
    );
    assert!(b.ocr > 0 && b.semantic > 0 && b.visual > 0 && b.images > 0);
    assert!(b.metadata > 0 && b.names > 0 && b.documents > 0 && b.reusable > 0);
    assert_eq!(
        b.logical,
        b.metadata
            + b.names
            + b.documents
            + b.images
            + b.ocr
            + b.semantic
            + b.visual
            + b.other
            + b.reusable
    );
    reclaim(db, &path).unwrap();
    let after = usage(reader.connection(), &path).unwrap();
    assert!(after.logical < b.logical);
    assert_eq!(after.reusable, 0);
    assert_eq!(after.wal, 0);
    assert_eq!(after.database, after.logical);
    check(db).unwrap();
    let hits = reader
        .search(&Query {
            text: "content:synthetic name:report".into(),
            ..Default::default()
        })
        .unwrap()
        .rows;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, 400);
    assert_eq!(std::fs::read(untouched).unwrap(), b"original");
}

fn count(c: &Connection) -> i64 {
    c.query_row(
        "SELECT count(*) FROM docs WHERE docs MATCH 'document'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn live_reader_and_interrupted_vacuum_leave_consistent_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("db");
    let mut writer = Database::open(&path).unwrap();
    populate(&mut writer);
    let reader = Database::reader(&path).unwrap();
    let hold = reader.connection().unchecked_transaction().unwrap();
    assert_eq!(count(&hold), 400);
    let db = writer.connection();
    db.execute("DELETE FROM files WHERE id=1", []).unwrap();
    db.busy_timeout(std::time::Duration::ZERO).unwrap();
    assert_eq!(
        reclaim(db, &path).unwrap_err().sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy)
    );
    assert_eq!(count(&hold), 400);
    hold.rollback().unwrap();
    db.progress_handler(2000, Some(|| true));
    let err = reclaim(db, &path).unwrap_err();
    db.progress_handler(0, None::<fn() -> bool>);
    assert_eq!(
        err.sqlite_error_code(),
        Some(ErrorCode::OperationInterrupted)
    );
    drop(reader);
    drop(writer);
    let writer = Database::open(&path).unwrap();
    check(writer.connection()).unwrap();
    assert_eq!(count(writer.connection()), 399);
    reclaim(writer.connection(), &path).unwrap();
    assert_eq!(count(writer.connection()), 399);
}

#[test]
fn missing_external_postings_fail_integrity_check() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("db");
    let mut writer = Database::open(&path).unwrap();
    populate(&mut writer);
    let db = writer.connection();
    check(db).unwrap();
    db.execute("INSERT INTO names(names,rowid,name,parent) SELECT 'delete',id,name,parent FROM files WHERE id=1",[]).unwrap();
    assert_eq!(
        check(db).unwrap_err().sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt)
    );
    assert!(db.is_autocommit());
}
