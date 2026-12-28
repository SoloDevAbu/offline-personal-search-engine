//! A single parsed query and WAL snapshot. Only source ranks cross spaces.
use super::*;
use parser::{Expr, Filter};
use std::collections::BTreeMap;

fn explain(hit: &mut Hit, terms: &[&parser::Term]) {
    let name = hit.name.to_lowercase();
    let parent = hit.parent.to_lowercase().replace('\\', "/");
    if terms.iter().any(|t| t.filename() && name.contains(&t.text)) {
        hit.evidence.push("Filename match")
    }
    if hit.snippet.is_some() {
        hit.evidence.push(if hit.ocr_match {
            "Recognized text"
        } else {
            "Document content"
        })
    }
    if terms.iter().any(|t| {
        matches!(t.field, Scope::All | Scope::Path) && parent.contains(&t.text.replace('\\', "/"))
    }) {
        hit.evidence.push("Folder path")
    }
    if hit.evidence.is_empty() {
        hit.evidence.push(if terms.is_empty() {
            "Metadata"
        } else {
            "Keyword match"
        })
    }
}

struct Ranked {
    hit: Hit,
    exact: u8,
    score: u32,
    support: u8,
}
fn exact(name: &str, prompt: &str) -> u8 {
    let name = name.to_lowercase();
    if name == prompt {
        2
    } else if name
        .rsplit_once('.')
        .is_some_and(|(stem, _)| stem == prompt)
    {
        1
    } else {
        0
    }
}

// Fixed-point weighted reciprocal rank fusion. A passage or a visual
// neighbor votes at most once for a given file within its source.
fn fuse(page: &mut Page, semantic: Vec<Hit>, visual: Vec<Hit>, prompt: &str, screen: bool) {
    let start = Instant::now();
    let mut pool = BTreeMap::new();
    for (source, weight, rows) in [
        ("", 12, std::mem::take(&mut page.rows)),
        ("Similar meaning", 10, semantic),
        ("Visual match", if screen { 15 } else { 10 }, visual),
    ] {
        for (rank, mut hit) in rows.into_iter().enumerate() {
            let points = weight * 100_000 / (16 + rank as u32 + 1);
            let priority = exact(&hit.name, prompt);
            // Use independent in-model bands only for ties. At equal
            // support prefer an inspectable passage over a visual vote.
            let support = match source {
                "Similar meaning" if hit.similarity.is_some_and(|s| s >= 0.50) => 4,
                "Visual match" if hit.similarity.is_some_and(|s| s >= 0.30) => 3,
                "Similar meaning" => 2,
                "Visual match" => 1,
                _ => 5,
            };
            hit.similarity = None;
            if source == "Similar meaning" && hit.ocr_match {
                hit.evidence.push("Recognized text");
            }
            if !source.is_empty() {
                hit.evidence.push(source);
            }
            let entry = pool.entry(hit.id);
            match entry {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(Ranked {
                        hit,
                        exact: priority,
                        score: points,
                        support,
                    });
                }
                std::collections::btree_map::Entry::Occupied(mut e) => {
                    let r = e.get_mut();
                    if r.hit.evidence.contains(&source) {
                        continue;
                    }
                    r.score += points;
                    r.support = r.support.max(support);
                    if hit.ocr_match && !r.hit.evidence.contains(&"Recognized text") {
                        r.hit.evidence.push("Recognized text");
                    }
                    r.hit.evidence.push(source);
                    if source == "Visual match" {
                        r.hit.visual_job = hit.visual_job;
                    }
                    if r.hit.snippet.is_none() && hit.snippet.is_some() {
                        hit.evidence = std::mem::take(&mut r.hit.evidence);
                        r.hit = hit;
                    }
                }
            }
        }
    }
    let mut ranked = pool.into_values().collect::<Vec<_>>();
    // File allocation order must not decide between the two towers.
    ranked.sort_unstable_by_key(|r| (std::cmp::Reverse((r.exact, r.score, r.support)), r.hit.id));
    page.rows = ranked.into_iter().map(|r| r.hit).collect();
    page.fusion_ms = start.elapsed().as_secs_f64() * 1000.;
}

#[derive(Default)]
struct Route {
    words: Vec<String>,
    filters: Vec<Expr>,
    images: bool,
    no_visual: bool,
}

impl Route {
    fn from(expr: &Expr) -> Self {
        let mut parts = vec![];
        expr.conjuncts(&mut parts);
        let mut r = Self::default();
        for e in parts {
            match e {
                Expr::Text(t) if t.field == Scope::All => {
                    r.words.push(t.text.clone());
                    continue;
                }
                Expr::Meta(Filter::Extensions(v)) => {
                    let raster = |ext: &String| {
                        matches!(
                            ext.as_str(),
                            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff"
                        )
                    };
                    r.no_visual |= !v.iter().any(raster);
                    r.images |= v.iter().all(raster);
                }
                Expr::Meta(Filter::Categories(v)) => {
                    r.no_visual |= !v.iter().any(|s| s == "image");
                    r.images |= v.iter().all(|s| s == "image");
                }
                Expr::Meta(Filter::Colors(_) | Filter::Feature(_)) => r.images = true,
                Expr::Meta(Filter::Range(column, _, _)) if column.is_image() => r.images = true,
                _ => {}
            }
            r.filters.push(e.clone());
        }
        r
    }
    fn meaning(&self) -> Meaning {
        Meaning {
            prompt: self.words.join(" "),
            filter: Expr::And(self.filters.clone()),
            interpretation: None,
        }
    }
}

