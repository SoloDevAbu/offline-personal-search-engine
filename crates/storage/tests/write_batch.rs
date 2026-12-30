use storage::{Database, Entry, save, search::Query};

#[test]
fn metadata_edits_keep_postings_and_wal_readers_observe_whole_replacements() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let mut db = Database::open(&path).unwrap();
    let reader = Database::reader(&path).unwrap();
    let mut e = Entry {
        path: "batch/one.pdf".into(),
        identity: "original".into(),
        category: "document",
        image: None,
        size: 200,
        stamp: 1000000000,
        created: None,
        status: "Indexed".into(),
        text: Some("mountains and glaciers".into()),
    };
    let hits = |text: &str| {
        reader
            .search(&Query {
                text: format!("content:{text}"),
                ..Default::default()
            })
            .unwrap()
            .rows
    };
    let tx = db.transaction().unwrap();
    let id = save(&tx, &e).unwrap();
    assert!(hits("mountains").is_empty());
    tx.commit().unwrap();
    let segments = || {
        reader
            .connection()
            .query_row(
                "SELECT group_concat(hex(block),'') FROM docs_data",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
    };
    let original = segments();
    e.stamp += 1000000000;
    let tx = db.transaction().unwrap();
    assert_eq!(save(&tx, &e).unwrap(), id);
    tx.commit().unwrap();
    assert_eq!(segments(), original);
    assert_eq!(hits("mountains")[0].modified, 2);

    e.text = Some("rivers and valleys".into());
    e.identity = "atomic replacement".into();
    let tx = db.transaction().unwrap();
    assert_eq!(save(&tx, &e).unwrap(), id);
    assert!(hits("rivers").is_empty());
    tx.rollback().unwrap();
    assert_eq!(hits("mountains")[0].id, id);
    let tx = db.transaction().unwrap();
    assert_eq!(save(&tx, &e).unwrap(), id);
    tx.commit().unwrap();
    assert!(hits("mountains").is_empty());
    assert_eq!(hits("rivers")[0].id, id);
    e.text = None;
    e.status = "Protected".into();
    let tx = db.transaction().unwrap();
    assert_eq!(save(&tx, &e).unwrap(), id);
    tx.commit().unwrap();
    assert!(hits("rivers").is_empty());
    db.connection()
        .execute("INSERT INTO docs(docs) VALUES('integrity-check')", [])
        .unwrap();
}
