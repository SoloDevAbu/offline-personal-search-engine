//! Reuse metadata expressions and bounded postings without mixing model spaces.
use super::{meaning::Domain, *};
use rusqlite::{Result, Transaction};
use semantic::{
    similarity,
    visual::{PROFILE, Vector},
};

pub fn store_image(
    tx: &Transaction<'_>,
    job: i64,
    file: i64,
    vector: Option<&Vector>,
) -> Result<bool> {
    let status = if vector.is_some() {
        "Indexed"
    } else {
        "Unavailable"
    };
    if tx.execute(
        "UPDATE visual_jobs SET status=?,embedding=? WHERE job=? AND file=? AND status='Pending'
      AND EXISTS(SELECT 1 FROM visual_owners WHERE file=visual_jobs.file)",
        rusqlite::params![status, vector.map(|v| v.as_slice()), job, file],
    )? == 0
    {
        return Ok(false);
    }
    if let Some(v) = vector {
        Domain::Visual.post(tx, file, v)?
    }
    Ok(true)
}

pub fn visual_search(
    db: &Database,
    query: Meaning,
    description: Option<&Vector>,
    seed: Option<i64>,
    offset: u32,
    stop: &impl Fn() -> bool,
) -> Result<Page> {
    let tx = db.connection().unchecked_transaction()?;
    search_in(&tx, query, description, seed, offset, stop)
}

pub(super) fn search_in(
    tx: &Transaction<'_>,
    query: Meaning,
    description: Option<&Vector>,
    seed: Option<i64>,
    offset: u32,
    stop: &impl Fn() -> bool,
) -> Result<Page> {
    let start = Instant::now();
    let count: usize = tx.query_row(
        "SELECT indexed FROM visual_config WHERE state!='Off' AND profile=?",
        [PROFILE],
        |r| r.get(0),
    )?;
    let target=match (seed,description){
       (Some(id),None)=>tx.query_row("SELECT embedding FROM visual_jobs WHERE file=? AND embedding IS NOT NULL AND EXISTS(SELECT 1 FROM visual_owners WHERE file=visual_jobs.file)",[id],|r|r.get::<_,Vec<u8>>(0))?.try_into().map_err(|_|rusqlite::Error::InvalidQuery)?,
       (None,Some(v))=>*v,
       _=>return Err(rusqlite::Error::InvalidQuery)
    };
    let mut plan = plan::Plan::default();
    plan.by_file = true;
    let predicate = plan.predicate(&query.filter);
    let source = if count > 4096 {
        let ids = match Domain::Visual.narrow(tx, &query.filter)? {
            Some(ids) => ids,
            None => Domain::Visual.shortlist(tx, &target, count, stop)?,
        };
        format!(
            "v.file IN (SELECT value FROM json_each({})) AND ",
            plan.bind(meaning::id_array(&ids))
        )
    } else {
        String::new()
    };
    #[cfg(feature = "vector-timing")]
    let candidates = start.elapsed();
    #[cfg(feature = "vector-timing")]
    let mut scoring = std::time::Duration::ZERO;
    #[cfg(feature = "vector-timing")]
    let timing = meaning::MEASURE.get();
    let files = if predicate == "1" {
        ""
    } else {
        "CROSS JOIN files ON files.id=v.file"
    };
    let mut stmt = tx.prepare_cached(&format!(
        "SELECT v.file,v.job,v.embedding FROM visual_jobs v INDEXED BY visual_ready
        {files} WHERE {source} v.embedding IS NOT NULL
        AND EXISTS(SELECT 1 FROM visual_owners WHERE file=v.file) AND ({predicate}) LIMIT 4096"
    ))?;
    let mut rows = stmt.query(params_from_iter(plan.args))?;
    let mut scored = Vec::new();
    while let Some(row) = rows.next()? {
        if stop() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let id: i64 = row.get(0)?;
        if Some(id) == seed {
            continue;
        }
        let blob = row
            .get_ref(2)?
            .as_blob()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        #[cfg(feature = "vector-timing")]
        let tick = timing.then(Instant::now);
        let score = similarity(
            &target,
            blob.try_into().map_err(|_| rusqlite::Error::InvalidQuery)?,
        );
        #[cfg(feature = "vector-timing")]
        if let Some(tick) = tick {
            scoring += tick.elapsed();
        }
        if score >= if seed.is_some() { 0.55 } else { 0.20 } {
            scored.push((score, id, row.get::<_, i64>(1)?));
        }
    }
    scored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let more = scored.len() > offset as usize + PAGE;
    #[cfg(feature = "vector-timing")]
    let ranked = start.elapsed();
    let mut hits = Vec::new();
    let mut lookup = tx.prepare_cached(
        "SELECT id,path,category,size,created,modified,status FROM files WHERE id=?",
    )?;
    for (score, id, job) in scored.into_iter().skip(offset as usize).take(PAGE) {
        let mut hit = lookup.query_row([id], read_hit)?;
        hit.similarity = Some(score);
        hit.visual_job = Some(job);
        hits.push(hit);
    }
    crate::images::load(tx, &mut hits)?;
    if !hits.is_empty() && ocr_active(tx)? {
        recognized_hits(tx, &mut hits, &[], false)?
    }
    #[cfg(feature = "vector-timing")]
    if timing {
        meaning::PHASES.set(Some(
            [
                candidates,
                ranked - candidates - scoring,
                scoring,
                start.elapsed() - ranked,
            ]
            .map(|d| d.as_secs_f64() * 1e3),
        ));
    }
    Ok(Page {
        notes: vec![],
        fusion_ms: 0.,
        rows: hits,
        more,
        ms: start.elapsed().as_secs_f64() * 1000.,
        terms: vec![],
        corrections: vec![],
        interpretation: query.interpretation,
    })
}
