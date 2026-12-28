use chrono::{Local, TimeZone};
use storage::{
    Database, Entry, save,
    search::{Query, Scope},
};
fn db() -> Database {
    let d = Database::open(std::path::Path::new(":memory:")).unwrap();
    d.connection()
        .execute_batch("INSERT INTO locations(root,anchor) VALUES(x'31','test'),(x'32','test')")
        .unwrap();
    d
}
fn add(d: &mut Database, name: &str, body: &str, size: i64, day: i64, created: Option<i64>) -> i64 {
    let tx = d.transaction().unwrap();
    let id = save(
        &tx,
        &Entry {
            image: None,
            path: format!("/LibraryNotes/{name}").into(),
            category: if name.ends_with(".png") {
                "image"
            } else {
                "document"
            },
            size,
            created,
            stamp: day * 1_000_000_000,
            identity: name.into(),
            status: "Indexed".into(),
            text: (!body.is_empty()).then(|| body.to_owned()),
        },
    )
    .unwrap();
    tx.execute(
        "INSERT INTO links VALUES(?,?)",
        (if name.contains("Client/") { 2 } else { 1 }, id),
    )
    .unwrap();
    tx.commit().unwrap();
    id
}
fn ids(d: &Database, q: &str) -> Vec<i64> {
    d.search(&Query {
        text: q.into(),
        ..Default::default()
    })
    .unwrap()
    .rows
    .into_iter()
    .map(|h| h.id)
    .collect()
}
fn set(d: &Database, q: &str) -> Vec<i64> {
    let mut v = ids(d, q);
    v.sort();
    v
}
#[test]
fn fields_grouping_and_literal_operators() {
    let mut d = db();
    for (n, b) in [
        ("Projects/Client/Annual Report.pdf", ""),
        ("invoice.txt", "payment distributed systems"),
        ("invoice draft.txt", "distributed and systems"),
        ("receipt.png", ""),
        ("Résumé OR.md", "invoice OR"),
        ("plan (final).txt", ""),
        ("other.txt", "receipt draft"),
    ] {
        add(&mut d, n, b, 42, 0, None);
    }
    for (q, expected) in [
        ("invoice AND payment", vec![2]),
        ("invoice OR receipt -draft", vec![2, 3, 4, 5]),
        ("(invoice OR receipt) NOT draft", vec![2, 4, 5]),
        ("(invoice OR receipt) ext:pdf", vec![]),
        ("(ext:jpg OR ext:png) -screenshot", vec![4]),
        ("NOT (invoice OR receipt)", vec![1, 6]),
        ("NOT NOT invoice", vec![2, 3, 5]),
        ("name:\"annual report\"", vec![1]),
        ("name:invoice ext:txt,md type:document,image", vec![2, 3]),
        ("type:document,image -type:document", vec![4]),
        ("(path:Projects/Client OR location:2) ext:pdf", vec![1]),
        (r#"path:"projects\client""#, vec![1]),
        ("content:\"distributed systems\"", vec![2]),
        ("content:invoice", vec![5]),
        ("name:résumé", vec![5]),
        ("\"OR\"", vec![5]),
        (r"plan \(final\)", vec![6]),
        (r#""' OR 1=1 --""#, vec![]),
        ("content:\"*\"", vec![]),
        ("name:re OR (ext:pdf AND NOT location:1)", vec![1, 4]),
        ("name:invoice -content:draft", vec![2, 3]),
    ] {
        assert_eq!(set(&d, q), expected, "{q}")
    }
    for (scope, n) in [
        (Scope::Name, 2),
        (Scope::Content, 1),
        (Scope::Path, 0),
        (Scope::All, 3),
    ] {
        let page = d
            .search(&Query {
                text: "invoice".into(),
                scope,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.rows.len(), n)
    }
}
#[test]
fn civil_days_and_byte_boundaries() {
    let mut d = db();
    let time = |day| {
        Local
            .with_ymd_and_hms(2026, 3, day, 0, 0, 0)
            .earliest()
            .unwrap()
            .timestamp()
    };
    for (i, (s, t)) in [
        (0, time(8) - 1),
        (1024, time(8)),
        (1 << 20, time(9) - 1),
        (50 << 20, time(9)),
        ((50 << 20) + 1, time(10)),
    ]
    .into_iter()
    .enumerate()
    {
        add(&mut d, &format!("{i}.txt"), "", s, t, (i != 2).then_some(t));
    }
    for (q, expected) in [
        ("modified:2026-03-08", vec![2, 3]),
        ("created:2026-03-08", vec![2]),
        ("created:>=2026-03-08", vec![2, 4, 5]),
        ("modified:<2026-03-08", vec![1]),
        ("modified:<=2026-03-08", vec![1, 2, 3]),
        ("modified:>2026-03-08", vec![4, 5]),
        ("modified:2026-03-08..2026-03-09", vec![2, 3, 4]),
        ("size:0B", vec![1]),
        ("size:>=1MB", vec![3, 4, 5]),
        ("size:<=1KB", vec![1, 2]),
        ("size:1MB..50MB", vec![3, 4]),
        ("created:2026-03-07..2026-03-10", vec![1, 2, 4, 5]),
    ] {
        assert_eq!(set(&d, q), expected, "{q}")
    }
}
#[test]
fn ranked_buckets_and_paging() {
    let mut d = db();
    for name in [
        "report",
        "report.md",
        "report-2026.md",
        "daily_report.md",
        "myreport.txt",
        "notes.txt",
        "report/readme.txt",
    ] {
        add(
            &mut d,
            name,
            if name == "notes.txt" { "report" } else { "" },
            10,
            0,
            None,
        );
    }
    assert_eq!(ids(&d, "report"), vec![1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(ids(&d, "name:report"), vec![1, 2, 3, 4, 5]);
    assert_eq!(ids(&d, "report OR daily")[0], 1);
    assert_eq!(ids(&d, "report OR daily")[2], 4);
    assert_eq!(ids(&d, "name:report -daily"), vec![1, 2, 3, 5]);
    let mut expected = vec![];
    for i in 0..201 {
        let name = format!("{}-{i}.txt", if i % 2 == 0 { "alpha" } else { "beta" });
        let id = add(
            &mut d,
            &name,
            if i % 3 == 0 { "green" } else { "red" },
            i,
            0,
            None,
        );
        if (i % 2 == 0 || i % 3 == 0) && !(20..=49).contains(&i) {
            expected.push(id)
        }
    }
    expected.reverse();
    let mut all = vec![];
    for offset in [0, 60, 120] {
        let page = d
            .search(&Query {
                text: "(name:alpha OR content:green) -size:20..49".into(),
                sort: "size".into(),
                offset,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.more, expected.len() > offset as usize + 60);
        all.extend(page.rows.iter().map(|r| r.id));
    }
    assert_eq!(all, expected);
}

#[test]
fn typo_hints_use_only_matching_filenames() {
    let mut d = db();
    for name in [
        "invoice.pdf",
        "presentation.md",
        "dashboard.png",
        "receipt.pdf",
    ] {
        add(&mut d, name, "", 10, 0, None);
    }
    let hint = |s: &str| {
        let p = d
            .search(&Query {
                text: s.into(),
                ..Default::default()
            })
            .unwrap();
        assert!(p.rows.is_empty());
        p.corrections
    };
    assert_eq!(hint("inovice"), ["invoice"]);
    assert_eq!(hint("name:presntation ext:md"), ["presentation"]);
    assert_eq!(hint("dashbord"), ["dashboard"]);
    for s in [
        "\"inovice\"",
        "inovice ext:png",
        "content:inovice",
        "inovice location:2",
        "name:inovice -invoice",
    ] {
        assert!(hint(s).is_empty())
    }
    assert_eq!(d.extensions().unwrap(), ["md", "pdf", "png"]);
    assert!(
        d.search(&Query {
            text: "invoice".into(),
            ..Default::default()
        })
        .unwrap()
        .corrections
        .is_empty()
    );
}

#[test]
fn disjoint_stream_matches_reference_including_cross_field_duplicates() {
    let mut d = db();
    let mut expected = vec![];
    for i in 0..224 {
        let name = match i % 4 {
            0 => "report",
            1 => "proposal",
            2 => "minutes",
            _ => "archive",
        };
        let body = if i % 5 == 0 { "budget" } else { "other" };
        let id = add(&mut d, &format!("{name}{i}.md"), body, i, 0, None);
        if i >= 10 && (i % 4 < 2 || i % 5 == 0) {
            expected.push(id)
        }
    }
    let mut seen = vec![];
    for offset in (0..expected.len()).step_by(60) {
        let p = d
            .search(&Query {
                text: "(name:report OR name:proposal OR content:budget) size:>=10".into(),
                offset: offset as u32,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(p.more, expected.len() > offset + 60);
        seen.extend(p.rows.iter().map(|r| r.id));
    }
    seen.sort();
    assert_eq!(seen, expected);
    assert_eq!(
        ids(&d, "name:proposal OR name:report"),
        ids(&d, "name:report OR name:proposal")
    );
    assert_eq!(ids(&d, "NOT NOT report"), ids(&d, "report"));
}
#[test]
fn content_rank_and_explicit_sort_obey_different_priorities() {
    let mut d = db();
    add(&mut d, "first.md", "orchard orchard orchard", 1, 1, None);
    add(&mut d, "second.md", "orchard trees bloom", 2, 2, None);
    assert_eq!(ids(&d, "content:orchard"), vec![1, 2]);
    let page = d
        .search(&Query {
            text: "content:orchard".into(),
            sort: "recent".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.rows[0].id, 2);
    assert_eq!(
        page.rows[1].snippet.as_deref(),
        Some("orchard orchard orchard")
    );
}

#[test]
fn interpreted_search_uses_the_same_plans_and_boundaries() {
    let mut d = db();
    let at = |day, h| {
        Local
            .with_ymd_and_hms(2026, 12, day, h, 0, 0)
            .single()
            .unwrap()
            .timestamp()
    };
    let cutoff = at(28, 17);
    let a = add(&mut d, "invoice.pdf", "", 10, cutoff, None);
    let b = add(&mut d, "receipt.pdf", "", 10, cutoff + 1, Some(cutoff));
    add(&mut d, "other.png", "", 10, at(29, 0), None);
    let query = |s: &str| {
        let mut q = Query {
            text: s.into(),
            ..Default::default()
        };
        q.dates.reference = Some(at(29, 12));
        q
    };
    for (words, iso, expected) in [
        (
            "PDFs created yesterday",
            "ext:pdf created:2026-12-28",
            vec![b],
        ),
        (
            "(invoice OR receipt) from yesterday",
            "(invoice OR receipt) modified:2026-12-28",
            vec![a, b],
        ),
        ("photos taken today", "type:image taken:2026-12-29", vec![]),
        (
            "PDFs yesterday modified:today",
            "ext:pdf modified:2026-12-28 modified:2026-12-29",
            vec![],
        ),
    ] {
        let q = query(words);
        assert_eq!(d.explain(&q).unwrap(), d.explain(&query(iso)).unwrap());
        let mut got = d
            .search(&q)
            .unwrap()
            .rows
            .into_iter()
            .map(|h| h.id)
            .collect::<Vec<_>>();
        got.sort();
        assert_eq!(got, expected, "{words}");
    }
    let p = d.search(&query("yesterday after 5 PM")).unwrap();
    assert_eq!(p.rows.len(), 1);
    assert_eq!(p.rows[0].id, b);
    for i in 0..61 {
        add(&mut d, &format!("extra{i}.txt"), "", 10, at(29, 1), None);
    }
    let mut q = query("today");
    let p = d.search(&q).unwrap();
    assert!(p.more);
    q.offset = 60;
    q.dates.reference = Some(p.interpretation.unwrap().reference);
    let last = d.search(&q).unwrap();
    assert_eq!(last.rows.len(), 2);
    assert!(
        !last
            .rows
            .iter()
            .any(|h| p.rows.iter().any(|first| first.id == h.id))
    );
}

#[test]
fn date_prefilter_preserves_prefix_order_and_falls_back_when_broad() {
    let mut d = db();
    let stamp = Local
        .with_ymd_and_hms(2025, 12, 12, 10, 0, 0)
        .unwrap()
        .timestamp();
    for i in 0..130 {
        add(&mut d, &format!("report {i:04}.pdf"), "", 1, stamp, None);
    }
    add(&mut d, "report 0000.txt", "", 1, stamp, None);
    add(&mut d, "report 0001a.pdf", "", 1, stamp - 86400 * 40, None);
    let mut q = Query {
        text: "name:report PDFs edited December 2025".into(),
        ..Default::default()
    };
    let uses_filter = |db: &Database, q: &Query| {
        db.explain(q)
            .unwrap()
            .iter()
            .any(|line| line.contains("COVERING INDEX extension"))
    };
    assert!(uses_filter(&d, &q));
    let page = |db: &Database, q: &Query| {
        db.search(q)
            .unwrap()
            .rows
            .into_iter()
            .map(|h| h.name)
            .collect::<Vec<_>>()
    };
    for offset in [0, 60, 120] {
        q.offset = offset;
        assert_eq!(
            page(&d, &q),
            (offset..(offset + 60).min(130))
                .map(|i| format!("report {i:04}.pdf"))
                .collect::<Vec<_>>()
        );
    }
    // Populate metadata only outside the prefix so the probe exceeds its cap.
    d.connection()
        .execute(
            "WITH RECURSIVE nums(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM nums WHERE i<8200)
        INSERT INTO files(path,name,parent,ext,category,size,modified,stamp,identity,indexed,status)
        SELECT cast(i as blob),'ignored.pdf','','pdf','document',0,?,0,'',0,'Indexed' FROM nums",
            [stamp],
        )
        .unwrap();
    assert!(!uses_filter(&d, &q));
    assert_eq!(page(&d, &q).len(), 10);
    q.text = "name:report (ext:txt OR ext:pdf) modified December 2025".into();
    assert!(!uses_filter(&d, &q));
    assert_eq!(page(&d, &q).len(), 11);
}

#[test]
fn smart_ranked_tail_permissions_and_optional_providers() {
    let mut d = db();
    let id = add(
        &mut d,
        "Kite report.txt",
        "a yellow kite rises",
        42,
        100,
        None,
    );
    let alternative = add(&mut d, "Sky.txt", "wind and clouds", 28, 100, None);
    for i in 0..142 {
        add(&mut d, &format!("{i}.txt"), "a yellow kite", 12, 100, None);
    }
    let query = |s: &str| Query {
        smart: true,
        text: s.into(),
        ..Default::default()
    };
    let precise = |q: &Query| {
        d.smart(
            q,
            |_| panic!("unexpected MiniLM"),
            |_| panic!("unexpected TinyCLIP"),
            &|| false,
        )
        .unwrap()
    };
    assert_eq!(precise(&query("yellow kite")).rows.len(), 60);
    let c = d.connection();
    c.execute(
        "UPDATE sem_config SET state='Running',profile=?",
        [semantic::PROFILE],
    )
    .unwrap();
    c.execute("INSERT INTO sem_roots VALUES(1)", []).unwrap();
    let v = [16u8; 384];
    let tx = c.unchecked_transaction().unwrap();
    for f in [id, alternative] {
        tx.execute("INSERT INTO sem_jobs(file,ocr) VALUES(?,0)", [f])
            .unwrap();
        let job = tx.last_insert_rowid();
        for (a, b) in [(0, 4), (5, 10)] {
            storage::search::store_vector(&tx, job, a, b, &v).unwrap();
        }
    }
    tx.commit().unwrap();
    for text in [
        "Kite report.txt",
        "ext:txt",
        "yellow AND kite",
        "\"yellow kite\"",
        "kite -yellow",
        "content:kite",
        "(kite OR clouds)",
    ] {
        let hits = precise(&query(text));
        assert_eq!(
            hits.rows.iter().map(|h| h.id).collect::<Vec<_>>(),
            ids(&d, text)
        );
    }
    let degraded = d
        .smart(&query("yellow kite"), |_| None, |_| None, &|| false)
        .unwrap();
    assert!(degraded.notes.iter().any(|n| n.contains("unavailable")));
    assert!(!degraded.rows.is_empty());
    let search = |q: &Query| d.smart(q, |_| Some(v), |_| None, &|| false).unwrap();
    let top = search(&query("yellow kite"));
    assert!(top.rows.iter().any(|h| h.id == alternative));
    assert!(search(&query("yellow kite path:elsewhere")).rows.is_empty());
    let both = search(&query("kite rises"));
    assert!(both.rows[0].evidence.contains(&"Similar meaning"));
    assert!(both.rows[0].evidence.contains(&"Document content"));
    let all = || {
        let mut list = vec![];
        let mut q = query("yellow kite");
        loop {
            let page = search(&q);
            list.extend(page.rows.into_iter().map(|h| h.id));
            if !page.more {
                break;
            }
            q.offset += 60;
            assert!(q.offset < 200);
        }
        list
    };
    let mut found = all();
    assert_eq!(found, all());
    assert_eq!(found.len(), 144);
    found.sort();
    found.dedup();
    assert_eq!(found.len(), 144);
}
