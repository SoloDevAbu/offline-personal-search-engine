//! Bounded multi-probe cosine search. SQLite owns both the vectors and
//! locality-sensitive postings, with the same snapshot as metadata and text.
use super::*;
use parser::{Expr, Filter};
use rusqlite::{Connection, Result, Transaction, params};
use semantic::{Vector, similarity};
use std::collections::HashMap;

const EXACT: usize = 4096;
const TABLES: usize = 16;
const UNSUPPORTED: &str = "Use one description with metadata filters. Switch to Keywords for Boolean text, field scopes or custom sorting.";

pub struct Meaning {
    pub prompt: String,
    pub(super) filter: Expr,
    pub(super) interpretation: Option<Interpretation>,
}
fn metadata(e: &Expr, visual: bool) -> bool {
    match e {
        Expr::Meta(Filter::Colors(_)) => visual,
        Expr::Meta(_) => true,
        Expr::Text(t) => t.field == Scope::Path,
        Expr::Not(v) => metadata(v, visual),
        Expr::Or(v) | Expr::And(v) => v.iter().all(|e| metadata(e, visual)),
    }
}
pub fn semantic_prompt(q: &Query) -> std::result::Result<Meaning, String> {
    if q.scope != Scope::All || !matches!(q.sort.as_str(), "" | "relevance") {
        return Err(UNSUPPORTED.into());
    }
    let (expr, interpretation) = parser::parse(q)?;
    let mut leaves = vec![];
    expr.conjuncts(&mut leaves);
    let mut words = vec![];
    let mut filters = vec![];
    for leaf in leaves {
        match leaf {
            Expr::Text(t) if t.field == Scope::All => words.push(t.text.as_str()),
            e if metadata(e, q.visual) => filters.push(e.clone()),
            _ => return Err(UNSUPPORTED.into()),
        }
    }
    if q.similar.is_some() && (!q.visual || !words.is_empty()) {
        return Err("Clear the image reference before entering a description.".into());
    }
    if words.is_empty() && q.similar.is_none() {
        return Err(
            "Describe what you want to find, or switch to Keywords for filters alone.".into(),
        );
    }
    Ok(Meaning {
        prompt: words.join(" "),
        filter: Expr::And(filters),
        interpretation,
    })
}

// Two signed Hadamard rotations spread dimensions across independent bands.
// No training set, random OS state or persistent in-memory graph.
fn project(v: &[u8]) -> [i32; 512] {
    let mut x = [0i32; 512];
    for (p, &n) in x.iter_mut().zip(v) {
        *p = n as i8 as i32;
    }
    let mut seed = 0xe1a73c15u32;
    for _ in 0..2 {
        for p in &mut x {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            if seed & 1 != 0 {
                *p = -*p;
            }
        }
        for power in 0..9 {
            let n = 1 << power;
            for block in x.chunks_exact_mut(n * 2) {
                let (a, b) = block.split_at_mut(n);
                for (i, j) in a.iter_mut().zip(b) {
                    (*i, *j) = (*i + *j, *i - *j);
                }
            }
        }
    }
    x
}
fn code(i: usize, band: &[i32]) -> usize {
    band.iter()
        .fold(i, |bits, &v| (bits << 1) | usize::from(v >= 0))
}
pub fn store_vector(
    tx: &Transaction<'_>,
    job: i64,
    start: usize,
    end: usize,
    v: &Vector,
) -> Result<()> {
    tx.prepare_cached("INSERT INTO sem_vectors(job,start,end,embedding) VALUES(?,?,?,?)")?
        .execute(params![job, start, end, &v[..]])?;
    let id = tx.last_insert_rowid();
    Domain::Text.post(tx, id, v)
}

#[derive(Clone, Copy)]
pub(super) enum Domain {
    Text,
    Visual,
}

impl Domain {
    pub(super) fn post(self, tx: &Transaction<'_>, id: i64, v: &[u8]) -> Result<()> {
        let mut insert = tx.prepare_cached(match self {
            Self::Text => "INSERT INTO sem_bands(code,chunk) VALUES(?,?)",
            Self::Visual => "INSERT INTO visual_bands(code,chunk) VALUES(?,?)",
        })?;
        for (i, band) in project(v).chunks_exact(16).take(TABLES).enumerate() {
            insert.execute((code(i, band), id))?;
        }
        Ok(())
    }

