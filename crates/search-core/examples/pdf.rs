// Real image, PDF and Office extraction, separate from the database-only workload.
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
    let mode = env::args().nth(2).unwrap_or_default();
    let office = mode == "office";
    let images = mode == "images";
    let groups: &[(&str, u32)] = if images {
        &[
            ("vectors", 0),
            ("icons", 0),
            ("raster", 0),
            ("largephotos", 0),
        ]
    } else if office {
        &[
            ("docxsmall", 0),
            ("docxmedium", 0),
            ("docxlarge", 0),
            ("xlsxsmall", 0),
            ("xlsxmedium", 0),
            ("xlsxlarge", 0),
            ("pptxsmall", 0),
            ("pptxmedium", 0),
            ("pptxlarge", 0),
            ("mixed", 0),
        ]
    } else {
        &[("small", 1), ("medium", 16), ("large", 128)]
    };
    let ext = if office { "pdf,docx,xlsx,pptx" } else { "pdf" };
    let concurrent = if images {
        "type:image color:blue width:>=32".into()
    } else {
        format!("ext:{ext} (content:library OR name:guide) -draft")
    };
    for &(name, pages) in groups {
        let base_bytes = e.snapshot().unwrap().bytes;
        let root = base.join(name);
        let count = root.read_dir().unwrap().count();
        let id = e.add(&root).unwrap();
        let mut times = vec![];
        let started = pdf::started();
        let start = Instant::now();
        thread::scope(|scope| {
            let scan = scope.spawn(|| e.drain(|_| {}).unwrap());
            loop {
                let t = Instant::now();
                let _ = query(&concurrent);
                times.push(ms(t));
                if scan.is_finished() {
                    break;
                }
                thread::sleep(Duration::from_millis(12));
            }
            scan.join().unwrap();
        });
        let latency = ms(start);
        if images {
            println!("{name} workers {}", pdf::started() - started);
            let mut offset = 0;
            loop {
                let result = e
                    .search(&Query {
                        text: format!("path:{name} width:>=1"),
                        offset,
                        ..Default::default()
                    })
                    .unwrap();
                offset += result.rows.len() as u32;
                for hit in result.rows {
                    let p = hit.image.unwrap();
                    assert!(p.format == "SVG" || !p.palette.is_empty());
                }
                if !result.more {
                    break;
                }
            }
            assert_eq!(offset as usize, count);
        } else {
            let found = query(&format!("path:{name} ext:{ext} content:finalsection"));
            assert_eq!(found.rows.len(), count);
            for hit in found.rows {
                if office {
                    assert!(hit.location.is_some() || hit.page.is_some());
                } else {
                    assert_eq!(hit.page, Some(pages));
                }
                assert_eq!(hit.status, "Indexed");
            }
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
        println!(
            "{name} storageGrowthBytes {}",
            e.snapshot().unwrap().bytes.saturating_sub(base_bytes)
        );
        println!("{name} msPerDoc {}", latency / count as f64);
        if !office && !images {
            println!("{name} pagesPerDoc {pages}");
            println!("{name} msPerPage {}", latency / count as f64 / pages as f64);
        }
        println!("{name} docsPerSec {}", count as f64 * 1000. / latency);
        if matches!(name, "large" | "mixed" | "largephotos") {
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
