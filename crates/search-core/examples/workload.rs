use search_core::{Action, Engine};
use std::{env, fs, path::Path, sync::Arc, time::Instant};
use storage::{Database, Entry, search::Query};

fn generate(file: &Path, start: usize, end: usize) {
    let mut db = Database::open(file).unwrap();
    assert_eq!(
        db.connection()
            .query_row("select total from settings", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        start
    );
    if start == 0 {
        db.connection()
            .execute(
                "INSERT INTO locations(root,anchor,state) VALUES(?, 'synthetic','Completed')",
                [storage::key(Path::new("/fixtures"))],
            )
            .unwrap();
    }
    let time = Instant::now();
    for base in (start..end).step_by(512) {
        let tx = db.transaction().unwrap();
        for i in base..(base + 512).min(end) {
            let (ext, cat) = [
                ("txt", "document"),
                ("jpg", "image"),
                ("mp3", "audio"),
                ("zip", "archive"),
                ("mp4", "video"),
                ("md", "document"),
                ("pdf", "document"),
                ("rs", "document"),
                ("png", "image"),
                ("csv", "document"),
            ][i % 10];
            let label = [
                "report", "proposal", "残高", "résumé", "photo", "budget", "project", "minutes",
                "draft", "data", "travel",
            ][i % 11];
            let number = if i % 37 == 0 { 0 } else { i };
            let path = format!(
                "/fixtures/group-{}/Q{}/{} & {}.{}",
                i / 100,
                i % 4,
                label,
                number,
                ext
            );
            let text = matches!(ext, "txt" | "md" | "rs" | "csv").then(|| {
                format!(
                    "project notes for team {} {} {}",
                    i % 100,
                    label,
                    if i % 997 == 0 {
                        "distributed systems"
                    } else {
                        "weekly review"
                    }
                )
            });
            let entry = Entry {
                image: (cat == "image").then(|| {
                    use storage::images::{Photo, Swatch};
                    let color = (i as u32).wrapping_mul(0x9e3779b1) & 0xffffff;
                    Box::new(Photo {
                        format: ext.to_ascii_uppercase(),
                        width: if i % 3 == 0 { 1920 } else { 640 },
                        height: 480,
                        rotation: 1,
                        transparent: Some(false),
                        animated: Some(false),
                        frames: Some(1),
                        brightness: Some(64),
                        palette: vec![
                            Swatch {
                                rgb: if i % 97 == 1 { 0xff } else { color },
                                weight: 7500,
                            },
                            Swatch {
                                rgb: color ^ 0xffffff,
                                weight: 2500,
                            },
                        ],
                        ..Default::default()
                    })
                }),
                path: path.into(),
                size: ((i * 7919) % 50000000) as i64,
                stamp: (1700000000 + i as i64 * 31) * 1000000000,
                created: None,
                identity: i.to_string(),
                category: cat,
                status: if text.is_some() {
                    "Indexed"
                } else {
                    "Metadata only"
                }
                .into(),
                text,
            };
            let id = storage::save(&tx, &entry).unwrap();
            tx.prepare_cached("INSERT INTO links VALUES(1,?)")
                .unwrap()
                .execute([id])
                .unwrap();
        }
        tx.commit().unwrap();
    }
    db.close().unwrap();
    println!("buildMs {}", time.elapsed().as_secs_f64() * 1000.);
}
fn search(file: &Path, n: usize, repeat: bool) {
    let db = Database::reader(file).unwrap();
    for (name, term) in [
        ("filename", "report & 0"),
        ("substring", "ésumé"),
        ("content", "\"distributed systems\""),
        ("combined", "ext:txt size:>1MB report"),
        ("common", "weekly"),
        ("browse", "type:image"),
    ] {
        if repeat && name != if n == 100_000 { "common" } else { "filename" } {
            continue;
        }
        let mut sample = Vec::new();
        for i in 0..if repeat { 175 } else { 25 } {
            let text = if name == "filename" {
                let k = 11 * ((i * 3191) % (n / 11));
                format!("\"report & {}\"", if k.is_multiple_of(37) { 0 } else { k })
            } else {
                term.into()
            };
            let page = db
                .search(&Query {
                    text,
                    ..Default::default()
                })
                .unwrap();
            if name == "filename" {
                assert!(!page.rows.is_empty())
            }
            sample.push(page.ms);
        }
        if !repeat {
            println!("{name}FirstMs {}", sample[0]);
            series(&format!("{name}Warm"), &sample[1..]);
        }
        if repeat {
            for (window, chunk) in sample.chunks_exact(25).enumerate() {
                series(&format!("window{window}"), chunk);
            }
        }
        println!(
            "{name} {}",
            sample
                .iter()
                .map(f64::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
}
fn physical() {
    #[cfg(windows)]
    let tmp = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("text");
    fs::create_dir(&root).unwrap();
    for i in 0..1000 {
        fs::write(
            root.join(format!("journal{i}.md")),
            "sample notes ".repeat(256),
        )
        .unwrap()
    }
    let e = Arc::new(Engine::open(&tmp.path().join("index")).unwrap());
    let id = e.add(&root).unwrap();
    let t = Instant::now();
    let worker = e.clone();
    let handle = std::thread::spawn(move || worker.drain(|_| {}).unwrap());
    let mut during = vec![];
    let mut advanced_during = vec![];
    let mut dates = vec![];
    while !handle.is_finished() {
        during.push(
            e.search(&Query {
                text: "notes".into(),
                ..Default::default()
            })
            .unwrap()
            .ms,
        );
        advanced_during.push(
            e.search(&Query {
                text: "(name:journal OR name:summary) type:document -draft".into(),
                ..Default::default()
            })
            .unwrap()
            .ms,
        );
        dates.push(
            e.search(&Query {
                text: "name:journal modified this year".into(),
                ..Default::default()
            })
            .unwrap()
            .ms,
        );
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    handle.join().unwrap();
    println!("physicalMs {}", t.elapsed().as_secs_f64() * 1000.);
    assert_eq!(e.snapshot().unwrap().total, 1000);
    println!(
        "during {}",
        during
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );
    if !advanced_during.is_empty() {
        series("advancedDuring", &advanced_during);
        series("dateDuring", &dates)
    }
    for (label, base, slow, fast) in [
        (
            "cancelToLatest",
            1_000_000,
            "(notes OR sample) NOT obsolete",
            "name:journal ext:md",
        ),
        (
            "dateCancel",
            2_000_000,
            "(notes OR sample) modified this year",
            "name:journal ext:md since January 2000",
        ),
    ] {
        let mut rapid = vec![];
        for i in 0..12 {
            let serial = base + i * 2;
            let engine = e.clone();
            let obsolete = std::thread::spawn(move || {
                engine.search_request(
                    serial,
                    &Query {
                        text: slow.into(),
                        ..Default::default()
                    },
                )
            });
            std::thread::sleep(std::time::Duration::from_millis(1));
            let started = Instant::now();
            e.cancel_request(serial);
            let latest = e
                .search_request(
                    serial + 1,
                    &Query {
                        text: fast.into(),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(latest.rows.len(), 60);
            rapid.push(started.elapsed().as_secs_f64() * 1000.);
            let _ = obsolete.join().unwrap();
        }
        series(label, &rapid);
    }
    for modified in [0, 10] {
        for i in 0..modified {
            fs::write(root.join(format!("journal{i}.md")), "new data").unwrap()
        }
        let t = Instant::now();
        e.control(id, Action::Rescan).unwrap();
        e.drain(|_| {}).unwrap();
        assert_eq!(e.snapshot().unwrap().locations[0].changed, modified);
        println!("rescan{modified}Ms {}", t.elapsed().as_secs_f64() * 1000.);
    }
    e.control(id, Action::Rebuild).unwrap();
    let worker = e.clone();
    let handle = std::thread::spawn(move || worker.drain(|_| {}).unwrap());
    while e.snapshot().unwrap().locations[0].state == "Queued" {
        std::thread::yield_now()
    }
    let start = Instant::now();
    e.control(id, Action::Cancel).unwrap();
    handle.join().unwrap();
    assert_eq!(e.snapshot().unwrap().locations[0].state, "Cancelled");
    println!("cancelMs {}", start.elapsed().as_secs_f64() * 1000.);
}
fn extended(file: &Path, n: usize) {
    let db = Database::reader(file).unwrap();
    for (label, text, sort, offset) in [
        ("broad", "weekly project", "relevance", 0),
        ("filtered", "weekly ext:txt size:>1MB", "relevance", 0),
        ("by_size", "weekly", "size", 0),
        ("by_date", "weekly", "recent", 0),
        ("deep", "weekly", "relevance", n / 5),
        ("short", "re", "relevance", 0),
        ("absent", "improbablekeyword", "relevance", 0),
        ("substringRepeat", "ésumé", "relevance", 0),
        ("mixedRecent", "project", "recent", 0),
    ] {
        let mut ids = None;
        let mut samples = vec![];
        for _ in 0..7 {
            let page = db
                .search(&Query {
                    text: text.into(),
                    sort: sort.into(),
                    offset: offset as u32,
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(page.rows.is_empty(), label == "absent");
            let rows: Vec<_> = page.rows.iter().map(|x| x.id).collect();
            if let Some(prev) = ids.replace(rows) {
                assert_eq!(ids.as_ref().unwrap(), &prev)
            }
            samples.push(page.ms);
        }
        series(label, &samples);
    }
}

fn series(label: &str, samples: &[f64]) {
    assert!(!samples.is_empty());
    println!(
        "{label} {}",
        samples
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );
}

fn sustained() {
    use std::time::Duration;
    #[cfg(windows)]
    let tmp = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
    #[cfg(not(windows))]
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("data");
    let e = Arc::new(Engine::open(&dir).unwrap());
    let meta = tmp.path().join("photos");
    let notes = tmp.path().join("notes");
    fs::create_dir(&meta).unwrap();
    fs::create_dir(&notes).unwrap();
    let n = 4096;
    let write = |i, version| {
        fs::write(
            notes.join(format!("draft{i}.txt")),
            format!("edition {version} {}", "weekly journal ".repeat(96)),
        )
        .unwrap()
    };
    for i in 0..n {
        fs::write(meta.join(format!("photo{i}.jpg")), []).unwrap();
        write(i, 0);
    }
    let a = e.add(&meta).unwrap();
    let mut b = 0;
    let mut wal_peak = 0;

    for stage in [
        "metadata",
        "text",
        "unchanged",
        "modified",
        "multiple",
        "rebuild",
        "pause",
        "cancel",
        "checkpoint",
        "delete",
    ] {
        let mut samples = vec![];
        let mut times = vec![];
        let mut operations = vec![];
        let mut checkpoints = vec![];
        let mut cycle = 0;
        while cycle < 2 || (samples.len() < 80 && cycle < 12) {
            match stage {
                "metadata" if cycle == 0 => (),
                "metadata" => e.control(a, Action::Rebuild).unwrap(),
                "text" if cycle == 0 => b = e.add(&notes).unwrap(),
                "unchanged" => e.control(b, Action::Rescan).unwrap(),
                "modified" => {
                    for i in 0..n / 4 {
                        write(i, 100 + cycle)
                    }
                    e.control(b, Action::Rescan).unwrap()
                }
                "multiple" => {
                    e.control(a, Action::Rebuild).unwrap();
                    e.control(b, Action::Rebuild).unwrap()
                }
                "delete" => {
                    if cycle > 0 {
                        for i in 0..n {
                            fs::write(meta.join(format!("photo{i}.jpg")), []).unwrap();
                        }
                        e.control(a, Action::Rescan).unwrap();
                        e.drain(|_| {}).unwrap();
                    }
                    for i in 0..n {
                        fs::remove_file(meta.join(format!("photo{i}.jpg"))).unwrap();
                    }
                    e.control(a, Action::Rescan).unwrap()
                }
                _ => e.control(b, Action::Rebuild).unwrap(),
            }
            let start = Instant::now();
            let worker = e.clone();
            let file = dir.join("foundation.sqlite");
            let job = std::thread::spawn(move || {
                let samples = std::cell::RefCell::new(Vec::new());
                let db = (stage == "checkpoint").then(|| rusqlite::Connection::open(file).unwrap());
                worker
                    .drain(|_| {
                        if let Some(c) = &db {
                            let start = Instant::now();
                            c.execute_batch("PRAGMA wal_checkpoint(PASSIVE)").unwrap();
                            samples
                                .borrow_mut()
                                .push(start.elapsed().as_secs_f64() * 1000.);
                        }
                    })
                    .unwrap();
                samples.into_inner()
            });
            let mut controlled = false;
            while !job.is_finished() {
                let q = Query {
                    text: ["weekly", "photo", "draft", "ext:txt"][samples.len() % 4].into(),
                    ..Default::default()
                };
                let t = Instant::now();
                let page = e.search(&q).unwrap();
                samples.push(t.elapsed().as_secs_f64() * 1000.);
                assert!(page.rows.len() <= 60);
                if !controlled
                    && matches!(stage, "pause" | "cancel")
                    && start.elapsed() >= Duration::from_millis(75)
                {
                    let t = Instant::now();
                    e.control(
                        b,
                        if stage == "pause" {
                            Action::Pause
                        } else {
                            Action::Cancel
                        },
                    )
                    .unwrap();
                    operations.push(t.elapsed().as_secs_f64() * 1000.);
                    controlled = true;
                }
                let wal = fs::metadata(dir.join("foundation.sqlite-wal"))
                    .unwrap()
                    .len();
                wal_peak = wal_peak.max(wal);
                std::thread::sleep(Duration::from_millis(1));
            }
            checkpoints.extend(job.join().unwrap());
            times.push(start.elapsed().as_secs_f64() * 1000.);
            let snap = e.snapshot().unwrap();
            if stage == "delete" {
                assert_eq!(snap.total, n);
            }
            if stage == "unchanged" {
                assert_eq!(snap.locations[1].changed, 0);
            }
            if stage == "modified" {
                assert_eq!(snap.locations[1].changed, n / 4);
            }
            cycle += 1;
        }
        series(stage, &samples);
        series(&format!("{stage}Duration"), &times);
        if !operations.is_empty() {
            series(&format!("{stage}Control"), &operations)
        }
        if !checkpoints.is_empty() {
            series("passive", &checkpoints)
        }
    }
    println!("walBytes {wal_peak}");
}

fn advanced(file: &Path, n: usize, times: usize) {
    let db = Database::reader(file).unwrap();
    for (label, text, sort, offset) in [
        ("palette", "color:blue", "relevance", 0),
        (
            "visual",
            "width:>=640 color:#0000ff type:image orientation:landscape ext:jpg",
            "relevance",
            0,
        ),
        ("and", "content:weekly AND name:report", "relevance", 0),
        ("or", "name:report OR name:proposal", "relevance", 0),
        ("exclude", "report -draft", "relevance", 0),
        (
            "nested",
            "(name:report OR name:proposal) ext:txt,md -content:distributed",
            "relevance",
            0,
        ),
        ("filename", "name:report", "relevance", 0),
        ("content", "content:\"distributed systems\"", "relevance", 0),
        ("extensions", "ext:jpg,png,md", "relevance", 0),
        (
            "ranges",
            "size:0B..20MB modified:2023-11-14..2024-02-01",
            "relevance",
            0,
        ),
        ("location", "location:1 path:group-1/", "relevance", 0),
        ("broad", "weekly AND project", "relevance", 0),
        ("typo", "name:proposl", "relevance", 0),
        ("sparse", "name:neverexists1234 ext:pdf", "relevance", 0),
        ("deep", "content:weekly", "relevance", n / 5),
        ("sorted", "name:report", "size", 0),
        (
            "rareIntersection",
            "project AND name:neverexists1234",
            "relevance",
            0,
        ),
    ] {
        let q = Query {
            text: text.into(),
            sort: sort.into(),
            offset: offset as u32,
            ..Default::default()
        };
        let mut samples = vec![];
        let mut ids = None;
        for _ in 0..times {
            let p = db.search(&q).unwrap();
            if label == "typo" {
                assert!(p.corrections.iter().any(|v| v == "proposal"))
            }
            if matches!(label, "sparse" | "typo" | "rareIntersection") {
                assert!(p.rows.is_empty())
            } else {
                assert!(!p.rows.is_empty(), "{label}")
            }
            let rows = p.rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
            if let Some(prev) = ids.replace(rows) {
                assert_eq!(ids.as_ref().unwrap(), &prev)
            }
            samples.push(p.ms)
        }
        series(label, &samples);
        for line in db.explain(&q).unwrap() {
            println!("plan {label} {line}")
        }
    }
}

fn parse_dates(repeats: usize) {
    // Let the RSS sampler observe the process before first use of local time.
    std::thread::sleep(std::time::Duration::from_millis(35));
    for (label, text) in [
        ("simpleUs", "yesterday"),
        (
            "complexUs",
            "(invoice OR receipt) edited last Friday between 2 PM and 6 PM ext:pdf",
        ),
        (
            "calendarUs",
            "presentations created between January and March 2025",
        ),
    ] {
        let q = Query {
            text: text.into(),
            ..Default::default()
        };
        let mut samples = Vec::with_capacity(100);
        for _ in 0..100 {
            let start = Instant::now();
            for _ in 0..repeats {
                std::hint::black_box(storage::search::interpret_dates(&q).unwrap().unwrap());
            }
            samples.push(start.elapsed().as_secs_f64() * 1e6 / repeats as f64);
        }
        series(label, &samples);
    }
    std::thread::sleep(std::time::Duration::from_millis(35));
}

fn dates(file: &Path, times: usize) {
    let db = Database::reader(file).unwrap();
    for (label, natural, structured) in [
        ("month", "November 2023", "modified:2023-11-01..2023-11-30"),
        (
            "combined",
            "name:report PDFs edited November 2023",
            "name:report ext:pdf modified:2023-11-01..2023-11-30",
        ),
    ] {
        let pair = [natural, structured].map(|text| Query {
            text: text.into(),
            ..Default::default()
        });
        assert_eq!(db.explain(&pair[0]).unwrap(), db.explain(&pair[1]).unwrap());
        let mut samples = [vec![], vec![]];
        for i in 0..times {
            let mut expected = None;
            for j in [i % 2, 1 - i % 2] {
                let p = db.search(&pair[j]).unwrap();
                assert!(!p.rows.is_empty());
                samples[j].push(p.ms);
                let ids = p.rows.into_iter().map(|h| h.id).collect::<Vec<_>>();
                if let Some(prev) = expected.replace(ids) {
                    assert_eq!(expected.as_ref().unwrap(), &prev);
                }
            }
        }
        series(label, &samples[0]);
        series(&format!("{label}Structured"), &samples[1]);
    }
}

// Independent, reproducible vector distribution. Keep retrieval cost separate
// from inference and add postings only to the disposable working database.
fn vectors(file: &Path, n: usize, times: usize) {
    let mut db = Database::open(file).unwrap();
    db.connection()
        .execute(
            "UPDATE sem_config SET state='Running',profile=?",
            [semantic::PROFILE],
        )
        .unwrap();
    db.connection()
        .execute("INSERT INTO sem_roots VALUES(1)", [])
        .unwrap();
    let t = Instant::now();
    let mut seed = 5317u32;
    let mut targets = vec![];
    for first in (1..=n).step_by(5120) {
        let tx = db.transaction().unwrap();
        for id in (first..=(first + 5119).min(n)).step_by(10) {
            tx.prepare_cached("INSERT INTO sem_jobs(file,ocr) VALUES(?,0)")
                .unwrap()
                .execute([id])
                .unwrap();
            let job = tx.last_insert_rowid();
            for (start, end) in [(0, 7), (8, 13)] {
                let vector = std::array::from_fn(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                });
                storage::search::store_vector(&tx, job, start, end, &vector).unwrap();
                if start == 0 && (id - 1) % ((n / times / 10) * 10) == 0 && targets.len() < times {
                    targets.push((id, vector));
                }
            }
        }
        tx.commit().unwrap();
    }
    println!("vectorBuildMs {}", t.elapsed().as_secs_f64() * 1e3);
    let mut latency = vec![];
    for (id, vector) in targets {
        let query = storage::search::semantic_prompt(&Query {
            text: "example ext:txt".into(),
            semantic: true,
            ..Default::default()
        })
        .unwrap();
        let results = query.search(&db, &vector, 0, &|| false).unwrap();
        assert_eq!(results.rows[0].id, id as i64);
        latency.push(results.ms);
    }
    series("retrieval", &latency);
    let bytes:i64=db.connection().query_row("SELECT sum(pgsize) FROM dbstat WHERE aggregate=1 AND (name GLOB 'sem_*' OR name GLOB 'sqlite_autoindex_sem_*')",[],|r|r.get(0)).unwrap();
    println!("vectorBytes {bytes}");
}

// One vector per JPEG, i.e. 10% of files. Separate timings from text vectors.
fn visual_vectors(file: &Path, n: usize, times: usize) {
    use storage::search::{semantic_prompt, store_image, visual_search};
    let mut db = Database::open(file).unwrap();
    db.connection()
        .execute(
            "UPDATE visual_config SET state='Running',profile=?",
            [semantic::visual::PROFILE],
        )
        .unwrap();
    db.connection()
        .execute("INSERT INTO visual_roots VALUES(1)", [])
        .unwrap();
    let mut seed = 87u32;
    let t = Instant::now();
    let mut samples = vec![];
    for first in (2..=n).step_by(5120) {
        let tx = db.transaction().unwrap();
        for id in (first..=(first + 5119).min(n)).step_by(10) {
            tx.prepare_cached("INSERT INTO visual_jobs(file) VALUES(?)")
                .unwrap()
                .execute([id])
                .unwrap();
            let job = tx.last_insert_rowid();
            let vector = std::array::from_fn(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            });
            assert!(store_image(&tx, job, id as i64, Some(&vector)).unwrap());
            if (id - 2) % ((n / times / 10) * 10) == 0 && samples.len() < times {
                samples.push((id, vector));
            }
        }
        tx.commit().unwrap();
    }
    println!("visualBuildMs {}", t.elapsed().as_secs_f64() * 1000.);
    let mut latency = vec![];
    for (id, v) in samples {
        let query = semantic_prompt(&Query {
            visual: true,
            text: "scene ext:jpg".into(),
            ..Default::default()
        })
        .unwrap();
        let page = visual_search(&db, query, Some(&v), None, 0, &|| false).unwrap();
        assert_eq!(page.rows[0].id, id as i64);
        latency.push(page.ms);
    }
    series("visualRetrieval", &latency);
    let bytes:i64=db.connection().query_row("SELECT sum(pgsize) FROM dbstat WHERE aggregate=1 AND (name GLOB 'visual_*' OR name GLOB 'sqlite_autoindex_visual_*')",[],|r|r.get(0)).unwrap();
    println!("visualBytes {bytes}");
}

// Reuse both seeded vector indexes on the disposable copy. No inference.
fn smart(file: &Path, n: usize, times: usize) {
    let db = Database::open(file).unwrap();
    let mut timings = Vec::new();
    let mut fusion = Vec::new();
    let read = |sql: &str, id: usize| {
        db.connection()
            .query_row(sql, [id], |r| r.get::<_, Vec<u8>>(0))
            .unwrap()
    };
    for i in 0..times {
        let id = 1 + i * (n / times / 10) * 10;
        let v = read("SELECT embedding FROM visual_jobs WHERE file=?", id + 1)
            .try_into()
            .unwrap();
        let t=read("SELECT embedding FROM sem_vectors v JOIN sem_jobs j USING(job) WHERE j.file=? AND start=0",id).try_into().unwrap();
        let page = db
            .smart(
                &Query {
                    smart: true,
                    text: "distributed systems".into(),
                    ..Default::default()
                },
                |_| Some(t),
                |_| Some(v),
                &|| false,
            )
            .unwrap();
        for expected in [id, id + 1] {
            assert!(page.rows.iter().any(|h| h.id == expected as i64));
        }
        fusion.push(page.fusion_ms);
        timings.push(page.ms);
    }
    series("smartRetrieval", &timings);
    series("fusion", &fusion);
}

#[path = "workload/privacy.rs"]
mod privacy;
#[cfg(feature = "vector-timing")]
#[path = "workload/retrieval.rs"]
mod retrieval;
#[path = "workload/writes.rs"]
mod writes;
fn main() {
    let args: Vec<_> = env::args().collect();
    match args[1].as_str() {
        "privacy" => privacy::run(Path::new(&args[2]), args[3].parse().unwrap()),
        "writes" => writes::run(),
        #[cfg(feature = "vector-timing")]
        "stages" => retrieval::run(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "generate" => generate(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "search" | "repeat" => search(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[1] == "repeat",
        ),
        "advanced" => advanced(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "visual" => visual_vectors(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "smart" => smart(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "vectors" => vectors(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "parseDates" => parse_dates(args[2].parse().unwrap()),
        "dates" => dates(Path::new(&args[2]), args[3].parse().unwrap()),
        "physical" => physical(),
        "extended" => extended(Path::new(&args[2]), args[3].parse().unwrap()),
        "sustained" => sustained(),
        _ => panic!(),
    }
}
