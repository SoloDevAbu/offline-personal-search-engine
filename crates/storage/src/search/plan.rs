use super::{PAGE, Query, parser::*, quote};
use rusqlite::{Connection, types::Value};

#[derive(Default)]
pub(super) struct Plan {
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
                };
                let condition = match (lo, hi) {
                    (Some(a), Some(b)) => {
                        format!("{key} BETWEEN {} AND {}", self.bind(*a), self.bind(*b))
                    }
                    (Some(a), _) => format!("{key}>={}", self.bind(*a)),
                    (_, Some(b)) => format!("{key}<={}", self.bind(*b)),
                    _ => unreachable!(),
                };
                if matches!(column, Column::Created) {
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
        format!(
            "EXISTS(SELECT 1 FROM docs WHERE rowid=files.id AND docs MATCH {})",
            self.bind(quote(&t.text))
        )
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
                    parts.push(format!("instr(replace(files.parent,'\\','/'),{needle})>0"));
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
                    sources.push(format!("SELECT rowid FROM docs WHERE docs MATCH {q}"))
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
            Expr::Text(t) => {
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
    // Mutually exclusive ordered buckets stop after one page. The prefix
    // ranges use the filename B-tree. Later stages stream FTS postings.
    fn ranked(&mut self, t: &Term, extra: &str, bm25: bool) -> String {
        let mut buckets = Vec::new();
        let mut push = |sql: String| buckets.push(format!("SELECT id FROM ({sql} LIMIT -1)"));
        let v = if t.filename() {
            self.bind(t.text.clone())
        } else {
            String::new()
        };
        if t.filename() {
            let hi = self.bind(upper(&t.text));
            let stem_lo = self.bind(format!("{}.", t.text));
            let stem_hi = self.bind(format!("{}/", t.text));
            let stem = format!("(ext!='' AND name={v}||'.'||ext)");
            push(format!(
                "SELECT id FROM files INDEXED BY filename WHERE name={v}{extra} ORDER BY id DESC"
            ));
            push(format!(
                "SELECT id FROM files INDEXED BY filename WHERE name>={stem_lo} AND name<{stem_hi} AND {stem}{extra} ORDER BY name,id"
            ));
            push(format!(
                "SELECT id FROM files INDEXED BY filename WHERE name>{v} AND name<{hi} AND NOT {stem}{extra} ORDER BY name,id"
            ));
            if !t.short() {
                let token = [" ", "-", "_", "."]
                    .map(|sep| format!("name : {}", quote(&format!("{sep}{}", t.text))))
                    .join(" OR ");
                for pattern in [
                    token.clone(),
                    format!("name : {} NOT ({token})", quote(&t.text)),
                ] {
                    let pat = self.bind(pattern);
                    push(format!(
                        "SELECT files.id FROM names CROSS JOIN files ON files.id=names.rowid WHERE names MATCH {pat} AND instr(files.name,{v})>1{extra} ORDER BY names.rowid DESC"
                    ));
                }
            }
        }
        let mut suppress = String::new();
        if t.filename() {
            suppress = if t.short() {
                format!(" AND instr(files.name,{v})!=1")
            } else {
                format!(" AND instr(files.name,{v})=0")
            }
        }
        if t.contents() {
            let q = self.bind(quote(&t.text));
            let order = if bm25 {
                "bm25(docs),files.modified DESC,files.id DESC"
            } else {
                "docs.rowid DESC"
            };
            push(format!(
                "SELECT files.id FROM docs CROSS JOIN files ON files.id=docs.rowid WHERE docs MATCH {q}{suppress}{extra} ORDER BY {order}"
            ));
            suppress += &format!(
                " AND NOT EXISTS(SELECT 1 FROM docs WHERE rowid=files.id AND docs MATCH {q})"
            );
        }
        if t.parent() {
            if t.short() {
                let q = self.bind(t.text.clone());
                push(format!(
                    "SELECT id FROM files WHERE instr(replace(files.parent,'\\','/'),{q})>0{extra} ORDER BY id DESC"
                ));
            } else {
                let pattern = self.bind(t.parent_pattern());
                push(format!(
                    "SELECT files.id FROM names CROSS JOIN files ON files.id=names.rowid WHERE names MATCH {pattern}{suppress}{extra} ORDER BY names.rowid DESC"
                ));
            }
        }
        if buckets.is_empty() {
            "SELECT id FROM files WHERE 0".into()
        } else {
            buckets.join(" UNION ALL ")
        }
    }
}

impl Term {
    fn short(&self) -> bool {
        self.text.chars().count() < 3
    }
    pub fn contents(&self) -> bool {
        matches!(self.field, Scope::All | Scope::Content)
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
        } else {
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

pub(super) fn compile(
    db: &Connection,
    q: &Query,
    expr: &Expr,
    order: &str,
) -> rusqlite::Result<Plan> {
    let mut plan = Plan::default();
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
    let sql = if let Some(t) = driver {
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
        let ids = plan.ranked(t, &extra, bm25);
        format!("SELECT {columns} FROM ({ids}) results CROSS JOIN files ON files.id=results.id")
    } else {
        let seed = if terms.is_empty() {
            None
        } else {
            plan.seed(expr)
        };
        let mut predicate = plan.predicate(expr);
        if let Some(ids) = seed {
            predicate = format!("files.id IN ({ids}) AND {predicate}")
        }
        let score = if relevance && !terms.is_empty() {
            format!("{} DESC,", plan.score(expr))
        } else {
            String::new()
        };
        format!("SELECT {columns} FROM files WHERE {predicate} ORDER BY {score}{order}")
    };
    let limit = plan.bind((PAGE + 1) as i64);
    let offset = plan.bind(q.offset as i64);
    plan.sql = format!("{sql} LIMIT {limit} OFFSET {offset}");
    Ok(plan)
}
