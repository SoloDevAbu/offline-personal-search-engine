mod meaning;
mod pictures;
mod smart;
pub use meaning::{Meaning, semantic_prompt, store_vector};
pub use pictures::{store_image, visual_search};
mod parser;
mod plan;
mod suggest;
mod visual;
use super::{Database, path};
pub use parser::{DateEdit, DateOptions, Interpretation, Scope};
use rusqlite::{params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Serialize, Debug)]
pub struct Hit {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "visualJob")]
    pub visual_job: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similarity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<crate::images::Photo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ocr: Option<String>,
    #[serde(rename = "ocrMatch", skip_serializing_if = "std::ops::Not::not")]
    pub ocr_match: bool,
    pub id: i64,
    pub path: String,
    pub name: String,
    pub parent: String,
    pub category: String,
    pub size: i64,
    pub created: Option<i64>,
    pub modified: i64,
    pub status: String,
    pub snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched: Option<String>,
}
#[derive(Deserialize, Default, Clone, Debug)]
pub struct Query {
    #[serde(default)]
    pub smart: bool,
    #[serde(default)]
    pub semantic: bool,
    #[serde(default)]
    pub visual: bool,
    pub similar: Option<i64>,
    pub text: String,
    #[serde(default)]
    pub scope: Scope,
    pub sort: String,
    pub offset: u32,
    #[serde(default)]
    pub dates: DateOptions,
}
#[derive(Serialize, Debug)]
pub struct Page {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<&'static str>,
    #[serde(skip)]
    pub fusion_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpretation: Option<Interpretation>,
    pub rows: Vec<Hit>,
    pub more: bool,
    pub ms: f64,
    pub terms: Vec<String>,
    pub corrections: Vec<String>,
}
pub const PAGE: usize = 60;

