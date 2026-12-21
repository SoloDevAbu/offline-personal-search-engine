// Suggestions are optional corrections, never additional search results.
// Bound index work before applying predicates and edit distance.
use super::{
    parser::{Expr, Term},
    plan::Plan,
    quote,
};
use rusqlite::{Connection, params_from_iter};

pub(super) fn corrections(db: &Connection, expr: &Expr) -> rusqlite::Result<Vec<String>> {
    let mut nodes = Vec::new();
    expr.conjuncts(&mut nodes);
    let mut target: Option<&Term> = None;
    let mut plan = Plan::default();
    let mut conditions = Vec::new();
    for e in nodes {
        match e {
            Expr::Text(t) if target.is_none() && !t.quoted && t.filename() => target = Some(t),
            Expr::Meta(_) | Expr::Not(_) => conditions.push(plan.predicate(e)),
            _ => return Ok(vec![]),
        }
    }
    let Some(t) = target else { return Ok(vec![]) };
    let chars = t.text.chars().collect::<Vec<_>>();
    let n = chars.len();
    if !(4..=32).contains(&n) || !chars.iter().all(|c| c.is_alphanumeric()) {
        return Ok(vec![]);
    }
    let prefix = chars[..2].iter().collect::<String>();
    let hi = plan.bind(format!("{prefix}\u{10ffff}"));
    let lo = plan.bind(prefix);
    let mut seeds = vec![format!(
        "SELECT id FROM (SELECT id FROM files INDEXED BY filename WHERE name>={lo} AND name<{hi} ORDER BY name,id LIMIT 48)"
    )];
    let mut grams = vec![];
    for start in [0, n - 3, (n - 3) / 2, (n - 3) / 3] {
        let chunk = chars[start..start + 3].iter().collect::<String>();
        if grams.contains(&chunk) {
            continue;
        }
        let q = plan.bind(format!("name : {}", quote(&chunk)));
        grams.push(chunk);
        seeds.push(format!("SELECT rowid FROM (SELECT rowid FROM names WHERE names MATCH {q} ORDER BY rowid DESC LIMIT 32)"));
    }
    conditions.push(format!("id IN ({})", seeds.join(" UNION ALL ")));
    let mut stmt = db.prepare_cached(&format!(
        "SELECT name FROM files WHERE {}",
        conditions.join(" AND ")
    ))?;
    let mut names = stmt.query(params_from_iter(plan.args))?;
    let mut candidates = Vec::new();
    let limit = if n >= 8 { 2 } else { 1 };
    while let Some(row) = names.next()? {
        let name: String = row.get(0)?;
        for word in name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .take(12)
        {
            if word.chars().count().abs_diff(n) > limit {
                continue;
            }
            let distance = strsim::osa_distance(&t.text, word);
            if (1..=limit).contains(&distance) {
                candidates.push((distance, word.to_owned()))
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    Ok(candidates
        .into_iter()
        .take(3)
        .map(|(_, word)| word)
        .collect())
}

// A recursive seek skips entire extension runs, even on a million identical files.
pub(super) fn extensions(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt=db.prepare_cached("WITH RECURSIVE known(x) AS (
 SELECT min(ext) FROM files WHERE ext>''
 UNION ALL SELECT (SELECT min(ext) FROM files WHERE ext>x) FROM known WHERE x IS NOT NULL LIMIT 32
 ) SELECT x FROM known WHERE x IS NOT NULL AND length(x)<=16 AND x NOT GLOB '*[^a-z0-9_+-]*' LIMIT 12")?;
    stmt.query_map([], |r| r.get(0))?.collect()
}
