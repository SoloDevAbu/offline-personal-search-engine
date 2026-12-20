use super::{Database, path};
use chrono::{Days, Local, TimeZone};
use rusqlite::{OptionalExtension, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Serialize, Debug)]
pub struct Hit {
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
}
#[derive(Deserialize, Default, Clone, Debug)]
pub struct Query {
    pub text: String,
    pub sort: String,
    pub offset: u32,
}
#[derive(Serialize, Debug)]
pub struct Page {
    pub rows: Vec<Hit>,
    pub more: bool,
    pub ms: f64,
    pub terms: Vec<String>,
}
pub const PAGE: usize = 60;

fn parse_size(s: &str) -> Option<i64> {
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let factor = match &s[split..] {
        "" | "b" => 1,
        "kb" => 1024,
        "mb" => 1024 * 1024,
        "gb" => 1024 * 1024 * 1024,
        _ => return None,
    };
    s[..split].parse::<i64>().ok()?.checked_mul(factor)
}
fn filters(text: &str, values: &mut Vec<Value>) -> Result<(Vec<String>, Vec<String>), String> {
    if text.len() > 512 || text.contains('\0') {
        return Err("Use a shorter search".into());
    }
    let mut predicates = Vec::new();
    let mut terms = vec![];
    let lower = text.to_lowercase();
    let parts: Vec<_> = lower.split('"').collect();
    if parts.len() % 2 == 0 {
        return Err("Close the quoted phrase".into());
    }
    for (i, part) in parts.iter().enumerate() {
        if i % 2 == 1 {
            if !part.trim().is_empty() {
                terms.push(part.trim().to_owned())
            }
            continue;
        }
        for word in part.split_whitespace() {
            let Some((k, v)) = word.split_once(':') else {
                terms.push(word.to_string());
                continue;
            };
            let invalid = "Check the filter or quote literal text";
            match k {
                "ext" if !v.is_empty() => {
                    predicates.push("ext=?".into());
                    values.push(v.to_owned().into());
                }
                "type"
                    if matches!(
                        v,
                        "document" | "image" | "audio" | "video" | "archive" | "other"
                    ) =>
                {
                    predicates.push("category=?".into());
                    values.push(v.to_owned().into());
                }
                "size" if v.starts_with(['<', '>']) => {
                    predicates.push(format!("size{}?", &v[..1]));
                    values.push(parse_size(&v[1..]).ok_or(invalid)?.into())
                }
                "modified" if matches!(v, "today" | "yesterday" | "week" | "month") => {
                    let today = Local::now().date_naive();
                    let days = match v {
                        "today" => 0,
                        "yesterday" => 1,
                        "week" => 6,
                        _ => 29,
                    };
                    let end = if v == "yesterday" {
                        today
                    } else {
                        today + Days::new(1)
                    };
                    for date in [today - Days::new(days), end] {
                        let midnight = date.and_hms_opt(0, 0, 0).unwrap();
                        let time = Local
                            .from_local_datetime(&midnight)
                            .earliest()
                            .ok_or("Local time unavailable")?;
                        values.push(time.timestamp().into())
                    }
                    predicates.push("modified>=? AND modified<?".into())
                }
                _ => return Err(invalid.into()),
            }
        }
    }
    if terms.len() > 8 {
        return Err("Use up to eight search terms".into());
    }
    Ok((terms, predicates))
}
fn quote(t: &str) -> String {
    format!("\"{}\"", t.replace('"', "\"\""))
}
fn candidates(t: &str, args: &mut Vec<Value>) -> String {
    let mut sources = vec![];
    if t.chars().count() >= 3 {
        args.push(quote(t).into());
        sources.push("SELECT rowid AS id,0 AS content FROM names WHERE names MATCH ?")
    } else {
        args.push(t.to_owned().into());
        args.push(format!("{t}\u{10ffff}").into());
        sources.push("SELECT id,0 AS content FROM files WHERE name>=? AND name<?")
    }
    if t.chars().any(char::is_alphanumeric) {
        args.push(quote(t).into());
        sources.push("SELECT rowid AS id,1 AS content FROM docs WHERE docs MATCH ?")
    }
    sources.join(" UNION ALL ")
}
// Compound SELECTs stream ranked buckets. Only the filename bucket needs
// a token sort. Common content queries can stop at the requested page.
fn ranked(term: &str, filters: &[String], values: &[Value]) -> (String, Vec<Value>) {
    let extra = if filters.is_empty() {
        String::new()
    } else {
        format!(" AND {}", filters.join(" AND "))
    };
    let mut args = vec![];
    let mut buckets = vec![];
    let mut push = |sql: String, bind: Vec<Value>| {
        buckets.push(format!("SELECT id FROM ({sql} LIMIT -1)"));
        args.extend(bind);
        args.extend_from_slice(values);
    };
    let upper = format!("{term}\u{10ffff}");
    push(
        format!("SELECT id FROM files INDEXED BY filename WHERE name=?{extra} ORDER BY id DESC"),
        vec![term.to_owned().into()],
    );
    push(
        format!(
            "SELECT id FROM files INDEXED BY filename WHERE name>? AND name<?{extra} ORDER BY name,id"
        ),
        vec![term.to_owned().into(), upper.into()],
    );
    let long = term.chars().count() >= 3;
    if long {
        // Index the delimiter too. Two ordered posting-list scans avoid a
        // global token sort even for very common substrings.
        let token = [" ", "-", "_", "."]
            .map(|sep| format!("name : {}", quote(&format!("{sep}{term}"))))
            .join(" OR ");
        for pattern in [
            token.clone(),
            format!("name : {} NOT ({token})", quote(term)),
        ] {
            push(
                format!(
                    "SELECT files.id FROM names CROSS JOIN files ON files.id=names.rowid WHERE names MATCH ? AND instr(files.name,?)>1{extra} ORDER BY names.rowid DESC"
                ),
                vec![pattern.into(), term.to_string().into()],
            );
        }
    }
    let text = term.chars().any(char::is_alphanumeric);
    if text {
        let suppress = if long {
            "instr(files.name,?)=0"
        } else {
            "instr(files.name,?)!=1"
        };
        buckets.push(format!("SELECT id FROM (SELECT files.id FROM docs CROSS JOIN files ON files.id=docs.rowid WHERE docs MATCH ? AND {suppress}{extra} ORDER BY docs.rowid DESC LIMIT -1)"));
        args.extend([Value::Text(quote(term)), Value::Text(term.to_owned())]);
        args.extend_from_slice(values);
    }
    if long {
        let mut guard = String::new();
        args.extend([
            Value::Text(format!("parent : {}", quote(term))),
            Value::Text(term.to_owned()),
        ]);
        if text {
            guard.push_str(
                " AND NOT EXISTS(SELECT 1 FROM docs WHERE rowid=files.id AND docs MATCH ?)",
            );
            args.push(quote(term).into());
        }
        buckets.push(format!("SELECT id FROM (SELECT files.id FROM names CROSS JOIN files ON files.id=names.rowid WHERE names MATCH ? AND instr(files.name,?)=0{guard}{extra} ORDER BY names.rowid DESC LIMIT -1)"));
        args.extend_from_slice(values);
    }
    (buckets.join(" UNION ALL "), args)
}
impl Database {
    pub fn search(&self, q: &Query) -> Result<Page, String> {
        let now = Instant::now();
        let mut values = vec![];
        let (terms, mut filters) = filters(&q.text, &mut values)?;
        let fast = terms.len() == 1 && matches!(q.sort.as_str(), "" | "relevance");
        let bindings = values.clone();
        let base = filters.clone();
        let needle = terms.first().cloned().unwrap_or_default();
        let mut args = vec![];
        let source = if terms.is_empty() {
            "files".to_string()
        } else {
            let matches = candidates(&needle, &mut args);
            format!(
                "(SELECT id,max(content) AS body FROM ({matches}) GROUP BY id) AS hits JOIN files USING(id)"
            )
        };
        args.append(&mut values);
        for term in terms.iter().skip(1) {
            let group = candidates(term, &mut args);
            filters.push(format!("files.id IN (SELECT id FROM ({group}))"))
        }
        let condition = if filters.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", filters.join(" AND "))
        };
        let order = match q.sort.as_str() {
            "name" => "name,id",
            "size" => "size DESC,id DESC",
            "oldest" => "modified,id",
            "recent" => "modified DESC,id DESC",
            "" | "relevance" if !needle.is_empty() => {
                for _ in 0..5 {
                    args.push(needle.clone().into())
                }
                "CASE WHEN name=? THEN 0 WHEN instr(name,?)=1 THEN 1 WHEN instr(replace(replace(replace(name,'-',' '),'_',' '),'.',' '),' '||?)>0 THEN 2 WHEN instr(name,?)>0 THEN 3 WHEN body=1 THEN 4 WHEN instr(parent,?)>0 THEN 5 ELSE 6 END, modified DESC,id DESC"
            }
            "" | "relevance" => "modified DESC,id DESC",
            _ => return Err("Unknown sort".into()),
        };
        let sql = if fast {
            let (ids, params) = ranked(&needle, &base, &bindings);
            args = params;
            format!(
                "SELECT files.id,path,category,size,created,modified,status FROM ({ids}) results CROSS JOIN files ON files.id=results.id LIMIT ? OFFSET ?"
            )
        } else {
            format!(
                "SELECT files.id,path,category,size,created,modified,status FROM {source}{condition} ORDER BY {order} LIMIT ? OFFSET ?"
            )
        };
        args.push(((PAGE + 1) as i64).into());
        args.push(i64::from(q.offset).into());
        let get = || -> rusqlite::Result<Vec<Hit>> {
            let mut stmt = self.0.prepare_cached(&sql)?;
            let mut rows = stmt.query(params_from_iter(args))?;
            let mut hits = Vec::new();
            let snippet_query = terms
                .iter()
                .filter(|t| t.chars().any(char::is_alphanumeric))
                .map(|t| quote(t))
                .collect::<Vec<_>>()
                .join(" OR ");
            let mut snippet = self.0.prepare_cached(
                "SELECT snippet(docs,0,'','','…',14) FROM docs WHERE rowid=? AND docs MATCH ?",
            )?;
            while let Some(row) = rows.next()? {
                let p = path(row.get(1)?);
                let id = row.get(0)?;
                let text = if snippet_query.is_empty() {
                    None
                } else {
                    snippet
                        .query_row((id, &snippet_query), |r| r.get::<_, String>(0))
                        .optional()?
                        .map(|v| v.chars().take(300).collect())
                };
                hits.push(Hit {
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
                    status: row.get(6)?,
                    snippet: text,
                })
            }
            Ok(hits)
        };
        let mut rows = get().map_err(|_| "Search stopped or unavailable")?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(Page {
            rows,
            more,
            terms,
            ms: now.elapsed().as_secs_f64() * 1000.,
        })
    }
}