impl Database {
    pub fn smart(
        &self,
        q: &Query,
        text: impl FnOnce(&str) -> Option<semantic::Vector>,
        image: impl FnOnce(&str) -> Option<semantic::visual::Vector>,
        stop: &impl Fn() -> bool,
    ) -> Result<Page, String> {
        let start = Instant::now();
        let mut intent = parser::Intent::default();
        let reference = q
            .dates
            .reference
            .unwrap_or_else(|| chrono::Utc::now().timestamp());
        let (expr, details) = parser::parse_intent(q, chrono::Local, reference, &mut intent)?;
        let precise = intent.precise || !matches!(q.sort.as_str(), "" | "relevance");
        let mut positive = vec![];
        expr.terms(&mut positive);
        let route = Route::from(&expr);
        let prompt = route.words.join(" ");
        let hybrid = !precise
            && prompt.chars().count() >= 3
            && prompt.chars().any(char::is_alphabetic)
            && !prompt.contains(['/', '\\'])
            && !prompt.rsplit_once('.').is_some_and(|(_, ext)| {
                !ext.is_empty() && ext.len() <= 8 && ext.chars().all(char::is_alphanumeric)
            });
        let tx = self
            .connection()
            .unchecked_transaction()
            .map_err(|_| "Cannot read the search index")?;
        let mut request = q.clone();
        if hybrid {
            request.offset = 0;
        }
        let mut page = Self::keyword(&tx, &request, expr.clone(), details, start, &[])?;
        for h in &mut page.rows {
            explain(h, &positive);
        }
        if !hybrid {
            if precise {
                page.notes.push("Using keyword rules for literal text, advanced expressions or explicit sorting.");
            }
            return Ok(page);
        }
        if stop() {
            return Err("Cancelled".into());
        }
        let lookup = page
            .rows
            .first()
            .is_some_and(|h| exact(&h.name, &prompt) > 0);
        let visual_hint = route.images || intent.screenshot;
        let try_text = !lookup && !visual_hint;
        let try_image = !lookup
            && !route.no_visual
            && (visual_hint || route.words.len() > 1 || page.rows.is_empty());
        let mut words = vec![];
        let mut pictures = vec![];
        if try_text {
            let count = tx
                .query_row(
                    "SELECT chunks FROM sem_config WHERE state!='Off' AND profile=?",
                    [semantic::PROFILE],
                    |r| r.get::<_, usize>(0),
                )
                .unwrap_or_default();
            if count > 0 {
                match text(&prompt).and_then(|v| route.meaning().search_in(&tx, &v, 0, stop).ok()) {
                    Some(p) => words = p.rows,
                    None => page
                        .notes
                        .push("Semantic search unavailable for this request."),
                }
            } else {
                page.notes.push("No indexed semantic passages.")
            }
        }
        if stop() {
            return Err("Cancelled".into());
        }
        if try_image {
            let count = tx
                .query_row(
                    "SELECT indexed FROM visual_config WHERE state!='Off' AND profile=?",
                    [semantic::visual::PROFILE],
                    |r| r.get::<_, usize>(0),
                )
                .unwrap_or_default();
            if count > 0 {
                let description = if intent.screenshot {
                    format!("a screenshot of {prompt}")
                } else {
                    prompt.clone()
                };
                match image(&description).and_then(|v| {
                    pictures::search_in(&tx, route.meaning(), Some(&v), None, 0, stop).ok()
                }) {
                    Some(p) => {
                        // Many UI screenshots can pass the Visual mode floor.
                        // Keep near neighbors and supporting votes.
                        let top = p
                            .rows
                            .first()
                            .and_then(|h| h.similarity)
                            .unwrap_or_default();
                        pictures = p
                            .rows
                            .into_iter()
                            .filter(|h| {
                                h.similarity.is_some_and(|v| v >= top - 0.08)
                                    || page.rows.iter().chain(&words).any(|other| other.id == h.id)
                            })
                            .collect();
                    }
                    None => page
                        .notes
                        .push("Visual search unavailable for this request."),
                }
            } else if visual_hint || page.rows.is_empty() {
                page.notes.push("No indexed visual images.")
            }
        }
        if stop() {
            return Err("Cancelled".into());
        }
        if words.is_empty() && pictures.is_empty() {
            if q.offset != 0 {
                let mut next =
                    Self::keyword(&tx, q, expr.clone(), page.interpretation, start, &[])?;
                next.notes = page.notes;
                for h in &mut next.rows {
                    explain(h, &positive)
                }
                return Ok(next);
            }
        } else {
            page.corrections.clear();
            fuse(&mut page, words, pictures, &prompt, intent.screenshot);
            let first = q.offset as usize;
            let head = page.rows.len();
            if page.more && first + PAGE >= head {
                let omit = page.rows.iter().map(|h| h.id).collect::<Vec<_>>();
                request.offset = first.saturating_sub(head) as u32;
                let mut tail = Self::keyword(&tx, &request, expr.clone(), None, start, &omit)?;
                for h in &mut tail.rows {
                    explain(h, &positive)
                }
                page.more = tail.more;
                page.rows.append(&mut tail.rows);
            }
            page.rows.drain(..first.min(head));
            page.more |= page.rows.len() > PAGE;
            page.rows.truncate(PAGE);
        }
        page.ms = start.elapsed().as_secs_f64() * 1000.;
        Ok(page)
    }
}
