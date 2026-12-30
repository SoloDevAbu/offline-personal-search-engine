//! Differential tests for bounded probes and page-scoped FTS cursors.
use std::path::Path;
use storage::{
    Database, Entry, save,
    search::{PAGE, Query},
};

fn library(n: i64, sparse: bool) -> Database {
    let mut db = Database::open(Path::new(":memory:")).unwrap();
    let tx = db.transaction().unwrap();
    tx.execute_batch("INSERT INTO locations(root,anchor) VALUES(x'31','test')")
        .unwrap();
    for i in 0..n {
        let folder = if i % 5 == 0 { "garden" } else { "notes" };
        let name = if i % 4 == 0 { "garden" } else { "ledger" };
        let mark = if i % 7 == 0 { "needle" } else { "other" };
        let tag = if i % 3 == 0 { "garden" } else { "indoor" };
        let id = save(
            &tx,
            &Entry {
                image: None,
                path: format!("/fixtures/{folder}/{name}-{mark}-{i}.pdf").into(),
                category: "document",
                size: i,
                created: None,
                stamp: i / 2 * 1_000_000_000,
                identity: i.to_string(),
                status: "PDF1|2|hash|Indexed".into(),
                text: Some(format!("weekend\u{c}chapter{i} shared {tag}")),
            },
        )
        .unwrap();
        tx.execute("INSERT INTO links VALUES(1,?)", [id]).unwrap();
        if sparse {
            tx.execute(
                "UPDATE sqlite_sequence SET seq=seq+100 WHERE name='files'",
                [],
            )
            .unwrap();
        }
    }
    tx.commit().unwrap();
    db
}

fn page(db: &Database, text: &str, sort: &str, offset: u32) -> storage::search::Page {
    db.search(&Query {
        text: text.into(),
        sort: sort.into(),
        offset,
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn ordered_prefix_and_fallback_agree_across_terms_and_sort_ties() {
    for sparse in [false, true] {
        let db = library(650, sparse);
        // A name, a parent or a document can independently qualify each file.
        let ordered = (0..650)
            .filter(|i| i % 4 == 0 || i % 5 == 0 || i % 3 == 0)
            .collect::<Vec<i64>>();
        for text in ["garden", "shared garden", "garden shared"] {
            for sort in ["oldest", "recent", "size"] {
                let mut expected = ordered.clone();
                if sort != "oldest" {
                    expected.reverse()
                }
                for (i, chunk) in expected.chunks(PAGE).enumerate() {
                    let p = page(&db, text, sort, (i * PAGE) as u32);
                    assert_eq!(p.rows.iter().map(|h| h.size).collect::<Vec<_>>(), chunk);
                    assert_eq!(p.more, (i + 1) * PAGE < expected.len());
                    for h in p.rows {
                        if text == "garden" && h.size % 3 != 0 {
                            assert!(h.snippet.is_none());
                        } else {
                            assert_eq!(h.page, Some(2));
                            assert!(h.snippet.unwrap().contains(&format!("chapter{} ", h.size)));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn sparse_required_conjunct_skips_broad_postings_without_capping_results() {
    let db = library(800, false);
    let expected = (0..800)
        .rev()
        .filter(|i| i % 7 == 0 && i % 3 != 0)
        .collect::<Vec<i64>>();
    for text in ["ledger OR garden", "name:ledger OR name:garden"] {
        let p = page(&db, text, "relevance", 0);
        assert!(p.more);
        assert!(p.rows.iter().all(|h| h.name.starts_with("garden")));
    }
    for text in [
        "shared name:needle -content:garden",
        "name:needle shared -content:garden",
    ] {
        let mut got = vec![];
        for offset in [0, 60] {
            got.extend(
                page(&db, text, "recent", offset)
                    .rows
                    .into_iter()
                    .map(|h| h.size),
            );
        }
        assert_eq!(got, expected);
    }
    assert!(
        page(&db, "ledger AND name:absent", "relevance", 0)
            .rows
            .is_empty()
    );
    // Mandatory broad terms must continue past the selectivity probe.
    let all = page(&db, "shared ledger", "recent", 540);
    assert_eq!(all.rows.len(), 60);
    assert!(!all.more);
    assert_eq!(all.rows.last().unwrap().size, 1);
}

#[test]
fn trigram_collision_checks_full_phrases_and_overlap_keeps_additive_order() {
    let db = library(80, false);
    // The middle trigrams of "ledger" and "xedge" overlap in a single
    // filename, but their full phrases never do. Prefix order must survive.
    let query = Query {
        text: "name:ledger OR name:xedge".into(),
        ..Default::default()
    };
    let ids = db
        .search(&query)
        .unwrap()
        .rows
        .into_iter()
        .map(|h| h.id)
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        page(&db, "name:ledger", "relevance", 0)
            .rows
            .into_iter()
            .map(|h| h.id)
            .collect::<Vec<_>>()
    );
    let p = page(&db, "name:ledger OR name:needle", "relevance", 0);
    assert_eq!(p.rows[0].size, 77);
    assert!(p.rows[0].name.contains("ledger-needle"));
    let mut ids = p.rows.iter().map(|h| h.id).collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), PAGE);
}

#[test]
fn clustered_ocr_skips_off_page_rows_and_does_not_survive_revocation() {
    let db = library(150, false);
    db.connection().execute_batch("UPDATE ocr_config SET enabled=1,scans=1;
        INSERT INTO ocr_roots VALUES(1);
        INSERT INTO ocr_jobs(file) SELECT id FROM files;
        INSERT INTO recognized(rowid,body) SELECT id,'first'||char(12)||'marker'||size||' orange badge' FROM files;").unwrap();
    let q = "ocr:orange name:ledger";
    for offset in [0, 60] {
        let p = page(&db, q, "recent", offset);
        assert!(!p.rows.is_empty());
        for h in p.rows {
            assert!(h.ocr_match);
            assert_eq!(h.page, Some(2));
            assert!(h.snippet.unwrap().contains(&format!("marker{} ", h.size)));
        }
    }
    db.connection()
        .execute_batch("DELETE FROM ocr_jobs; UPDATE ocr_config SET enabled=0;")
        .unwrap();
    assert!(page(&db, q, "recent", 0).rows.is_empty());
    assert_eq!(page(&db, "content:shared", "recent", 0).rows.len(), PAGE);
}
