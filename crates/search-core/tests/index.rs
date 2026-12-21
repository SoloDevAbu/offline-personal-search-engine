use search_core::{Action::*, Engine};
use std::{fs, path::Path};
use storage::search::{Hit, Query};
fn fixture() -> tempfile::TempDir {
    // Avoid the AppData exclusion on Windows without changing the real scanner.
    #[cfg(windows)]
    return tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    tempfile::tempdir().unwrap()
}

fn hits(e: &Engine, s: &str) -> Vec<Hit> {
    e.search(&Query {
        text: s.into(),
        ..Default::default()
    })
    .unwrap()
    .rows
}
fn scan(e: &Engine) {
    e.drain(|_| {}).unwrap()
}
fn setup(dir: &Path) -> (Engine, std::path::PathBuf, i64) {
    let root = dir.join("work");
    fs::create_dir_all(root.join("team")).unwrap();
    let e = Engine::open(&dir.join("data")).unwrap();
    let id = e.add(&root).unwrap();
    (e, root, id)
}
#[test]
fn lifecycle() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    let p = r.join("team/Résumé.txt");
    fs::write(&p, "hello distributed systems").unwrap();
    fs::write(r.join("Slides.pdf"), "not searchable").unwrap();
    scan(&e);
    assert_eq!(hits(&e, "rés").len(), 1);
    assert_eq!(hits(&e, "team").len(), 1);
    assert_eq!(hits(&e, "searchable").len(), 0);
    let h = hits(
        &e,
        "ext:txt type:document modified:today size:<1KB \"distributed systems\"",
    );
    assert_eq!(h.len(), 1);
    assert!(h[0].snippet.as_ref().unwrap().contains("systems"));
    assert_eq!(e.authorized(h[0].id).unwrap(), p.canonicalize().unwrap());
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert_eq!(e.snapshot().unwrap().locations[0].changed, 0);
    fs::write(&p, "replacement").unwrap();
    fs::write(r.join("new.md"), "another").unwrap();
    assert!(e.authorized(h[0].id).is_err());
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert!(hits(&e, "distributed").is_empty());
    assert_eq!(hits(&e, "replacement").len(), 1);
    assert_eq!(hits(&e, "").len(), 3);
    fs::remove_file(r.join("new.md")).unwrap();
    e.control(id, Rescan).unwrap();
    e.drain(|s| {
        if s.locations[0].state == "Indexing" {
            e.control(id, Pause).unwrap()
        }
    })
    .unwrap();
    assert_eq!(hits(&e, "").len(), 3);
    e.control(id, Resume).unwrap();
    scan(&e);
    assert_eq!(hits(&e, "").len(), 2);
    e.control(id, Rebuild).unwrap();
    e.drain(|s| {
        if s.locations[0].state == "Indexing" {
            e.control(id, Cancel).unwrap()
        }
    })
    .unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Cancelled");
    e.control(id, Rescan).unwrap();
    drop(e);
    let e = Engine::open(&t.path().join("data")).unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Interrupted");
    assert_eq!(hits(&e, "replacement").len(), 1);
    let sub = e.add(&r.join("team")).unwrap();
    scan(&e);
    assert_eq!(hits(&e, "replacement").len(), 1);
    e.control(id, Remove).unwrap();
    assert_eq!(hits(&e, "").len(), 1);
    e.control(sub, Disable).unwrap();
    assert!(hits(&e, "").is_empty());
    assert!(e.authorized(h[0].id).is_err());
    e.control(sub, Enable).unwrap();
    scan(&e);
    assert_eq!(hits(&e, "").len(), 1);
    e.control(0, Clear).unwrap();
    assert!(hits(&e, "").is_empty());
    assert!(p.exists());
}
#[test]
fn skipped_and_unavailable() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    fs::create_dir(r.join(".git")).unwrap();
    fs::write(r.join(".git/private.txt"), "private").unwrap();
    for (n, b) in [
        ("a.txt", b"ok\0".as_slice()),
        ("b.txt", &[255]),
        ("c.txt", b"abcdefghijkl"),
    ] {
        fs::write(r.join(n), b).unwrap()
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&r, r.join("loop")).unwrap();
        symlink(r.join("absent"), r.join("bad")).unwrap();
    }
    e.configure("Dark", 6, "").unwrap();
    scan(&e);
    let rows = hits(&e, "");
    assert_eq!(rows.len(), 3);
    for kind in ["Truncated", "Invalid encoding", "Binary"] {
        assert!(rows.iter().any(|h| h.status == kind))
    }
    e.configure("System", 128, "b.txt").unwrap();
    scan(&e);
    assert_eq!(hits(&e, "").len(), 2);
    fs::rename(&r, t.path().join("gone")).unwrap();
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Unavailable");
    assert_eq!(hits(&e, "").len(), 2);
}
#[test]
fn ranking_and_pages() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    for n in [
        "report",
        "report.pdf",
        "weekly-report.pdf",
        "myreport.pdf",
        "other.txt",
        "team/report.pdf",
    ] {
        fs::write(r.join(n), "report").unwrap()
    }
    for i in 0..100 {
        fs::write(r.join(format!("a{i}.txt")), "other").unwrap()
    }
    scan(&e);
    let rows = hits(&e, "report");
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0].name, "report");
    assert_eq!(rows[3].name, "weekly-report.pdf");
    assert_eq!(rows[5].name, "other.txt");
    assert_eq!(hits(&e, "re").len(), 3);
    assert_eq!(hits(&e, "eport").len(), 5);
    assert_eq!(hits(&e, "team report").len(), 1);
    assert!(hits(&e, "***").is_empty());
    assert!(
        e.search(&Query {
            text: "size:abc".into(),
            ..Default::default()
        })
        .is_err()
    );
    let page = e.search(&Query::default()).unwrap();
    assert!(page.more);
    let next = e
        .search(&Query {
            offset: 60,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(next.rows.len(), 46);
    assert!(
        !next
            .rows
            .iter()
            .any(|h| page.rows.iter().any(|p| p.id == h.id))
    );
    e.control(id, Rescan).unwrap();
    e.drain(|s| {
        if s.locations.first().is_some_and(|l| l.state == "Indexing") {
            e.control(id, Remove).unwrap()
        }
    })
    .unwrap();
    assert!(hits(&e, "").is_empty())
}

#[cfg(unix)]
#[test]
fn raw_names_symlink_escape_and_partial_walk() {
    use std::os::unix::{
        ffi::OsStringExt,
        fs::{PermissionsExt, symlink},
    };
    let tmp = fixture();
    let (e, r, id) = setup(tmp.path());
    let p = r.join("team/a.txt");
    fs::write(&p, "known").unwrap();
    // APFS requires valid UTF-8 directory entries.
    #[cfg(target_os = "macos")]
    for raw in [b'x', b'y'] {
        fs::write(r.join(std::ffi::OsString::from_vec(vec![raw])), b"").unwrap()
    }
    #[cfg(not(target_os = "macos"))]
    for raw in [254u8, 255] {
        fs::write(r.join(std::ffi::OsString::from_vec(vec![raw])), b"").unwrap()
    }
    scan(&e);
    assert_eq!(hits(&e, "").len(), 3);
    let f = hits(&e, "known")[0].id;
    fs::set_permissions(r.join("team"), fs::Permissions::from_mode(0o0)).unwrap();
    if fs::read_dir(r.join("team")).is_err() {
        e.control(id, Rescan).unwrap();
        scan(&e);
        assert_eq!(hits(&e, "known").len(), 1);
        assert_eq!(
            e.snapshot().unwrap().locations[0].state,
            "Completed with errors"
        );
    }
    fs::set_permissions(r.join("team"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::remove_file(&p).unwrap();
    symlink(tmp.path().join("data/foundation.sqlite"), &p).unwrap();
    assert!(e.authorized(f).is_err());
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert!(hits(&e, "known").is_empty());
}
#[test]
fn concurrent_commits_and_interruption() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    let e = std::sync::Arc::new(e);
    for n in 0..450 {
        fs::write(r.join(format!("unit{n}.txt")), b"test").unwrap()
    }
    let reader = e.clone();
    let thread = std::thread::spawn(move || {
        for _ in 0..20 {
            assert!(hits(&reader, "test").len() <= 60)
        }
    });
    scan(&e);
    thread.join().unwrap();
    assert_eq!(e.snapshot().unwrap().total, 450);
    e.control(id, Rebuild).unwrap();
    e.drain(|s| {
        if s.locations[0].state == "Indexing" {
            e.interrupt().unwrap()
        }
    })
    .unwrap();
    assert_eq!(e.snapshot().unwrap().total, 450);
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Interrupted");
}
#[test]
fn replaced_root_does_not_reconcile() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    fs::write(r.join("test.txt"), "sample").unwrap();
    scan(&e);
    fs::rename(&r, t.path().join("old")).unwrap();
    fs::create_dir(&r).unwrap();
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Unavailable");
    assert_eq!(hits(&e, "sample").len(), 1);
}

#[cfg(windows)]
#[test]
fn junction_cannot_import_a_sibling_tree() {
    let t = fixture();
    let (e, root, _) = setup(t.path());
    fs::create_dir(t.path().join("outside")).unwrap();
    fs::write(t.path().join("outside/private.txt"), "outside").unwrap();
    let status = std::process::Command::new("cmd.exe")
        .current_dir(&root)
        .args(["/d", "/c", "mklink", "/J", "junction", r"..\outside"])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(root.join("junction/private.txt").exists());
    assert!(e.add(&root.join("junction")).is_err());
    scan(&e);
    assert!(hits(&e, "").is_empty());
    fs::remove_dir(root.join("junction")).unwrap();
    assert!(t.path().join("outside/private.txt").exists());
}

#[test]
fn bounded_decoding_and_settings_survive_restart() {
    let t = fixture();
    let (e, r, _) = setup(t.path());
    let utf16: Vec<_> = "\u{feff}café"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(r.join("notes.txt"), utf16).unwrap();
    fs::write(r.join("source.rs"), "sample abcé").unwrap();
    fs::write(r.join("omitted.json"), "omitneedle").unwrap();
    e.configure("Light", 11, "OMITTED.json").unwrap();
    scan(&e);
    drop(e);
    let e = Engine::open(&t.path().join("data")).unwrap();
    let s = e.snapshot().unwrap();
    assert_eq!(
        (s.theme.as_str(), s.cap, s.exclusions.as_str()),
        ("Light", 11, "omitted.json")
    );
    assert_eq!(s.total, 2);
    assert_eq!(hits(&e, "café")[0].status, "Indexed");
    assert_eq!(hits(&e, "sample")[0].status, "Truncated");
    assert!(hits(&e, "omitneedle").is_empty());
    e.configure("Light", 0, "omitted.json").unwrap();
    scan(&e);
    assert!(hits(&e, "sample").is_empty());
    assert_eq!(hits(&e, "source")[0].status, "Metadata only");
}

#[test]
fn ordered_pages_match_general_query_after_commits() {
    let tmp = fixture();
    let (e, root, id) = setup(tmp.path());
    for i in 0..750 {
        let name = if i % 2 == 0 { "combine" } else { "sample" };
        let text = if i % 2 == 0 {
            "testneedle"
        } else {
            "testneedle combine"
        };
        fs::write(root.join(format!("{name}{i}.txt")), text).unwrap();
    }
    scan(&e);
    let compare = |text: &str, sort: &str, offset: u32| {
        let fetch = |text: String| {
            let page = e
                .search(&Query {
                    text,
                    sort: sort.into(),
                    offset,
                    ..Default::default()
                })
                .unwrap();
            (
                page.more,
                page.rows.into_iter().map(|h| h.id).collect::<Vec<_>>(),
            )
        };
        // A redundant filter deliberately exercises the general plan.
        let fast = fetch(text.into());
        assert_eq!(fast, fetch(format!("{text} size:>0")));
        fast.1
    };
    for sort in ["recent", "size", "oldest", "relevance"] {
        let first = compare("testneedle combine", sort, 0);
        assert_eq!(first.len(), 60);
        assert!(
            compare("testneedle combine", sort, 60)
                .iter()
                .all(|i| !first.contains(i))
        );
    }
    let old = compare("testneedle", "relevance", 600);
    fs::write(root.join("later.txt"), "testneedle").unwrap();
    e.control(id, Rescan).unwrap();
    scan(&e);
    let new = compare("testneedle", "relevance", 600);
    assert_eq!(old[..59], new[1..]);
    assert_eq!(compare("testneedle", "relevance", 720).len(), 31);
    assert!(compare("testneedle absentword", "recent", 0).is_empty());
    fs::write(root.join("testneedle.txt"), "combine").unwrap();
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert_eq!(hits(&e, "testneedle combine")[0].name, "testneedle.txt");
}

#[test]
fn cancellation_is_ordered_even_when_ipc_is_reversed() {
    let t = fixture();
    let (e, _, _) = setup(t.path());
    let q = Query::default();
    e.cancel_request(10);
    assert!(e.search_request(10, &q).is_err());
    e.search_request(12, &q).unwrap();
    e.cancel_request(11);
    assert!(e.search_request(11, &q).is_err());
    e.search_request(13, &q).unwrap();
    assert!(e.search_request(13, &q).is_err());
    e.cancel_request(13);
    e.search_request(14, &q).unwrap();
}

#[test]
fn long_documents_show_early_and_late_matches() {
    let t = fixture();
    let (e, r, _) = setup(t.path());
    fs::write(r.join("early.txt"), "sample Notes ".repeat(512)).unwrap();
    fs::write(r.join("late.txt"), "footnotes ".repeat(512) + "notes end").unwrap();
    scan(&e);
    let rows = hits(&e, "notes");
    assert_eq!(rows.len(), 2);
    for row in rows {
        let s = row.snippet.unwrap();
        assert!(s.chars().count() <= 300);
        if row.name == "early.txt" {
            assert!(s.starts_with("sample Notes "));
        } else {
            assert!(s.ends_with("notes end"));
        }
    }
}

#[test]
fn reconnect_and_repeated_controls_preserve_originals() {
    let t = fixture();
    let (e, root, id) = setup(t.path());
    let mut dir = root.clone();
    for i in 0..9 {
        dir = dir.join(format!("日本語-notes-{i:02}-archive"));
    }
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("draft.txt");
    fs::write(&file, "original").unwrap();
    for _ in 0..4 {
        e.drain(|s| {
            if s.locations[0].state == "Indexing" {
                e.control(id, Pause).unwrap();
            }
        })
        .unwrap();
        assert_eq!(e.snapshot().unwrap().locations[0].state, "Paused");
        e.control(id, Resume).unwrap();
    }
    scan(&e);
    let old = hits(&e, "original")[0].id;
    assert!(e.authorized(-1).is_err());
    fs::rename(&root, t.path().join("detached")).unwrap();
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert!(e.authorized(old).is_err());
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Unavailable");
    fs::rename(t.path().join("detached"), &root).unwrap();
    for i in 0..25 {
        let tmp = dir.join(format!("edit{i}.txt"));
        fs::write(&tmp, "intermediate").unwrap();
        fs::rename(&tmp, dir.join("stage.txt")).unwrap();
        fs::remove_file(dir.join("stage.txt")).unwrap();
    }
    fs::write(dir.join("edit.txt"), "replacement").unwrap();
    fs::rename(dir.join("edit.txt"), &file).unwrap();
    assert!(e.authorized(old).is_err());
    e.control(id, Rescan).unwrap();
    scan(&e);
    assert!(hits(&e, "original").is_empty());
    assert_eq!(hits(&e, "replacement").len(), 1);
    assert_eq!(e.snapshot().unwrap().total, 1);
    e.control(id, Remove).unwrap();
    assert!(e.authorized(old).is_err());
    assert!(file.exists());
}

#[test]
fn control_during_batched_commits_prevents_late_writes() {
    let t = fixture();
    let (e, r, id) = setup(t.path());
    for i in 0..1400 {
        fs::write(r.join(format!("item{i}.txt")), "pending data ".repeat(80)).unwrap();
    }
    for action in [Cancel, Remove] {
        std::thread::scope(|scope| {
            let task = scope.spawn(|| scan(&e));
            // A read through the separate WAL connection observes a real commit.
            while !task.is_finished() && hits(&e, "pending").is_empty() {
                std::thread::yield_now();
            }
            e.control(id, action).unwrap();
            task.join().unwrap();
        });
        if matches!(action, Cancel) {
            scan(&e);
            assert_eq!(e.snapshot().unwrap().locations[0].state, "Cancelled");
            e.control(id, Rebuild).unwrap();
        }
    }
    assert!(e.snapshot().unwrap().locations.is_empty());
    assert_eq!(e.snapshot().unwrap().total, 0);
    assert!(hits(&e, "pending").is_empty());
    assert!(r.join("item0.txt").exists());
}

#[test]
fn native_names_case_identity_and_renames() {
    let t = fixture();
    let (engine, root, id) = setup(t.path());
    let tail = "a".repeat(168);
    let original = root.join(format!("Café-{tail}.txt"));
    fs::write(&original, "firstedition").unwrap();
    let mut count = 1;
    // Discover the volume semantics, including case-sensitive APFS.
    for alias in [
        format!("café-{tail}.txt"),
        format!("Cafe\u{301}-{tail}.txt"),
    ] {
        let file = root.join(alias);
        if file.exists() {
            assert_eq!(fs::read(&file).unwrap(), b"firstedition");
        } else {
            fs::write(file, "otheredition").unwrap();
            count += 1;
        }
    }
    scan(&engine);
    assert_eq!(engine.snapshot().unwrap().total, count);
    let hit = hits(&engine, "firstedition")[0].id;
    let actual = engine.authorized(hit).unwrap();
    assert_eq!(fs::read(&actual).unwrap(), b"firstedition");
    fs::rename(actual, root.join("moved.md")).unwrap();
    assert!(engine.authorized(hit).is_err());
    engine.control(id, Rescan).unwrap();
    scan(&engine);
    assert_eq!(
        hits(&engine, "moved")[0].id,
        hits(&engine, "firstedition")[0].id
    );
    assert_eq!(engine.snapshot().unwrap().total, count);
}

#[cfg(windows)]
#[test]
fn exclusive_lock_and_read_only_tree_recover_without_mutation() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = fixture();
    let (e, r, id) = setup(t.path());
    let dir = r.join("team");
    let p = dir.join("locked.txt");
    fs::write(&p, "privatefixture").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&p)
        .unwrap();
    assert!(fs::read(&p).is_err());
    scan(&e);
    assert!(hits(&e, "privatefixture").is_empty());
    drop(lock);
    let prev = dir.metadata().unwrap().permissions();
    let mut ro = prev.clone();
    ro.set_readonly(true);
    fs::set_permissions(&dir, ro).unwrap();
    e.control(id, Rescan).unwrap();
    scan(&e);
    fs::set_permissions(&dir, prev).unwrap();
    assert_eq!(hits(&e, "privatefixture").len(), 1);
    assert_eq!(fs::read(&p).unwrap(), b"privatefixture");
}

#[cfg(windows)]
#[test]
fn denied_directory_keeps_previously_indexed_records() {
    use std::process::Command;
    let t = fixture();
    let (engine, root, id) = setup(t.path());
    let dir = root.join("team");
    fs::write(dir.join("protected.txt"), "knownentry").unwrap();
    scan(&engine);
    // Deny LIST_DIRECTORY only on this generated directory. No inherited
    // changes, no elevation and no changes to the parent or its siblings.
    let acl = |args: &[&str]| {
        Command::new("icacls.exe")
            .arg(&dir)
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(acl(&["/deny", "*S-1-1-0:(RD)"]));
    let denied =
        fs::read_dir(&dir).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
    engine.control(id, Rescan).unwrap();
    scan(&engine);
    assert!(acl(&["/remove:d", "*S-1-1-0"]));
    assert!(denied);
    assert_eq!(
        engine.snapshot().unwrap().locations[0].state,
        "Completed with errors"
    );
    assert_eq!(hits(&engine, "knownentry").len(), 1);
}
