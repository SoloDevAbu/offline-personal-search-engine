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
                },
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
fn search(file: &Path, n: usize) {
    let db = Database::reader(file).unwrap();
    for (name, term) in [
        ("filename", "report & 0"),
        ("substring", "ésumé"),
        ("content", "\"distributed systems\""),
        ("combined", "ext:txt size:>1MB report"),
        ("common", "weekly"),
        ("browse", "type:image"),
    ] {
        let mut sample = Vec::new();
        for i in 0..25 {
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
    while !handle.is_finished() {
        during.push(
            e.search(&Query {
                text: "notes".into(),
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
fn main() {
    let args: Vec<_> = env::args().collect();
    match args[1].as_str() {
        "generate" => generate(
            Path::new(&args[2]),
            args[3].parse().unwrap(),
            args[4].parse().unwrap(),
        ),
        "search" => search(Path::new(&args[2]), args[3].parse().unwrap()),
        "physical" => physical(),
        _ => panic!(),
    }
}
