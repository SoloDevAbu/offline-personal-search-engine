use storage::Database;

const V2: &str = concat!(
    include_str!("settings_v2.sql"),
    include_str!("../src/schema.sql")
);
const V3: &str = concat!(
    include_str!("../src/upgrade_live.sql"),
    include_str!("../src/live.sql")
);
const V4: &str = concat!(
    include_str!("../src/upgrade_images.sql"),
    include_str!("../src/images.sql")
);

#[test]
fn new_and_upgraded_schemas_are_equivalent() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("existing.sqlite");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(V2)
        .unwrap();
    let upgraded = Database::open(&path).unwrap();
    let fresh = Database::open(&tmp.path().join("fresh.sqlite")).unwrap();
    let schema = |db: &Database| {
        let mut stmt = db.connection().prepare(
            "SELECT type,name,replace(replace(sql,' ',''),char(10),'') FROM sqlite_schema ORDER BY type,name"
        ).unwrap();
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    };
    assert_eq!(schema(&fresh), schema(&upgraded));
    for db in [fresh, upgraded] {
        assert!(
            db.connection()
                .query_row(
                    "SELECT theme='System' AND cap=262144 AND images=1 AND total=0 FROM settings",
                    [],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap()
        );
    }
}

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
    raw.pragma_update(None, "user_version", storage::VERSION + 1)
        .unwrap();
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
    raw.execute_batch(V2).unwrap();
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

#[test]
fn migrate_three_preserves_privacy_ownership_and_documents() {
    let t = tempfile::tempdir().unwrap();
    let file = t.path().join("schema3.sqlite");
    let old = rusqlite::Connection::open(&file).unwrap();
    old.execute_batch(V2).unwrap();
    old.execute_batch(V3).unwrap();
    old.execute_batch(
        "UPDATE settings SET theme='Dark',cap=0;
 INSERT INTO locations(root,anchor,live) VALUES(x'02','drive',2);
 INSERT INTO files(path,name,parent,ext,category,size,modified,stamp,identity,indexed,status)
 VALUES(x'61','book.pdf','test','pdf','document',4,1,1,'abc',1,'Indexed');
 INSERT INTO links VALUES(1,1);
 INSERT INTO docs(rowid,body) VALUES(1,'preserved');",
    )
    .unwrap();
    drop(old);
    let db = Database::open(&file).unwrap();
    assert_eq!(db.version().unwrap(), storage::VERSION);
    assert!(db.connection().query_row("SELECT images=0 AND theme='Dark' AND live=2 AND total=1 FROM settings,locations,links WHERE links.file=1",[],|r|r.get::<_,bool>(0)).unwrap());
    assert_eq!(
        db.search(&storage::search::Query {
            text: "content:preserved".into(),
            ..Default::default()
        })
        .unwrap()
        .rows
        .len(),
        1
    );
}

#[test]
fn schema_four_keeps_palettes_and_has_no_ocr_consent() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("v4.sqlite");
    let raw = rusqlite::Connection::open(&path).unwrap();
    for sql in [V2, V3, V4] {
        raw.execute_batch(sql).unwrap();
    }
    raw.execute_batch(
        "INSERT INTO locations(root,anchor) VALUES(x'01','drive');
      INSERT INTO files(path,name,parent,ext,category,size,modified,stamp,identity,indexed,status)
      VALUES(x'61','icon.png','test','png','image',4,1,1,'abc',1,'Indexed');
      INSERT INTO links VALUES(1,1);
      INSERT INTO images(file,format,width,height,rotation) VALUES(1,'PNG',4,4,0);
      INSERT INTO swatches VALUES(1,0,255,10000,0,0,0);",
    )
    .unwrap();
    drop(raw);
    let db = Database::open(&path).unwrap();
    assert!(db.connection().query_row("SELECT rgb=255 AND enabled=0 AND cursor IS NULL AND pending=0 AND NOT EXISTS(SELECT 1 FROM ocr_roots) FROM ocr_config,swatches",[],|r|r.get::<_,bool>(0)).unwrap());
}

#[test]
fn v7_grants_and_literal_exclusions_survive_privacy_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let c = rusqlite::Connection::open(&path).unwrap();
    for step in [
        V2,
        V3,
        V4,
        include_str!("../src/ocr.sql"),
        include_str!("../src/semantic.sql"),
        include_str!("../src/vision.sql"),
    ] {
        c.execute_batch(step).unwrap();
    }
    c.execute_batch(
        "UPDATE settings SET exclusions='ext:txt',theme='Dark';
 INSERT INTO locations(root,anchor,live) VALUES(x'6100','test',2);
 UPDATE ocr_config SET enabled=1,state='Paused';
 INSERT INTO ocr_roots VALUES(1);
 INSERT INTO sem_roots VALUES(1);
 INSERT INTO visual_roots VALUES(1);",
    )
    .unwrap();
    drop(c);
    let db = Database::open(&path).unwrap();
    assert!(db.connection().query_row("SELECT live=2 AND rules='' AND exclusions='ext:txt' AND patterns=0 AND theme='Dark' AND o.enabled AND o.state='Paused' FROM locations l JOIN ocr_roots r ON r.location=l.id JOIN sem_roots USING(location) JOIN visual_roots USING(location),settings,ocr_config o",[],|r|r.get::<_,bool>(0)).unwrap());
}
