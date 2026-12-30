use super::{PAGE, Query, parser::*, quote};
use rusqlite::{Connection, types::Value};

#[derive(Default)]
pub(super) struct Plan {
    pub(super) by_file: bool,
    recognized: bool,
    pub sql: String,
    pub args: Vec<Value>,
}
impl Plan {
    pub(super) fn bind(&mut self, v: impl Into<Value>) -> String {
        self.args.push(v.into());
        format!("?{}", self.args.len())
    }
    fn meta(&mut self, f: &Filter) -> String {
        match f {
            Filter::Feature(f) => self.feature(f),
            Filter::Colors(c) => self.color_set(c),
            Filter::Extensions(v) | Filter::Categories(v) => {
                let field = if matches!(f, Filter::Extensions(_)) {
                    "ext"
                } else {
                    "category"
                };
                let values = v
                    .iter()
                    .map(|s| self.bind(s.clone()))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{field} IN ({values})")
            }
            Filter::Location(id) => format!(
                "EXISTS(SELECT 1 FROM links WHERE location={} AND file=files.id)",
                self.bind(*id)
            ),
            Filter::Range(column, lo, hi) => {
                let key = match column {
                    Column::Size => "size",
                    Column::Modified => "modified",
                    Column::Created => "created",
                    Column::Width => "width",
                    Column::Height => "height",
                    Column::Taken => "taken",
                };
                let condition = match (lo, hi) {
                    (Some(a), Some(b)) => {
                        format!("{key} BETWEEN {} AND {}", self.bind(*a), self.bind(*b))
                    }
                    (Some(a), _) => format!("{key}>={}", self.bind(*a)),
                    (_, Some(b)) => format!("{key}<={}", self.bind(*b)),
                    _ => unreachable!(),
                };
                if column.is_image() {
                    self.image_condition(&condition)
                } else if matches!(column, Column::Created) {
                    format!("(created IS NOT NULL AND {condition})")
                } else {
                    condition
                }
            }
        }
    }
    fn body(&mut self, t: &Term) -> String {
        if !t.contents() {
            return "0".into();
        }
        let q = self.bind(quote(&t.text));
        let native = format!("EXISTS(SELECT 1 FROM docs WHERE rowid=files.id AND docs MATCH {q})");
        let ocr = format!(
            "EXISTS(SELECT 1 FROM recognized WHERE rowid=files.id AND recognized MATCH {q})"
        );
        if t.field == Scope::Ocr {
            ocr
        } else if self.recognized {
            format!("({native} OR {ocr})")
        } else {
            native
        }
    }
    pub(super) fn predicate(&mut self, e: &Expr) -> String {
        match e {
            Expr::And(v) | Expr::Or(v) => {
                if v.is_empty() {
                    return "1".into();
                }
                let op = if matches!(e, Expr::And(_)) {
                    " AND "
                } else {
                    " OR "
                };
                format!(
                    "({})",
                    v.iter()
                        .map(|x| self.predicate(x))
                        .collect::<Vec<_>>()
                        .join(op)
                )
            }
            Expr::Not(x) => format!("NOT ({})", self.predicate(x)),
            Expr::Meta(f) => self.meta(f),
            Expr::Text(t) => {
                let mut parts = vec![];
                if t.filename() {
                    let value = self.bind(t.text.clone());
                    parts.push(if t.short() {
                        format!("instr(files.name,{value})=1")
                    } else {
                        format!("instr(files.name,{value})>0")
                    });
                }
                if t.parent() {
                    let needle = self.bind(t.text.clone());
                    let parent = if t.field == Scope::Path {
                        "replace(files.parent,'\\','/')"
                    } else {
                        "files.parent"
                    };
                    parts.push(format!("instr({parent},{needle})>0"));
                }
                if t.contents() {
                    parts.push(self.body(t))
                }
                if parts.is_empty() {
                    return "0".into();
                }
                format!("({})", parts.join(" OR "))
            }
        }
    }
    // Produce an indexed superset. Only one conjunct needs to drive a join.
    // Every disjunct must have a source, otherwise use the ordered files index.
    fn seed(&mut self, e: &Expr) -> Option<String> {
        match e {
            Expr::Text(t) => {
                let mut sources = vec![];
                if !t.short() && (t.filename() || t.parent()) {
                    let pattern = self.bind(t.pattern());
                    sources.push(format!(
                        "SELECT rowid FROM names WHERE names MATCH {pattern}"
                    ));
                } else if t.filename() {
                    let a = self.bind(t.text.clone());
                    let b = self.bind(upper(&t.text));
                    sources.push(format!("SELECT id FROM files WHERE name>={a} AND name<{b}"));
                } else if t.parent() {
                    return None;
                }
                if t.contents() {
                    let q = self.bind(quote(&t.text));
                    if t.field != Scope::Ocr {
                        sources.push(format!("SELECT rowid FROM docs WHERE docs MATCH {q}"))
                    }
                    if self.recognized || t.field == Scope::Ocr {
                        sources.push(format!(
                            "SELECT rowid FROM recognized WHERE recognized MATCH {q}"
                        ))
                    }
                }
                if sources.is_empty() {
                    return Some("SELECT NULL WHERE 0".into());
                }
                Some(sources.join(" UNION ALL "))
            }
            Expr::And(v) => v.iter().find_map(|e| self.seed(e)),
            Expr::Or(v) => {
                let n = self.args.len();
                let mut parts = Vec::new();
                for x in v {
                    if let Some(sql) = self.seed(x) {
                        parts.push(sql)
                    } else {
                        self.args.truncate(n);
                        return None;
                    }
                }
                Some(parts.join(" UNION ALL "))
            }
            _ => None,
        }
    }
    // Avoid materializing a broad first term and testing the other terms
    // once per file when a required conjunct is sparse. Inspect at most
    // 513 postings per probe in this snapshot. The final SQL still checks
    // the entire expression and never truncates the chosen candidate set.
    fn selective_seed(
        &mut self,
        db: &Connection,
        expr: &Expr,
        leaves: &[&Expr],
    ) -> rusqlite::Result<Option<String>> {
        if leaves
            .iter()
            .filter(|e| matches!(e, Expr::Text(_)))
            .nth(1)
            .is_some()
        {
            for e in leaves.iter().filter(|e| matches!(e, Expr::Text(_))) {
                let mut probe = Self {
                    recognized: self.recognized,
                    ..Self::default()
                };
                let Some(source) = probe.seed(e) else {
                    continue;
                };
                let sql = format!("SELECT 1 FROM ({source}) LIMIT 1 OFFSET 512");
                if !db
                    .prepare_cached(&sql)?
                    .exists(rusqlite::params_from_iter(probe.args))?
                {
                    return Ok(self.seed(e));
                }
            }
        }
        Ok(self.seed(expr))
    }
    fn score(&mut self, e: &Expr) -> String {
        match e {
            Expr::And(v) | Expr::Or(v) => {
                let mut scores = vec![];
                for child in v {
                    let s = self.score(child);
                    if s == "0" {
                        continue;
                    }
                    if matches!(e, Expr::Or(_)) {
                        scores.push(format!(
                            "CASE WHEN {} THEN {s} ELSE 0 END",
                            self.predicate(child)
                        ))
                    } else {
                        scores.push(s)
                    }
                }
                if scores.is_empty() {
                    "0".into()
                } else {
                    format!("({})", scores.join("+"))
                }
            }
            Expr::Meta(Filter::Colors(c)) => self.quality(c),
            Expr::Text(t) => {
                if t.field == Scope::Ocr {
                    return "2".into();
                }
                if !t.filename() {
                    return if t.contents() { "4" } else { "1" }.into();
                }
                let v = self.bind(t.text.clone());
                let bonus = if t.quoted { 8 } else { 0 };
                let body = self.body(t);
                format!("CASE WHEN name={v} THEN 1024
 WHEN ext!='' AND name={v}||'.'||ext THEN 512
 WHEN instr(files.name,{v})=1 THEN {}
 WHEN instr(files.name,' '||{v}) OR instr(files.name,'-'||{v}) OR instr(files.name,'_'||{v}) OR instr(files.name,'.'||{v}) THEN {}
 WHEN instr(files.name,{v})>0 THEN {} WHEN {body} THEN 4 ELSE 1 END",128+bonus,64+bonus,40+bonus)
            }
            _ => "0".into(),
        }
    }
    // A common prefix can otherwise cause thousands of random table reads just
    // to reject files outside a narrow date range. Probe a covering index in
    // the same read snapshot. Never truncate a candidate set to fit the cap.
    fn dated_prefix(&mut self, db: &Connection, leaves: &[&Expr]) -> rusqlite::Result<String> {
        let Some(date) = leaves
            .iter()
            .find(|e| matches!(e, Expr::Meta(Filter::Range(Column::Modified, _, _))))
        else {
            return Ok(String::new());
        };
        let Some((index, kind)) = leaves.iter().find_map(|e| match e {
            Expr::Meta(Filter::Extensions(_)) => Some(("extension", *e)),
            Expr::Meta(Filter::Categories(_)) => Some(("category", *e)),
            _ => None,
        }) else {
            return Ok(String::new());
        };
        let select = |plan: &mut Plan| {
            format!(
                "SELECT id FROM files INDEXED BY {index} WHERE {} AND {}",
                plan.predicate(kind),
                plan.predicate(date)
            )
        };
        let mut probe = Plan::default();
        let check = format!("{} LIMIT 1 OFFSET 8192", select(&mut probe));
        if db
            .prepare_cached(&check)?
            .exists(rusqlite::params_from_iter(probe.args))?
        {
            return Ok(String::new());
        }
        // Test the ID from the filename B-tree before reading ext for stem
        // exclusion. Keep all original predicates and bucket order intact.
        Ok(format!(" AND id IN ({})", select(self)))
    }

    // Mutually exclusive ordered buckets stop after one page. The prefix
    // ranges use the filename B-tree. Later stages stream FTS postings.
    fn ranked(&mut self, terms: &[&Term], extra: &str, bm25: bool, prefix_filter: &str) -> String {
        let mut buckets: [Vec<String>; 7] = Default::default();
        let mut push = |rank: usize, sql: String| {
            buckets[rank].push(format!("SELECT id FROM ({sql} LIMIT -1)"))
        };
        let mut suppress = String::new();
        let mut bodies = vec![];
        let mut ocr = vec![];
        let mut parents = vec![];
        for t in terms {
            if t.filename() {
                let v = self.bind(t.text.clone());
                let hi = self.bind(upper(&t.text));
                let stem_lo = self.bind(format!("{}.", t.text));
                let stem_hi = self.bind(format!("{}/", t.text));
                let stem = format!("(ext!='' AND name={v}||'.'||ext)");
                push(
                    0,
                    format!(
                        "SELECT id FROM files INDEXED BY filename WHERE name={v}{extra} ORDER BY id DESC"
                    ),
                );
                push(
                    1,
                    format!(
                        "SELECT id FROM files INDEXED BY filename WHERE name>={stem_lo} AND name<{stem_hi} AND {stem}{extra} ORDER BY name,id"
                    ),
                );
                push(
                    2,
                    format!(
                        "SELECT id FROM files INDEXED BY filename WHERE name>{v} AND name<{hi}{prefix_filter} AND NOT {stem}{extra} ORDER BY name,id"
                    ),
                );
                if !t.short() {
                    let token = [" ", "-", "_", "."]
                        .map(|sep| format!("name : {}", quote(&format!("{sep}{}", t.text))))
                        .join(" OR ");
                    for (rank, pattern) in [
                        (3, token.clone()),
                        (4, format!("name : {} NOT ({token})", quote(&t.text))),
                    ] {
                        let pat = self.bind(pattern);
                        push(
                            rank,
                            format!(
                                "SELECT files.id FROM names CROSS JOIN files ON files.id=names.rowid WHERE names MATCH {pat} AND instr(files.name,{v})>1{extra} ORDER BY names.rowid DESC"
                            ),
                        );
                    }
                    suppress += &format!(" AND instr(files.name,{v})=0");
                } else {
                    suppress += &format!(" AND instr(files.name,{v})!=1");
                }
            }
            if t.contents() {
                if t.field != Scope::Ocr {
                    bodies.push(quote(&t.text))
                }
                if self.recognized || t.field == Scope::Ocr {
                    ocr.push(quote(&t.text))
                }
            }
            if t.parent() {
                if t.short() {
                    let q = self.bind(t.text.clone());
                    push(
                        6,
                        format!(
                            "SELECT id FROM files WHERE instr(replace(files.parent,'\\','/'),{q})>0{extra} ORDER BY id DESC"
                        ),
                    );
                } else {
                    parents.push(t.parent_pattern())
                }
            }
        }
        if !bodies.is_empty() {
            let q = self.bind(bodies.join(" OR "));
            let order = if bm25 {
                "bm25(docs),files.modified DESC,files.id DESC"
            } else {
                "docs.rowid DESC"
            };
            push(
                5,
                format!(
                    "SELECT files.id FROM docs CROSS JOIN files ON files.id=docs.rowid WHERE docs MATCH {q}{suppress}{extra} ORDER BY {order}"
                ),
            );
            suppress += &format!(
                " AND NOT EXISTS(SELECT 1 FROM docs WHERE rowid=files.id AND docs MATCH {q})"
            );
        }
        if !ocr.is_empty() {
            let q = self.bind(ocr.join(" OR "));
            push(
                5,
                format!(
                    "SELECT files.id FROM recognized CROSS JOIN files ON files.id=recognized.rowid WHERE recognized MATCH {q}{suppress}{extra} ORDER BY recognized.rowid DESC"
                ),
            );
            suppress += &format!(
                " AND NOT EXISTS(SELECT 1 FROM recognized WHERE rowid=files.id AND recognized MATCH {q})"
            );
        }
        if !parents.is_empty() {
            let q = self.bind(parents.join(" OR "));
            push(
                6,
                format!(
                    "SELECT files.id FROM names CROSS JOIN files ON files.id=names.rowid WHERE names MATCH {q}{suppress}{extra} ORDER BY names.rowid DESC"
                ),
            );
        }
        let sql = buckets
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" UNION ALL ");
        if sql.is_empty() {
            "SELECT id FROM files WHERE 0".into()
        } else {
            sql
        }
    }
}

