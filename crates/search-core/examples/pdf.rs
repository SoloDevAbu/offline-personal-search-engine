// Real compressed PDF extraction, separate from the database-only workload.
use search_core::{Action::*, Engine, pdf};
use std::{
    env,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use storage::search::Query;
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn main() {
    pdf::init();
    let base = PathBuf::from(env::args_os().nth(1).unwrap());
    let e = Engine::open(&base.join("data")).unwrap();
    e.configure("System", 2 * 1024 * 1024, "").unwrap();
    let initial = e.snapshot().unwrap().bytes;
    let query = |s: &str| {
        e.search(&Query {
            text: s.into(),
            ..Default::default()
        })
        .unwrap()
    };
    for (name, pages) in [("small", 1), ("medium", 16), ("large", 128)] {
        let root = base.join(name);
        let count = root.read_dir().unwrap().count();
        let id = e.add(&root).unwrap();
        let mut times = vec![];
        let start = Instant::now();
        thread::scope(|scope| {
            let scan = scope.spawn(|| e.drain(|_| {}).unwrap());
            loop {
                let t = Instant::now();
                let _ = query("ext:pdf (content:library OR name:guide) -draft");
                times.push(ms(t));
                if scan.is_finished() {
                    break;
                }
                thread::sleep(Duration::from_millis(12));
            }
            scan.join().unwrap();
        });
        let latency = ms(start);
        let found = query(&format!("path:{name} ext:pdf content:finalsection"));
        assert_eq!(found.rows.len(), count);
        for hit in found.rows {
            assert_eq!(hit.page, Some(pages));
            assert_eq!(hit.status, "Indexed");
        }
        let before = pdf::started();
        e.control(id, Rescan).unwrap();
        let t = Instant::now();
        e.drain(|_| {}).unwrap();
        println!("{name} rescanMs {}", ms(t));
        assert_eq!(pdf::started(), before);
        times.sort_by(f64::total_cmp);
        for p in [50, 95, 99] {
            println!("{name} searchP{p}Ms {}", times[(p * times.len() - 1) / 100]);
        }
        println!("{name} samples {}", times.len());
        println!("{name} docs {count}");
        println!("{name} pagesPerDoc {pages}");
        println!("{name} msPerDoc {}", latency / count as f64);
        println!("{name} msPerPage {}", latency / count as f64 / pages as f64);
        println!("{name} docsPerSec {}", count as f64 * 1000. / latency);
        if name == "large" {
            e.control(id, Rebuild).unwrap();
            thread::scope(|scope| {
                let scan = scope.spawn(|| e.drain(|_| {}).unwrap());
                let t = Instant::now();
                while pdf::started() == before {
                    assert!(ms(t) < 10000. && !scan.is_finished());
                    thread::sleep(Duration::from_millis(1));
                }
                let t = Instant::now();
                e.control(id, Cancel).unwrap();
                scan.join().unwrap();
                println!("total cancelMs {}", ms(t));
                assert_eq!(
                    e.snapshot().unwrap().locations.last().unwrap().state,
                    "Cancelled"
                );
            });
        }
    }
    println!(
        "total storageGrowthBytes {}",
        e.snapshot().unwrap().bytes.saturating_sub(initial)
    );
    drop(e);
    rusqlite::Connection::open(base.join("data/foundation.sqlite"))
        .unwrap()
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let bytes = base
        .join("data/foundation.sqlite")
        .metadata()
        .unwrap()
        .len();
    println!("total databaseBytes {bytes}");
    thread::sleep(Duration::from_millis(200));
}
