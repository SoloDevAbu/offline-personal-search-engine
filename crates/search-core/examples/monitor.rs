// Real on-disk fixture. The companion process samples resources independently.
use search_core::{Action::*, Engine, LiveConfig};
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;

fn wait(done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "Live indexing timeout"
        );
        thread::sleep(Duration::from_millis(5));
    }
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn main() {
    let mut args = env::args().skip(1);
    let full = args.next().unwrap() == "full";
    let base = PathBuf::from(args.next().unwrap());
    let root = base.join("LibraryNotes");
    let data = base.join("data");
    fs::create_dir(&root).unwrap();
    let dirs = if full { 256 } else { 16 };
    for i in 0..dirs {
        let d = root.join(format!("section{i}"));
        fs::create_dir(&d).unwrap();
        fs::write(d.join("notes.txt"), "baseline").unwrap();
    }
    let e = Arc::new(Engine::open(&data).unwrap());
    e.listen(
        LiveConfig {
            capacity: if full { 4096 } else { 32 },
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    let id = e.add(&root).unwrap();
    e.drain(|_| {}).unwrap();
    let action = |op| e.control(id, op).unwrap();
    let watching = || {
        wait(|| {
            let s = e.snapshot().unwrap();
            assert!(!matches!(s.locations[0].live, "Error" | "Unavailable"));
            s.locations[0].live == "Watching" && s.locations[0].pending.is_none()
        })
    };
    let search = |text: &str| {
        !e.search(&Query {
            text: text.into(),
            ..Default::default()
        })
        .unwrap()
        .rows
        .is_empty()
    };
    let idle = |label: &str| {
        thread::sleep(Duration::from_millis(300));
        let before = e.live_metrics().batches;
        println!("phase {label}");
        thread::sleep(Duration::from_secs(if full { 6 } else { 1 }));
        println!("phase active");
        assert_eq!(e.live_metrics().batches, before, "Unexpected idle work");
    };
    println!("fixtureDirectories {}", dirs + 1);
    // Open the reader's WAL snapshot before comparing descriptor counts.
    assert!(search("baseline"));
    idle("off");
    action(Watch);
    watching();
    println!("directories {}", e.live_metrics().directories);
    idle("on");
    let file = root.join("entry.txt");
    let before = e.live_metrics().events;
    let start = Instant::now();
    fs::write(&file, "singleaddition").unwrap();
    wait(|| e.live_metrics().events > before);
    println!("detectMs {}", ms(start));
    wait(|| search("singleaddition"));
    println!("searchableMs {}", ms(start));
    for i in 0..80 {
        fs::write(&file, format!("revision{i}")).unwrap()
    }
    let last = Instant::now();
    wait(|| search("revision79") && !search("singleaddition"));
    println!("rapidMs {}", ms(last));
    let mut queries = vec![];
    let mut advanced = vec![];
    let mut dates = vec![];
    let mut total = dirs + 1;
    for n in [100, 1000, 10000] {
        if !full && n > 100 {
            break;
        }
        let from = root.join(format!("incoming{n}"));
        let dest = root.join(format!("archived{n}"));
        let before = e.live_metrics().batches;
        fs::create_dir(&from).unwrap();
        wait(|| e.live_metrics().batches > before);
        watching();
        let start = Instant::now();
        for i in 0..n {
            fs::write(from.join(format!("item{i}.txt")), format!("spring{i}")).unwrap()
        }
        total += n;
        let measured = || {
            let t = Instant::now();
            assert!(search("baseline"));
            ms(t)
        };
        let mut complete = |count| {
            let begin = Instant::now();
            loop {
                queries.push(measured());
                let t = Instant::now();
                assert!(search("(name:notes OR name:entry) ext:txt -name:discard"));
                advanced.push(ms(t));
                let t = Instant::now();
                assert!(search(
                    "(name:notes OR name:entry) ext:txt since January 2000"
                ));
                dates.push(ms(t));
                let s = e.snapshot().unwrap();
                assert!(
                    !matches!(s.locations[0].live, "Error" | "Unavailable"),
                    "Watcher failed during burst"
                );
                if s.total == count
                    && s.locations[0].live == "Watching"
                    && s.locations[0].pending.is_none()
                {
                    break;
                }
                assert!(begin.elapsed() < Duration::from_secs(120), "Burst timeout");
                thread::sleep(Duration::from_millis(15));
            }
        };
        complete(total);
        assert!(search(&format!("spring{}", n - 1)));
        println!("add{n}Ms {}", ms(start));
        println!(
            "files{n}PerSec {}",
            n as f64 / start.elapsed().as_secs_f64()
        );
        let start = Instant::now();
        fs::rename(&from, &dest).unwrap();
        wait(|| search(&format!("archived{n}")) && !search(&format!("incoming{n}")));
        complete(total);
        println!("move{n}Ms {}", ms(start));
        let start = Instant::now();
        fs::remove_dir_all(dest).unwrap();
        total -= n;
        complete(total);
        assert!(!search("spring"));
        println!("delete{n}Ms {}", ms(start));
    }
    dates.sort_by(f64::total_cmp);
    advanced.sort_by(f64::total_cmp);
    for p in [50, 95, 99] {
        println!("dateP{p}Ms {}", dates[(dates.len() * p - 1) / 100]);
        println!(
            "advancedP{p}Ms {}",
            advanced[(advanced.len() * p - 1) / 100]
        );
    }
    queries.sort_by(f64::total_cmp);
    println!("querySamples {}", queries.len());
    println!("queryP95Ms {}", queries[(queries.len() * 95 - 1) / 100]);
    for _ in 0..if full { 10 } else { 2 } {
        for op in [PauseWatch, Unwatch] {
            action(op);
            wait(|| e.live_metrics().registrations == 0);
            action(Watch);
            watching();
        }
    }
    idle("settled");
    let m = e.live_metrics();
    println!(
        "events {}\ncoalesced {}\noverflow {}\nrecovered {}\nqueuePeak {}\nbatches {}\nchanges {}",
        m.events, m.coalesced, m.overflow, m.recoveries, m.peak, m.batches, m.changes
    );
    let end = Instant::now();
    e.stop_live();
    println!("shutdownMs {}", ms(end));
    assert_eq!(e.live_metrics().registrations, 0);
    idle("stopped");

    // Reuse this exact physical corpus for each resource mode. Measure
    // foreground keyword requests as a concurrent client, never on the writer.
    use search_core::{ResourceMode::*, ResourcePreferences};
    let count = if full { 1024 } else { 96 };
    for i in 0..count {
        fs::write(
            root.join(format!("sample{i}.txt")),
            format!("resource workload {i} ").repeat(40),
        )
        .unwrap();
    }
    action(Rescan);
    e.drain(|_| {}).unwrap();
    let files = e.snapshot().unwrap().total;
    println!("resourceFiles {files}");
    for mode in [Balanced, BatterySaver, Performance] {
        let mut policy = ResourcePreferences {
            mode,
            paused: true,
            automatic: false,
        };
        e.set_resources(policy);
        action(Rebuild);
        let writer = e.clone();
        let t = Instant::now();
        let handle = thread::spawn(move || writer.drain(|_| {}).unwrap());
        wait(|| e.resources().waiting != 0);
        println!("{mode:?}PausedMs {}", ms(t));
        assert!(search("baseline"));
        assert_eq!(e.snapshot().unwrap().locations[0].processed, 0);
        println!("phase {mode:?}");
        let start = Instant::now();
        policy.paused = false;
        e.set_resources(policy);
        let mut times = vec![];
        loop {
            let t = Instant::now();
            assert!(search("baseline"));
            times.push(ms(t));
            if handle.is_finished() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(90));
            thread::sleep(Duration::from_millis(12));
        }
        handle.join().unwrap();
        println!("phase active");
        let elapsed = ms(start);
        let snapshot = e.snapshot().unwrap();
        assert_eq!(snapshot.total, files);
        assert_eq!(snapshot.locations[0].state, "Completed");
        times.sort_by(f64::total_cmp);
        println!("{mode:?}FilesSec {}", files as f64 * 1000. / elapsed);
        println!(
            "{mode:?}SearchP95Ms {}",
            times[(times.len() * 95 - 1) / 100]
        );
        println!("{mode:?}Samples {}", times.len());
    }
    e.interrupt().unwrap();
}
