//! Supplemental probes on the disposable vector fixture after all ranked
//! workloads. No model inference, no persistent data or cache invalidation.
use super::{Database, Instant, Path, Query, series};
use storage::search::{Meaning, semantic_prompt, store_vector, visual_search};

pub fn run(path: &Path, count: usize, repeats: usize) {
    let mut db = Database::open(path).unwrap();
    let read = |sql| {
        db.connection()
            .query_row(sql, [], |r| r.get::<_, Vec<u8>>(0))
            .unwrap()
    };
    let text = read("SELECT embedding FROM sem_vectors WHERE id=1")
        .try_into()
        .unwrap();
    let image = read("SELECT embedding FROM visual_jobs WHERE file=2")
        .try_into()
        .unwrap();
    Meaning::time_vectors(true);
    for (kind, visual, constraint) in [
        ("text", false, ""),
        ("image", true, ""),
        (
            "selectiveText",
            false,
            "ext:txt modified:2023-11-14..2023-11-16",
        ),
        (
            "selectiveImage",
            true,
            "ext:jpg modified:2023-11-14..2023-11-16",
        ),
    ] {
        let mut stages: [Vec<f64>; 6] = Default::default();
        let query = Query {
            text: format!("illustrated book {constraint}"),
            visual,
            semantic: !visual,
            ..Default::default()
        };
        for _ in 0..repeats {
            let t = Instant::now();
            let prompt = semantic_prompt(&query).unwrap();
            stages[0].push(t.elapsed().as_secs_f64() * 1e3);
            let page = if visual {
                visual_search(&db, prompt, Some(&image), None, 0, &|| false)
            } else {
                prompt.search(&db, &text, 0, &|| false)
            }
            .unwrap();
            assert_eq!(page.rows[0].id, if visual { 2 } else { 1 });
            for (s, v) in stages[1..].iter_mut().zip(Meaning::take_timings().unwrap()) {
                s.push(v);
            }
            let t = Instant::now();
            std::hint::black_box(serde_json::to_vec(&page).unwrap());
            stages[5].push(t.elapsed().as_secs_f64() * 1e3);
        }
        for (label, values) in [
            "Parse",
            "Candidates",
            "FilterRank",
            "Cosine",
            "Hydrate",
            "Serialize",
        ]
        .into_iter()
        .zip(stages)
        {
            series(&format!("{kind}{label}"), &values);
        }
    }
    Meaning::time_vectors(false);
    if count == 100_000 {
        dense(&mut db, repeats);
    }
}

// Force collisions across 4,609 near-duplicate passages in an otherwise
// mixed library. Evaluate the exact top ten including stable file-ID ties.
fn dense(db: &mut Database, repeats: usize) {
    let tx = db.transaction().unwrap();
    let target: semantic::Vector = std::array::from_fn(|i| (i.wrapping_mul(7919) % 251) as u8);
    let mut duplicate = target;
    duplicate[0] = 30;
    for job in 1..=4609 {
        store_vector(
            &tx,
            job,
            14,
            18,
            if job == 4609 { &target } else { &duplicate },
        )
        .unwrap();
    }
    tx.commit().unwrap();
    let mut expected: std::collections::HashMap<i64, f32> = Default::default();
    let mut stmt = db
        .connection()
        .prepare("SELECT file,embedding FROM sem_vectors JOIN sem_jobs USING(job)")
        .unwrap();
    let mut rows = stmt.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let vector = row
            .get_ref(1)
            .unwrap()
            .as_blob()
            .unwrap()
            .try_into()
            .unwrap();
        let score = semantic::similarity(&target, vector);
        let entry = expected.entry(row.get(0).unwrap()).or_insert(score);
        *entry = score.max(*entry);
    }
    let mut exact = expected.into_iter().collect::<Vec<_>>();
    exact.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut timings = Vec::new();
    for _ in 0..repeats {
        let prompt = semantic_prompt(&Query {
            text: "book".into(),
            semantic: true,
            ..Default::default()
        })
        .unwrap();
        let page = prompt.search(db, &target, 0, &|| false).unwrap();
        assert_eq!(
            page.rows.iter().take(10).map(|h| h.id).collect::<Vec<_>>(),
            exact.iter().take(10).map(|r| r.0).collect::<Vec<_>>()
        );
        timings.push(page.ms);
    }
    series("denseTopTen", &timings);
}