impl Term {
    fn short(&self) -> bool {
        self.text.chars().count() < 3
    }
    pub fn contents(&self) -> bool {
        matches!(self.field, Scope::All | Scope::Content | Scope::Ocr)
            && self.text.chars().any(char::is_alphanumeric)
    }
    pub fn filename(&self) -> bool {
        matches!(self.field, Scope::All | Scope::Name)
    }
    fn parent(&self) -> bool {
        self.field == Scope::Path || (self.field == Scope::All && !self.short())
    }
    fn parent_pattern(&self) -> String {
        let p = format!("parent : {}", quote(&self.text));
        if self.field == Scope::Path && self.text.contains('/') {
            format!("{p} OR parent : {}", quote(&self.text.replace('/', "\\")))
        } else {
            p
        }
    }
    fn pattern(&self) -> String {
        match self.field {
            Scope::Path => self.parent_pattern(),
            Scope::Name => format!("name : {}", quote(&self.text)),
            _ => quote(&self.text),
        }
    }
}
fn upper(s: &str) -> String {
    format!("{s}\u{10ffff}")
}
impl Expr {
    pub fn terms<'a>(&'a self, out: &mut Vec<&'a Term>) {
        match self {
            Expr::Text(t) => out.push(t),
            Expr::And(v) | Expr::Or(v) => {
                for e in v {
                    e.terms(out)
                }
            }
            _ => {}
        }
    }
    pub(super) fn conjuncts<'a>(&'a self, out: &mut Vec<&'a Expr>) {
        if let Expr::And(v) = self {
            for e in v {
                e.conjuncts(out)
            }
        } else if !out.contains(&self) {
            out.push(self)
        }
    }
    pub fn plain(&self) -> Option<Vec<String>> {
        let mut leaves = vec![];
        self.conjuncts(&mut leaves);
        leaves
            .into_iter()
            .map(|e| match e {
                Expr::Text(t) if t.field == Scope::All => Some(t.text.clone()),
                _ => None,
            })
            .collect()
    }
}