    pub(super) fn shortlist(
        self,
        db: &Connection,
        v: &[u8],
        count: usize,
        stop: &impl Fn() -> bool,
    ) -> Result<Vec<i64>> {
        let width = (count / 24).max(1).ilog2().clamp(5, 16) as usize;
        let span = 1usize << (16 - width);
        let mut votes = HashMap::<i64, u16>::new();
        let mut seek = db.prepare_cached(match self {
            Self::Text => "SELECT chunk FROM sem_bands WHERE code>=? AND code<? LIMIT 48",
            Self::Visual => "SELECT chunk FROM visual_bands WHERE code>=? AND code<? LIMIT 48",
        })?;
        for (i, band) in project(v).chunks_exact(16).take(TABLES).enumerate() {
            if stop() {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let base = code(i, band) / span * span;
            let mut bits = (0..width).collect::<Vec<_>>();
            bits.sort_unstable_by_key(|&b| (band[b].abs(), b));
            let flips = bits.iter().take(8).map(|b| 1 << (15 - b));
            for mask in std::iter::once(0)
                .chain(flips)
                .chain([(1 << (15 - bits[0])) | (1 << (15 - bits[1]))])
            {
                let key = base ^ mask;
                let mut rows = seek.query((key, key + span))?;
                while let Some(row) = rows.next()? {
                    *votes.entry(row.get(0)?).or_default() += if mask == 0 { 2 } else { 1 };
                }
            }
        }
        let mut ranked = votes.into_iter().collect::<Vec<_>>();
        ranked.sort_unstable_by_key(|&(id, n)| (std::cmp::Reverse(n), id));
        Ok(ranked.into_iter().take(EXACT).map(|(id, _)| id).collect())
    }

    // When one required indexed predicate is selective, score that complete
    // subset. Never scan an unbounded number of files to find enough vectors.
    pub(super) fn narrow(self, db: &Connection, filter: &Expr) -> Result<Option<Vec<i64>>> {
        use parser::Column;
        let mut leaves = Vec::new();
        filter.conjuncts(&mut leaves);
        for leaf in leaves {
            let mut plan = plan::Plan::default();
            let sql = match leaf {
                Expr::Meta(Filter::Range(column @ (Column::Width | Column::Taken), lo, hi)) => {
                    let field = if *column == Column::Width {
                        "width"
                    } else {
                        "taken"
                    };
                    let mut clauses = vec![];
                    if let Some(v) = lo {
                        clauses.push(format!("{field}>={}", plan.bind(*v)))
                    }
                    if let Some(v) = hi {
                        clauses.push(format!("{field}<={}", plan.bind(*v)))
                    }
                    if clauses.is_empty() {
                        continue;
                    }
                    format!("SELECT file FROM images WHERE {}", clauses.join(" AND "))
                }
                Expr::Meta(Filter::Feature(visual::Feature::Dimensions(w, h))) => format!(
                    "SELECT file FROM images WHERE width={} AND height={}",
                    plan.bind(*w),
                    plan.bind(*h)
                ),
                Expr::Meta(Filter::Location(id)) => {
                    format!("SELECT file FROM links WHERE location={}", plan.bind(*id))
                }
                Expr::Meta(
                    Filter::Extensions(_)
                    | Filter::Categories(_)
                    | Filter::Range(Column::Modified | Column::Size, _, _),
                ) => format!("SELECT id FROM files WHERE {}", plan.predicate(leaf)),
                _ => continue,
            };
            let ids = db
                .prepare(&format!("{sql} LIMIT 4097"))?
                .query_map(params_from_iter(plan.args), |r| r.get::<_, i64>(0))?
                .collect::<Result<Vec<_>>>()?;
            if ids.len() > EXACT {
                continue;
            }
            if matches!(self, Self::Visual) {
                return Ok(Some(ids));
            }
            let vars = vec!["?"; ids.len()].join(",");
            let chunks=db.prepare(&format!("SELECT v.id FROM sem_jobs j CROSS JOIN sem_vectors v ON v.job=j.job WHERE j.file IN ({vars}) LIMIT 4097"))?
               .query_map(params_from_iter(ids),|r|r.get(0))?.collect::<Result<Vec<_>>>()?;
            return Ok((chunks.len() <= EXACT).then_some(chunks));
        }
        Ok(None)
    }
}

impl Meaning {
    pub fn search(
        self,
        db: &Database,
        v: &Vector,
        offset: u32,
        stop: &impl Fn() -> bool,
    ) -> Result<Page> {
        let tx = db.connection().unchecked_transaction()?;
        self.search_in(&tx, v, offset, stop)
    }
    pub(super) fn search_in(
        self,
        tx: &Transaction<'_>,
        v: &Vector,
        offset: u32,
        stop: &impl Fn() -> bool,
    ) -> Result<Page> {
        let count = tx.query_row(
            "SELECT chunks FROM sem_config WHERE state!='Off' AND profile=?",
            [semantic::PROFILE],
            |r| r.get::<_, usize>(0),
        )?;
        self.retrieve(tx, v, offset, count, count > EXACT, stop)
    }
    fn retrieve(
        self,
        db: &Transaction<'_>,
        v: &Vector,
        offset: u32,
        count: usize,
        approx: bool,
        stop: &impl Fn() -> bool,
    ) -> Result<Page> {
        let now = Instant::now();
        let mut plan = plan::Plan::default();
        plan.by_file = true;
        let predicate = plan.predicate(&self.filter);
        let source = if approx {
            let ids = match Domain::Text.narrow(db, &self.filter)? {
                Some(ids) => ids,
                None => Domain::Text.shortlist(db, v, count, stop)?,
            };
            let list = ids
                .into_iter()
                .map(|id| plan.bind(id))
                .collect::<Vec<_>>()
                .join(",");
            format!("vectors.id IN ({list}) AND ")
        } else {
            String::new()
        };
        let mut best = HashMap::<i64, (f32, i64)>::new();
        // CROSS JOIN keeps the bounded vector candidates on the outside.
        let mut stmt = db.prepare(&format!(
            "SELECT files.id,vectors.id,vectors.embedding FROM sem_vectors vectors
     CROSS JOIN sem_jobs jobs ON jobs.job=vectors.job CROSS JOIN files ON files.id=jobs.file
     WHERE {source} ({predicate}) AND EXISTS(SELECT 1 FROM sem_owners s WHERE s.file=files.id
       AND (jobs.ocr=0 OR s.location IN (SELECT location FROM ocr_roots))) LIMIT 4096"
        ))?;
        let mut rows = stmt.query(params_from_iter(plan.args))?;
        while let Some(r) = rows.next()? {
            if stop() {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let blob = r
                .get_ref(2)?
                .as_blob()
                .map_err(|_| rusqlite::Error::InvalidQuery)?;
            let score = similarity(
                v,
                blob.try_into().map_err(|_| rusqlite::Error::InvalidQuery)?,
            );
            if score < 0.25 {
                continue;
            }
            let id: i64 = r.get(0)?;
            let chunk: i64 = r.get(1)?;
            let item = best.entry(id).or_insert((score, chunk));
            if score > item.0 || (score == item.0 && chunk < item.1) {
                *item = (score, chunk);
            }
        }
        let mut matches = best.into_iter().collect::<Vec<_>>();
        matches.sort_unstable_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.0.cmp(&b.0)));
        let more = matches.len() > offset as usize + PAGE;
        let mut hits = vec![];
        let mut lookup=db.prepare_cached("SELECT files.id,path,category,size,created,modified,status,v.start,v.end,j.ocr,
      CASE WHEN j.ocr THEN (SELECT body FROM recognized WHERE rowid=files.id) ELSE (SELECT body FROM docs WHERE rowid=files.id) END
      FROM sem_vectors v JOIN sem_jobs j ON j.job=v.job JOIN files ON files.id=j.file WHERE v.id=?")?;
        for (_, (score, chunk)) in matches.into_iter().skip(offset as usize).take(PAGE) {
            if stop() {
                return Err(rusqlite::Error::InvalidQuery);
            }
            hits.push(lookup.query_row([chunk], |row| {
                let mut hit = read_hit(row)?;
                let body: String = row.get(10)?;
                let start: usize = row.get(7)?;
                let end: usize = row.get(8)?;
                let excerpt = body.get(start..end).ok_or(rusqlite::Error::InvalidQuery)?;
                hit.similarity = Some(score);
                hit.ocr_match = row.get(9)?;
                set_excerpt(&mut hit, &body[..start], excerpt, &body[end..]);
                Ok(hit)
            })?);
        }
        crate::images::load(db, &mut hits)?;
        if !hits.is_empty() && ocr_active(db)? {
            recognized_hits(db, &mut hits, &[], false)?
        }
        Ok(Page {
            notes: vec![],
            fusion_ms: 0.,
            rows: hits,
            more,
            ms: now.elapsed().as_secs_f64() * 1e3,
            terms: vec![],
            corrections: vec![],
            interpretation: self.interpretation,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_probe_recall_against_exact_cosine() {
        let model =
            semantic::Model::load(std::path::Path::new("../../src-tauri/minilm.q8")).unwrap();
        let encode = |text: &str| model.embed(text, &|| false).unwrap();
        let mut queries = vec![];
        let mut vectors = vec![];
        for line in include_str!("../../../../fixtures/semantic/relevance.tsv").lines() {
            let mut fields = line.split('\t');
            queries.push(encode(fields.next().unwrap()));
            vectors.extend(fields.map(encode));
        }
        // Force approximate lookup. The negatives above are genuine competing
        // passages. Independent noise below exercises the candidate budget.
        let mut state = 117u32;
        vectors.extend((0..EXACT).map(|_| {
            std::array::from_fn(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
        }));
        let mut db = Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch("CREATE TABLE sem_bands(code INTEGER,chunk INTEGER,PRIMARY KEY(code,chunk)) WITHOUT ROWID;").unwrap();
        for (i, v) in vectors.iter().enumerate() {
            for (b, band) in project(v).chunks_exact(16).take(TABLES).enumerate() {
                tx.prepare_cached("INSERT INTO sem_bands VALUES(?,?)")
                    .unwrap()
                    .execute((code(b, band), i))
                    .unwrap();
            }
        }
        let mut same = 0;
        for v in &queries {
            let rank = |&a: &usize, &b: &usize| {
                similarity(v, &vectors[a]).total_cmp(&similarity(v, &vectors[b]))
            };
            let exact = (0..vectors.len()).max_by(rank);
            let ids = Domain::Text
                .shortlist(&tx, v, vectors.len(), &|| false)
                .unwrap();
            assert!(ids.len() <= EXACT);
            let ann = ids.into_iter().map(|i| i as usize).max_by(rank);
            same += usize::from(exact == ann);
        }
        println!("top-1 agreement {same}/{}", queries.len());
        assert!(same * 4 >= queries.len() * 3);
    }

    #[test]
    fn selective_constraints_before_ann() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE links(location INTEGER,file INTEGER);
        CREATE TABLE sem_jobs(job INTEGER,file INTEGER);
        CREATE TABLE sem_vectors(id INTEGER,job INTEGER);
        INSERT INTO links VALUES(2,177);
        INSERT INTO sem_jobs VALUES(99,177);
        INSERT INTO sem_vectors VALUES(101,99),(102,99);
        WITH RECURSIVE rows(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM rows WHERE i<5000)
        INSERT INTO links SELECT 1,i FROM rows;",
        )
        .unwrap();
        let inspect = |d: Domain, expr: &str| {
            let q = semantic_prompt(&Query {
                text: format!("a cat {expr}"),
                ..Default::default()
            })
            .unwrap();
            d.narrow(&db, &q.filter).unwrap()
        };
        assert_eq!(inspect(Domain::Text, "location:2"), Some(vec![101, 102]));
        assert_eq!(inspect(Domain::Visual, "location:2"), Some(vec![177]));
        assert_eq!(inspect(Domain::Visual, "location:1"), None);
        assert_eq!(inspect(Domain::Text, "(location:2 OR location:1)"), None);
    }

    #[test]
    fn visual_ann_vs_exact() {
        let clip =
            semantic::visual::Clip::load(std::path::Path::new("../../src-tauri/tinyclip.q8"))
                .unwrap();
        let mut db = Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch("CREATE TABLE visual_bands(code INTEGER,chunk INTEGER,PRIMARY KEY(code,chunk)) WITHOUT ROWID;").unwrap();
        let mut images = Vec::new();
        let mut queries = Vec::new();
        for (id, prompt) in include_str!("../../../../fixtures/visual/queries.txt")
            .lines()
            .enumerate()
        {
            let rgb = image::open(format!("../../fixtures/visual/{id}.png"))
                .unwrap()
                .resize_to_fill(224, 224, image::imageops::FilterType::CatmullRom)
                .to_rgb8();
            images.push(clip.image(&rgb, &|| false).unwrap());
            queries.push(clip.text(prompt, &|| false).unwrap());
        }
        let mut state = 117u32;
        images.extend((0..EXACT).map(|_| {
            std::array::from_fn(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
        }));
        for (id, v) in images.iter().enumerate() {
            Domain::Visual.post(&tx, id as i64, v).unwrap()
        }
        let mut same = 0;
        for v in &queries {
            let rank = |&a: &usize, &b: &usize| {
                similarity(v, &images[a]).total_cmp(&similarity(v, &images[b]))
            };
            let exact = (0..images.len()).max_by(rank);
            let ids = Domain::Visual
                .shortlist(&tx, v, images.len(), &|| false)
                .unwrap();
            assert!(ids.len() <= EXACT);
            let ann = ids.into_iter().map(|i| i as usize).max_by(rank);
            same += usize::from(exact == ann);
        }
        println!("Visual ANN top-1 agreement {same}/{}", queries.len());
        assert!(same * 4 >= queries.len() * 3);
    }
    #[test]
    fn visual_integrity_and_cancellation() {
        use semantic::visual::{BYTES, Clip};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("invalid");
        assert!(Clip::load(&path).is_err());
        std::fs::File::create(&path)
            .unwrap()
            .set_len(BYTES as u64)
            .unwrap();
        assert!(Clip::load(&path).is_err());
        let clip = Clip::load(std::path::Path::new("../../src-tauri/tinyclip.q8")).unwrap();
        assert!(clip.image(&vec![0; 224 * 224 * 3], &|| true).is_none());
        assert!(clip.text(&"cat ".repeat(80), &|| false).is_none());
    }
}
