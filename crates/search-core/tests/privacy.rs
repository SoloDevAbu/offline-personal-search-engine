use search_core::{Action, Engine, Maintenance, PreviewRequest};
use std::{fs, path::PathBuf};
use storage::search::Query;

fn setup() -> (tempfile::TempDir, Engine, PathBuf, i64) {
    #[cfg(windows)]
    let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/confidential.txt"), "privateword").unwrap();
    fs::write(root.join("public.md"), "publicword").unwrap();
    let e = Engine::open(&dir.path().join("db")).unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    (dir, e, root, id)
}
fn query() -> Query {
    Query {
        text: "privateword".into(),
        ..Default::default()
    }
}
fn preview(id: i64, request: u64) -> PreviewRequest {
    PreviewRequest {
        id,
        request,
        location: None,
        matched: None,
        part: None,
        edge: 256,
    }
}

#[test]
fn independent_owners_and_global_rules_invalidate_all_surfaces() {
    let (_d, e, r, a) = setup();
    let b = e.add(&r.join("sub")).unwrap();
    e.drain(|_| {}).unwrap();
    let file = e.search(&query()).unwrap().rows[0].id;
    let cap = e.snapshot().unwrap().cap;
    assert!(e.location_rules(a, "path:../sub").is_err());
    e.location_rules(a, "folder:su?").unwrap();
    assert_eq!(
        e.authorized(file).unwrap(),
        r.join("sub/confidential.txt").canonicalize().unwrap()
    );
    assert!(e.preview(preview(file, 1)).is_ok());
    assert!(e.extensions().unwrap().contains(&"txt".into()));
    let revision = e.snapshot().unwrap().preview;
    e.configure("System", cap, "path:sub/confidential.txt")
        .unwrap();
    assert!(e.snapshot().unwrap().preview > revision);
    assert_eq!(e.snapshot().unwrap().total, 1);
    assert!(e.authorized(file).is_err());
    assert!(e.preview(preview(file, 2)).is_err());
    assert!(!e.extensions().unwrap().contains(&"txt".into()));
    assert!(e.search_request(1, &query()).unwrap().rows.is_empty());
    assert!(
        e.launcher_request(
            1,
            &Query {
                smart: true,
                ..query()
            }
        )
        .unwrap()
        .rows
        .is_empty()
    );
    e.control(b, Action::Rescan).unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().total, 1);
    e.configure("Dark", cap, "").unwrap();
    e.drain(|_| {}).unwrap();
    assert_eq!(e.search(&query()).unwrap().rows.len(), 1);
    fs::rename(&r, r.with_file_name("detached")).unwrap();
    e.location_rules(b, "file:conf*.txt").unwrap();
    assert!(e.search(&query()).unwrap().rows.is_empty());
    assert_eq!(e.snapshot().unwrap().total, 1);
}
#[test]
fn cleanup_survives_restart_and_denies_reads_until_committed() {
    let (d, e, r, a) = setup();
    let id = e.search(&query()).unwrap().rows[0].id;
    drop(e);
    let db = d.path().join("db");
    let c = rusqlite::Connection::open(db.join("foundation.sqlite")).unwrap();
    c.execute_batch(
        "BEGIN; UPDATE locations SET rules='ext:txt',generation=generation+1;
 INSERT INTO privacy_cleanup(location,kind) SELECT id,'filter' FROM locations;COMMIT",
    )
    .unwrap();
    drop(c);
    let e = Engine::open(&db).unwrap();
    assert!(e.snapshot().unwrap().interrupted);
    assert!(e.authorized(id).is_err());
    assert!(e.extensions().is_err());
    assert!(e.launcher_request(4, &query()).is_err());
    assert!(e.search_request(4, &query()).is_err());
    assert!(e.control(a, Action::Rescan).is_err());
    e.maintain(Maintenance::Recover).unwrap();
    assert_eq!(e.current_rules(a).unwrap(), "ext:txt");
    assert!(e.search(&query()).unwrap().rows.is_empty());
    assert_eq!(e.snapshot().unwrap().total, 1);
    assert_eq!(e.usage().unwrap().documents, 1);
    e.maintain(Maintenance::Check).unwrap();
    e.control(0, Action::Clear).unwrap();
    e.maintain(Maintenance::Reclaim).unwrap();
    assert_eq!(e.usage().unwrap().documents, 0);
    assert!(e.snapshot().unwrap().locations.is_empty());
    assert_eq!(
        fs::read_to_string(r.join("sub/confidential.txt")).unwrap(),
        "privateword"
    );
    assert_eq!(
        fs::read_to_string(r.join("public.md")).unwrap(),
        "publicword"
    );
}
#[test]
fn interrupted_scan_cannot_restore_newly_excluded_files() {
    let (_d, e, r, a) = setup();
    for i in 0..300 {
        fs::write(r.join(format!("private{i}.txt")), "privateword").unwrap();
    }
    e.control(a, Action::Rebuild).unwrap();
    let changed = std::cell::Cell::new(false);
    e.drain(|s| {
        if !changed.get() && s.locations[0].state == "Indexing" {
            changed.set(true);
            e.location_rules(a, "ext:txt").unwrap();
        }
    })
    .unwrap();
    assert!(changed.get());
    e.drain(|_| {}).unwrap();
    assert_eq!(e.snapshot().unwrap().total, 1);
    assert!(e.search(&query()).unwrap().rows.is_empty());
}

#[test]
fn appearance_and_rule_preview_never_mutate_consent() {
    let (_dir, e, _root, id) = setup();
    let before = e.snapshot().unwrap();
    e.set_theme("Light").unwrap();
    assert!(e.set_theme("invalid").is_err());
    assert_eq!(e.rule_impact(None, "ext:txt").unwrap(), (1, 2, false));
    assert_eq!(
        e.rule_impact(Some(id), "folder:sub").unwrap(),
        (1, 2, false)
    );
    assert!(e.rule_impact(None, "path:../outside").is_err());
    e.cancel_usage(4);
    assert!(e.measure_usage(4).is_err());
    assert!(e.measure_usage(5).is_ok());
    let after = e.snapshot().unwrap();
    assert_eq!(after.theme, "Light");
    assert_eq!(before.privacy, after.privacy);
    assert_eq!(before.cap, after.cap);
    assert_eq!(before.exclusions, after.exclusions);
    assert_eq!(before.total, after.total);
    assert_eq!(e.search_request(1, &query()).unwrap().rows.len(), 1);
}