pub(super) fn ordering(q: &Query) -> Result<&'static str, String> {
    match q.sort.as_str() {
        "name" => Ok("name,id"),
        "size" => Ok("size DESC,id DESC"),
        "oldest" => Ok("modified,id"),
        "recent" | "" | "relevance" => Ok("modified DESC,id DESC"),
        _ => Err("Unknown sort".into()),
    }
}

// FTS proves disjoint filename posting lists in this read snapshot. This
// allows streaming each rank across OR arms without deduplication or a sort.
// With overlap, keep additive scoring and deduplicate through the general plan.
fn disjoint(db: &Connection, terms: &[&Term]) -> rusqlite::Result<bool> {
    if terms.len() < 2 || terms.iter().any(|t| t.short() && t.field != Scope::Content) {
        return Ok(false);
    }
    let terms = terms.iter().filter(|t| t.filename()).collect::<Vec<_>>();
    if terms.len() <= 1 {
        return Ok(true);
    }
    if terms.iter().any(|t| t.quoted != terms[0].quoted) {
        return Ok(false);
    }
    let mut check = db.prepare_cached("SELECT 1 FROM names WHERE names MATCH ? LIMIT 1")?;
    // Every filename hit must contain its middle trigram. Intersect
    // these cheaper posting lists before checking positional phrases. A
    // shared trigram alone proves nothing, so always confirm collisions.
    let grams = terms
        .iter()
        .map(|t| {
            let start = (t.text.chars().count() - 3) / 2;
            quote(&t.text.chars().skip(start).take(3).collect::<String>())
        })
        .collect::<Vec<_>>();
    for (i, t) in terms.iter().enumerate().skip(1) {
        if !check.exists([format!(
            "name : ({} AND ({}))",
            grams[i],
            grams[..i].join(" OR ")
        )])? {
            continue;
        }
        let prior = terms[..i]
            .iter()
            .map(|a| quote(&a.text))
            .collect::<Vec<_>>()
            .join(" OR ");
        if check.exists([format!("name : ({} AND ({prior}))", quote(&t.text))])? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn ordered_prefix(
    db: &Connection,
    q: &Query,
    e: &Expr,
    order: &str,
    recognized: bool,
) -> rusqlite::Result<Option<Vec<i64>>> {
    if q.offset > 60 || matches!(q.sort.as_str(), "" | "relevance") {
        return Ok(None);
    }
    let mut terms = vec![];
    e.terms(&mut terms);
    if terms.is_empty()
        || terms
            .iter()
            .any(|t| t.field != Scope::Name && t.field != Scope::Path)
    {
        return Ok(None);
    }
    if e.has_color() {
        return Ok(None);
    }
    let mut plan = Plan {
        recognized,
        ..Default::default()
    };
    let predicate = plan.predicate(e);
    let needed = PAGE + 1 + q.offset as usize;
    let sql = format!(
        "SELECT id FROM (SELECT * FROM files ORDER BY {order} LIMIT 1024) files WHERE {predicate} ORDER BY {order} LIMIT {needed}"
    );
    let ids = db
        .prepare_cached(&sql)?
        .query_map(rusqlite::params_from_iter(plan.args), |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((ids.len() == needed).then(|| ids[q.offset as usize..].to_vec()))
}

pub(super) fn compile(
    db: &Connection,
    q: &Query,
    expr: &Expr,
    order: &str,
) -> rusqlite::Result<Plan> {
    excluding(db, q, expr, order, &[], super::ocr_active(db)?)
}
pub(super) fn excluding(
    db: &Connection,
    q: &Query,
    expr: &Expr,
    order: &str,
    exclude: &[i64],
    recognized: bool,
) -> rusqlite::Result<Plan> {
    let mut plan = Plan {
        recognized,
        ..Default::default()
    };
    let relevance = matches!(q.sort.as_str(), "" | "relevance");
    let mut leaves = vec![];
    expr.conjuncts(&mut leaves);
    let mut terms = vec![];
    expr.terms(&mut terms);
    let mut driver = None;
    if relevance
        && !terms.is_empty()
        && leaves.iter().filter(|e| matches!(e, Expr::Text(_))).count() == terms.len()
    {
        // A required content-only hit contributes equally to every match. If
        // all but one term are constant, stream that remaining term's ranking.
        let mut variable = vec![];
        for t in &terms {
            if terms.len() == 1 {
                variable.push(*t);
                break;
            }
            let constant = t.field == Scope::Content
                || (t.field == Scope::All
                    && !t.short()
                    && t.text.is_ascii()
                    && !db
                        .prepare_cached("SELECT 1 FROM names WHERE names MATCH ? LIMIT 1")?
                        .exists([quote(&t.text)])?);
            if !constant {
                variable.push(*t)
            }
        }
        if variable.len() <= 1 {
            driver = Some(variable.first().copied().unwrap_or(terms[0]))
        }
    }
    let columns = "files.id,path,category,size,created,modified,status";
    let alternatives=leaves.iter().copied().find(|leaf|matches!(leaf,Expr::Or(parts) if parts.len()==terms.len() && parts.iter().all(|part|matches!(part,Expr::Text(_)))));
    let color = leaves
        .iter()
        .copied()
        .find(|e| matches!(e, Expr::Meta(Filter::Colors(_))));
    let sql = if let Some(drive @ Expr::Meta(Filter::Colors(c))) = color {
        plan.by_file = true;
        let rows = plan.color_rows(c, false);
        let rest = Expr::And(
            leaves
                .iter()
                .filter(|x| !std::ptr::eq(**x, drive))
                .map(|x| (*x).clone())
                .collect(),
        );
        let predicate = plan.predicate(&rest);
        let score = if relevance {
            plan.score(&rest)
        } else {
            String::new()
        };
        if score == "0" {
            // A required color supplies the entire score. Stream matching IDs
            // in palette order, breaking ties by stable record ID. LIMIT -1
            // keeps SQLite from flattening the ordered coroutine. Only visit
            // file rows until enough have passed the remaining filters.
            format!(
                "SELECT {columns} FROM (SELECT file FROM ({rows}) GROUP BY file
                 ORDER BY max(quality) DESC,file DESC LIMIT -1) colors
                 CROSS JOIN files ON files.id=colors.file WHERE {predicate}"
            )
        } else {
            let rank = if relevance {
                format!("best+{score} DESC,")
            } else {
                String::new()
            };
            format!(
                "SELECT {columns} FROM (SELECT file,max(quality) best FROM ({rows}) GROUP BY file) colors CROSS JOIN files ON files.id=colors.file WHERE {predicate} ORDER BY {rank}{order}"
            )
        }
    } else if relevance
        && !expr.has_color()
        && let Some(group) = alternatives
        && disjoint(db, &terms)?
    {
        let mut extra = String::new();
        for leaf in &leaves {
            if !std::ptr::eq(*leaf, group) {
                extra.push_str(" AND ");
                extra.push_str(&plan.predicate(leaf));
            }
        }
        terms.sort_by_key(|term| &term.text);
        let ids = plan.ranked(&terms, &extra, false, "");
        format!("SELECT {columns} FROM ({ids}) results CROSS JOIN files ON files.id=results.id")
    } else if !expr.has_color()
        && let Some(t) = driver
    {
        let prefix_filter = if t.filename() {
            plan.dated_prefix(db, &leaves)?
        } else {
            String::new()
        };
        let mut extra = String::new();
        for e in leaves {
            if !matches!(e,Expr::Text(x) if std::ptr::eq(x,t)) {
                extra.push_str(" AND ");
                extra.push_str(&plan.predicate(e))
            }
        }
        let bm25 = t.field == Scope::Content
            && t.contents()
            && !db
                .prepare_cached("SELECT 1 FROM docs WHERE docs MATCH ? LIMIT 1 OFFSET 256")?
                .exists([quote(&t.text)])?;
        let ids = plan.ranked(&[t], &extra, bm25, &prefix_filter);
        format!("SELECT {columns} FROM ({ids}) results CROSS JOIN files ON files.id=results.id")
    } else {
        let seed = if terms.is_empty() {
            None
        } else {
            plan.selective_seed(db, expr, &leaves)?
        };
        let mut predicate = plan.predicate(expr);
        if let Some(ids) = seed {
            predicate = format!("files.id IN ({ids}) AND {predicate}")
        }
        let score = if relevance && (!terms.is_empty() || expr.has_color()) {
            format!("{} DESC,", plan.score(expr))
        } else {
            String::new()
        };
        format!("SELECT {columns} FROM files WHERE {predicate} ORDER BY {score}{order}")
    };
    // Smart pages after the fused head keep the original lexical order.
    let sql = if exclude.is_empty() {
        sql
    } else {
        let ids = exclude
            .iter()
            .map(|id| plan.bind(*id))
            .collect::<Vec<_>>()
            .join(",");
        format!("SELECT * FROM ({sql}) WHERE id NOT IN ({ids})")
    };
    let limit = plan.bind((PAGE + 1) as i64);
    let offset = plan.bind(q.offset as i64);
    plan.sql = format!("{sql} LIMIT {limit} OFFSET {offset}");
    Ok(plan)
}