fn quote(t: &str) -> String {
    format!("\"{}\"", t.replace('"', "\"\""))
}
// An ordered document-only page can skip postings before looking up paths.
// For other sorts, try a bounded prefix of the appropriate B-tree. Only a
// full page plus lookahead is conclusive. Otherwise use the general query.
// Both probes and the fallback share one WAL read snapshot.
fn ordered_page(
    db: &rusqlite::Connection,
    q: &Query,
    terms: &[String],
) -> rusqlite::Result<Option<Vec<i64>>> {
    if terms.is_empty()
        || terms.len() > 2
        || !terms
            .iter()
            .all(|t| t.len() >= 3 && t.bytes().all(|x| x.is_ascii_alphanumeric()))
    {
        return Ok(None);
    }
    let relevance = matches!(q.sort.as_str(), "" | "relevance");
    if relevance && terms.len() != 1 {
        return Ok(None);
    }
    let deep = relevance;
    if (deep && q.offset < 600) || (!deep && q.offset > 60) {
        return Ok(None);
    }
    let first = quote(&terms[0]);
    let in_names = db
        .prepare_cached("SELECT 1 FROM names WHERE names MATCH ? LIMIT 1")?
        .exists([&first])?;
    if deep {
        if in_names {
            return Ok(None);
        }
        let mut stmt = db.prepare_cached(
            "SELECT rowid FROM docs WHERE docs MATCH ? ORDER BY rowid DESC LIMIT ? OFFSET ?",
        )?;
        return stmt
            .query_map((&first, PAGE + 1, q.offset), |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()
            .map(Some);
    }
    let order = match q.sort.as_str() {
        "size" => "size DESC,id DESC",
        "recent" | "" | "relevance" => "modified DESC,id DESC",
        "oldest" => "modified,id",
        _ => return Ok(None),
    };
    // Bound work for sparse terms. FTS5 can intersect a narrow rowid
    // range in one pass when recent files have contiguous IDs.
    let mut ordered =
        db.prepare_cached(&format!("SELECT id FROM files ORDER BY {order} LIMIT 384"))?;
    let ids = ordered
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let needed = q.offset as usize + PAGE + 1;
    if ids.len() < needed {
        return Ok(None);
    }
    let min = *ids.iter().min().unwrap();
    let max = *ids.iter().max().unwrap();
    let mut matched = ids;
    for (i, term) in terms.iter().enumerate() {
        let pattern = quote(term);
        if max.abs_diff(min) < 4096 {
            let mut rows = std::collections::HashSet::new();
            let mut docs = db.prepare_cached(
                "SELECT rowid FROM docs WHERE docs MATCH ? AND rowid BETWEEN ? AND ?",
            )?;
            for id in docs.query_map((&pattern, min, max), |r| r.get::<_, i64>(0))? {
                rows.insert(id?);
            }
            // For explicit ordering, filename, parent and body are equivalent
            // witnesses. Recheck exact substrings as in the general predicate
            // because FTS trigram case folding can yield additional matches.
            if i > 0 || in_names {
                let mut files = db.prepare_cached(
                    "SELECT id FROM files WHERE id BETWEEN ?1 AND ?2
                     AND (instr(name,?3)>0 OR instr(parent,?3)>0)",
                )?;
                for id in files.query_map((min, max, term), |r| r.get::<_, i64>(0))? {
                    rows.insert(id?);
                }
            }
            matched.retain(|id| rows.contains(id));
        } else {
            if terms.len() > 1 {
                return Ok(None);
            }
            let mut stmt = db.prepare_cached(if in_names {
                "SELECT 1 FROM files WHERE id=?1 AND
                 (instr(name,?2)>0 OR instr(parent,?2)>0 OR
                 EXISTS(SELECT 1 FROM docs WHERE rowid=?1 AND docs MATCH ?3))"
            } else {
                "SELECT 1 FROM docs WHERE rowid=?1 AND docs MATCH ?3"
            })?;
            let mut hits = Vec::new();
            for id in matched {
                if stmt.exists((id, term, &pattern))? {
                    hits.push(id);
                }
                if hits.len() == needed {
                    break;
                }
            }
            matched = hits;
        }
        if matched.len() < needed {
            return Ok(None);
        }
    }
    Ok(Some(matched[q.offset as usize..needed].to_vec()))
}

impl Database {
    pub fn extensions(&self) -> rusqlite::Result<Vec<String>> {
        suggest::extensions(&self.0)
    }
    // Benchmark the actual generated SQLite plan with the same bound inputs.
    pub fn explain(&self, q: &Query) -> Result<Vec<String>, String> {
        let (expr, _) = parser::parse(q)?;
        let order = plan::ordering(q)?;
        let p = plan::compile(&self.0, q, &expr, order).map_err(|_| "Plan unavailable")?;
        self.0
            .prepare(&format!("EXPLAIN QUERY PLAN {}", p.sql))
            .map_err(|_| "Plan unavailable")?
            .query_map(params_from_iter(p.args), |row| row.get(3))
            .map_err(|_| "Plan unavailable")?
            .collect::<rusqlite::Result<_>>()
            .map_err(|_| "Plan unavailable".into())
    }
    pub fn search(&self, q: &Query) -> Result<Page, String> {
        let now = Instant::now();
        let (expr, interpretation) = parser::parse(q)?;
        let tx = self
            .0
            .unchecked_transaction()
            .map_err(|_| "Cannot read the search index")?;
        Self::keyword(&tx, q, expr, interpretation, now, &[])
    }

    fn keyword(
        tx: &rusqlite::Transaction<'_>,
        q: &Query,
        expr: parser::Expr,
        interpretation: Option<Interpretation>,
        now: Instant,
        exclude: &[i64],
    ) -> Result<Page, String> {
        let order = plan::ordering(q)?;
        let mut positive = vec![];
        expr.terms(&mut positive);
        let terms = positive.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
        let get = || -> rusqlite::Result<(Vec<Hit>, Vec<String>, bool)> {
            let active = ocr_active(tx)?;
            let ordered = if !exclude.is_empty() {
                None
            } else if active {
                plan::ordered_prefix(tx, q, &expr, order, active)?
            } else if let Some(plain) = expr.plain() {
                ordered_page(tx, q, &plain)?
            } else if let parser::Expr::Text(t) = &expr
                && t.field == Scope::Content
                && t.contents()
                && q.offset >= 600
                && matches!(q.sort.as_str(), "" | "relevance")
            {
                // Reaching this offset proves the small BM25 set cannot contain a page.
                Some(tx.prepare_cached("SELECT rowid FROM docs WHERE docs MATCH ? ORDER BY rowid DESC LIMIT ? OFFSET ?")?
                .query_map((quote(&t.text),PAGE+1,q.offset),|r|r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?)
            } else {
                plan::ordered_prefix(tx, q, &expr, order, active)?
            };
            let (sql, args) = if let Some(ids) = ordered {
                if ids.is_empty() {
                    return Ok((vec![], vec![], false));
                }
                let rows = (0..ids.len())
                    .map(|i| format!("({i},?)"))
                    .collect::<Vec<_>>()
                    .join(",");
                let args = ids.into_iter().map(Value::Integer).collect();
                (
                    format!(
                        "WITH page(pos,id) AS (VALUES {rows}) SELECT files.id,path,category,size,created,modified,status FROM page JOIN files USING(id) ORDER BY pos"
                    ),
                    args,
                )
            } else {
                let plan = plan::excluding(tx, q, &expr, order, exclude, active)?;
                (plan.sql, plan.args)
            };
            let mut stmt = tx.prepare_cached(&sql)?;
            let mut rows = stmt.query(params_from_iter(args))?;
            let mut hits = Vec::new();
            let mut more = false;
            while let Some(row) = rows.next()? {
                if hits.len() == PAGE {
                    more = true;
                    break;
                }
                hits.push(read_hit(row)?);
            }
            drop(rows);
            drop(stmt);
            crate::images::load(tx, &mut hits)?;
            // Retrieve all snippets in a single page-bounded FTS statement.
            let content = positive
                .iter()
                .filter(|t| t.contents() && t.field != Scope::Ocr)
                .map(|t| quote(&t.text))
                .collect::<Vec<_>>();
            if !hits.is_empty() && !content.is_empty() {
                let mut args = vec![Value::Text(content.join(" OR "))];
                let snippet = "snippet(docs,0,'','','…',14)";
                let excerpt = if terms.len() == 1
                    && terms[0].bytes().all(|b| b.is_ascii_alphanumeric())
                {
                    args.push(terms[0].clone().into());
                    format!(
                        "CASE WHEN length(CAST(body AS BLOB))>1024 AND instr(' '||lower(substr(body,1,140)), ' '||?2||' ')>0 THEN substr(body,1,160)||'…' ELSE {snippet} END"
                    )
                } else {
                    snippet.to_string()
                };
                // For common words highlight() can walk thousands of matches.
                // Prove an exact first-page token in a small prefix when possible.
                // Otherwise trust the FTS tokenizer for punctuation and Unicode.
                let mut index = std::collections::HashMap::new();
                let mut document_ids = Vec::new();
                let mut ids = Vec::new();
                for (i, h) in hits.iter().enumerate() {
                    args.push(h.id.into());
                    let param = format!("?{}", args.len());
                    if h.pages.is_some() || h.units.is_some() {
                        document_ids.push(param.clone())
                    }
                    ids.push(param);
                    index.insert(h.id, i);
                }
                let ids = ids.join(",");
                let mut literal = None;
                let excerpt = if document_ids.is_empty() {
                    excerpt
                } else {
                    let mut marked = "highlight(docs,0,char(1),char(2))".to_owned();
                    if let Some(t) = positive.iter().find(|t| {
                        t.contents()
                            && t.text.len() <= 100
                            && t.text
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b' ')
                    }) {
                        literal = Some(t.text.as_str());
                        args.push(format!(" {} ", t.text).into());
                        marked = format!(
                            "CASE WHEN instr(' '||lower(substr(body,1,256)),?{})>0 THEN char(3)||substr(body,1,512) ELSE {marked} END",
                            args.len()
                        );
                    }
                    format!(
                        "CASE WHEN rowid IN ({}) THEN {marked} ELSE {excerpt} END",
                        document_ids.join(",")
                    )
                };
                let selection = snippet_selection(&hits, &ids, &mut args);
                let mut stmt = tx.prepare_cached(&format!(
                    "SELECT rowid,{excerpt} FROM docs WHERE docs MATCH ?1 AND {selection}"
                ))?;
                let mut docs = stmt.query(params_from_iter(args))?;
                while let Some(row) = docs.next()? {
                    let i = index[&row.get::<_, i64>(0)?];
                    if hits[i].pages.is_some() || hits[i].units.is_some() {
                        document_excerpt(
                            &mut hits[i],
                            literal,
                            row.get_ref(1)?
                                .as_str()
                                .map_err(|_| rusqlite::Error::InvalidQuery)?,
                        );
                    } else {
                        hits[i].snippet =
                            Some(row.get::<_, String>(1)?.chars().take(300).collect());
                    }
                }
            }
            if active && !hits.is_empty() {
                let words = positive
                    .iter()
                    .filter(|t| t.contents())
                    .map(|t| quote(&t.text))
                    .collect::<Vec<_>>();
                let explicit = positive.iter().any(|t| t.field == Scope::Ocr);
                recognized_hits(tx, &mut hits, &words, explicit)?;
            }
            let corrections = if hits.is_empty() && q.offset == 0 {
                suggest::corrections(tx, &expr)?
            } else {
                vec![]
            };
            Ok((hits, corrections, more))
        };
        let (rows, corrections, more) = get().map_err(|_| "Search stopped or unavailable")?;
        Ok(Page {
            notes: vec![],
            fusion_ms: 0.,
            interpretation,
            rows,
            more,
            corrections,
            terms,
            ms: now.elapsed().as_secs_f64() * 1000.,
        })
    }
}

// Versioned document status fits schema 3. The local fingerprint never enters IPC.
fn document_status(raw: &str) -> (Option<u32>, Option<u32>, &str) {
    if raw.starts_with("IMG1|") {
        return (None, None, raw.rsplit('|').next().unwrap_or("Failed"));
    }
    if let Some(rest) = raw.strip_prefix("OFF1|") {
        let mut parts = rest.split('|');
        return (
            None,
            Some(
                parts
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_default(),
            ),
            parts.nth(1).unwrap_or("Failed"),
        );
    }
    let Some(rest) = raw.strip_prefix("PDF1|") else {
        return (None, None, raw);
    };
    let mut parts = rest.split('|');
    let pages = parts.next().and_then(|s| s.parse().ok()).filter(|&n| n > 0);
    (pages, None, parts.nth(1).unwrap_or("Failed"))
}

fn document_excerpt(hit: &mut Hit, literal: Option<&str>, marked: &str) {
    if let Some(prefix) = marked.strip_prefix('\x03')
        && let Some(word) = literal
        && let Some(at) = format!(" {} ", prefix.to_ascii_lowercase()).find(&format!(" {word} "))
    {
        let (before, after) = prefix.split_at(at);
        let (matched, rest) = after.split_at(word.len());
        return set_excerpt(hit, before, matched, rest);
    }

    let Some((before, after)) = marked.split_once('\x01') else {
        return;
    };
    let Some((matched, rest)) = after.split_once('\x02') else {
        return;
    };
    set_excerpt(hit, before, matched, rest);
}
fn set_excerpt(hit: &mut Hit, before: &str, matched: &str, rest: &str) {
    if hit.units.is_some() {
        if !matched.contains('\x0c') {
            hit.location = crate::office::locate(before, matched, rest);
        }
        let left = before.rsplit_once('\x04').map_or("", |(_, s)| s);
        let right = rest.split('\x0c').next().unwrap_or_default();
        let mut pieces = matched.split('\x0c');
        let mut visible = pieces.next().unwrap_or_default().to_string();
        for part in pieces {
            if let Some((_, text)) = part.split_once('\x04') {
                visible.push(' ');
                visible.push_str(text);
            }
        }
        return passage(hit, left, &visible, right);
    }
    let start = 1 + before.matches('\x0c').count() as u32;
    let end = start + matched.matches('\x0c').count() as u32;
    if hit.pages.is_some_and(|pages| end <= pages) {
        hit.page = Some(start);
        hit.through = (start != end).then_some(end);
    }
    let left = before.rsplit('\x0c').next().unwrap_or_default();
    let right = rest.split('\x0c').next().unwrap_or_default();
    passage(hit, left, matched, right)
}
fn passage(hit: &mut Hit, left: &str, matched: &str, right: &str) {
    let from = left.char_indices().rev().nth(79).map_or(0, |(i, _)| i);
    let text = left[from..]
        .chars()
        .chain(matched.chars())
        .chain(right.chars())
        .filter(|c| !matches!(c, '\x01' | '\x02'))
        .take(300)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>();
    hit.matched = Some(
        matched
            .chars()
            .take(220)
            .map(|c| if c.is_whitespace() { ' ' } else { c })
            .collect(),
    );
    hit.snippet = Some(text.trim().to_owned());
}

fn ocr_active(db: &rusqlite::Connection) -> rusqlite::Result<bool> {
    db.prepare_cached("SELECT enabled FROM ocr_config")?
        .query_row([], |r| r.get(0))
}

// FTS5 normally restarts its MATCH cursor for every rowid in an IN list.
// For clustered pages use a single bounded posting range and keep the exact
// membership test as a residual filter. Unary + disqualifies IN as a seek,
// without changing integer rowid comparisons. Sparse pages keep point seeks.
fn snippet_selection(hits: &[Hit], ids: &str, args: &mut Vec<Value>) -> String {
    let lo = hits.iter().map(|h| h.id).min().unwrap();
    let hi = hits.iter().map(|h| h.id).max().unwrap();
    if hits.len() >= 4 && hi.abs_diff(lo) <= 64 * hits.len() as u64 {
        args.extend([Value::Integer(lo), Value::Integer(hi)]);
        format!("+rowid IN ({ids}) AND rowid BETWEEN ? AND ?")
    } else {
        format!("rowid IN ({ids})")
    }
}

// Restrict highlighting to the current page. Only an excerpt crosses IPC.
fn recognized_hits(
    db: &rusqlite::Connection,
    hits: &mut [Hit],
    words: &[String],
    explicit: bool,
) -> rusqlite::Result<()> {
    let index = hits
        .iter()
        .enumerate()
        .map(|(i, h)| (h.id, i))
        .collect::<std::collections::HashMap<_, _>>();
    let ids = vec!["?"; hits.len()].join(",");
    let mut stmt = db.prepare_cached(&format!(
        "SELECT file,status FROM ocr_jobs WHERE file IN ({ids})"
    ))?;
    let mut rows = stmt.query(params_from_iter(index.keys()))?;
    while let Some(row) = rows.next()? {
        hits[index[&row.get::<_, i64>(0)?]].ocr = Some(row.get(1)?);
    }
    if words.is_empty() {
        return Ok(());
    }
    let mut args = vec![Value::Text(words.join(" OR "))];
    args.extend(index.keys().copied().map(Value::Integer));
    let selection = snippet_selection(hits, &ids, &mut args);
    let mut stmt=db.prepare_cached(&format!("SELECT rowid,highlight(recognized,0,char(1),char(2)) FROM recognized WHERE recognized MATCH ? AND {selection}"))?;
    let mut rows = stmt.query(params_from_iter(args))?;
    while let Some(row) = rows.next()? {
        let h = &mut hits[index[&row.get::<_, i64>(0)?]];
        if h.snippet.is_none() || explicit {
            h.ocr_match = true;
            h.page = None;
            h.through = None;
            document_excerpt(h, None, &row.get::<_, String>(1)?);
        }
    }
    Ok(())
}

/// Exercise the production parser independently of SQLite in the workload harness.
#[doc(hidden)]
pub fn interpret_dates(q: &Query) -> Result<Option<Interpretation>, String> {
    parser::parse(q).map(|v| v.1)
}

fn read_hit(row: &rusqlite::Row<'_>) -> rusqlite::Result<Hit> {
    let p = path(row.get(1)?);
    let id = row.get(0)?;
    let raw: String = row.get(6)?;
    let (pages, units, status) = document_status(&raw);
    Ok(Hit {
        evidence: vec![],
        visual_job: None,
        similarity: None,
        image: None,
        ocr: None,
        ocr_match: false,
        id,
        path: p.to_string_lossy().into_owned(),
        name: p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        parent: p
            .parent()
            .unwrap_or(std::path::Path::new(""))
            .to_string_lossy()
            .into_owned(),
        category: row.get(2)?,
        size: row.get(3)?,
        created: row.get(4)?,
        modified: row.get(5)?,
        status: status.to_owned(),
        pages,
        units,
        location: None,
        page: None,
        through: None,
        matched: None,
        snippet: None,
    })
}
