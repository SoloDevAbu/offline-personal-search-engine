// Grammar: OR of ANDs, with juxtaposition meaning AND. Negation binds to
// the next atom or group. SQL and FTS syntax never enter this representation.
use chrono::{Days, Local, NaiveDate, TimeZone};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    All,
    Name,
    Path,
    Content,
    Ocr,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub field: Scope,
    pub text: String,
    pub quoted: bool,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Column {
    Size,
    Modified,
    Created,
    Width,
    Height,
    Taken,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    Extensions(Vec<String>),
    Categories(Vec<String>),
    Location(i64),
    Feature(super::visual::Feature),
    Colors(super::visual::Colors),
    // Inclusive bounds. Calendar ranges are converted from local half-open days.
    Range(Column, Option<i64>, Option<i64>),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Text(Term),
    Meta(Filter),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}

fn size(s: &str) -> Result<i64, String> {
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let factor = match &s[split..] {
        "" | "b" => 1,
        "kb" => 1024,
        "mb" => 1 << 20,
        "gb" => 1 << 30,
        _ => return Err("Use whole bytes, KB, MB or GB, for example 10MB".into()),
    };
    s[..split]
        .parse::<i64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .ok_or_else(|| "Enter a whole size within the 64-bit range".into())
}
fn date(s: &str) -> Result<NaiveDate, String> {
    if s.len() == 10
        && s.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
        && let Ok(day) = NaiveDate::parse_from_str(s, "%Y-%m-%d")
    {
        return Ok(day);
    }
    Err("Use a valid date in YYYY-MM-DD format".into())
}
fn midnight<T: TimeZone>(zone: &T, d: NaiveDate) -> Result<i64, String> {
    let start = d.and_hms_opt(0, 0, 0).unwrap();
    // Midnight can be ambiguous or skipped. Choose the first representable time.
    for minute in 0..1440 {
        if let Some(t) = zone
            .from_local_datetime(&(start + chrono::Duration::minutes(minute)))
            .earliest()
        {
            return Ok(t.timestamp());
        }
    }
    Err("That calendar day is unavailable in your time zone".into())
}
fn range(col: Column, s: &str) -> Result<Filter, String> {
    let endpoints = |v: &str| -> Result<(i64, i64), String> {
        if matches!(col, Column::Width | Column::Height) {
            let n = v
                .parse::<u32>()
                .map_err(|_| "Enter whole pixel dimensions")? as i64;
            return Ok((n, n));
        }
        if col == Column::Size {
            let n = size(v)?;
            return Ok((n, n));
        }
        let today = Local::now().date_naive();
        let (start, end) = match v {
            "today" => (today, today),
            "yesterday" => (today - Days::new(1), today - Days::new(1)),
            "week" => (today - Days::new(6), today),
            "month" => (today - Days::new(29), today),
            _ => {
                let d = date(v)?;
                (d, d)
            }
        };
        if col == Column::Taken {
            use chrono::Datelike;
            let key =
                |d: NaiveDate| i64::from(d.year()) * 10000 + i64::from(d.month() * 100 + d.day());
            return Ok((key(start), key(end)));
        }
        Ok((
            midnight(&Local, start)?,
            midnight(&Local, end.succ_opt().ok_or("Date too late")?)? - 1,
        ))
    };
    let (lo, hi) = if let Some((a, b)) = s.split_once("..") {
        (Some(endpoints(a)?.0), Some(endpoints(b)?.1))
    } else {
        let op = [">=", "<=", ">", "<"]
            .into_iter()
            .find(|op| s.starts_with(op))
            .unwrap_or("");
        let (a, b) = endpoints(&s[op.len()..])?;
        match op {
            ">=" => (Some(a), None),
            "<=" => (None, Some(b)),
            ">" => (
                Some(b.checked_add(1).ok_or("Size exceeds the supported range")?),
                None,
            ),
            "<" => (None, Some(a - 1)),
            _ => (Some(a), Some(b)),
        }
    };
    if matches!((lo,hi),(Some(a),Some(b)) if a>b) {
        return Err("Start of range must not exceed its end".into());
    }
    Ok(Filter::Range(col, lo, hi))
}
fn atom(key: &str, value: &str, quoted: bool, scope: Scope) -> Result<Expr, String> {
    let s = value.trim().to_lowercase();
    if s.is_empty() {
        return Err("Add a value after the field or inside the quotes".into());
    }
    let filter = match key {
        "" | "name" | "path" | "content" | "ocr" => {
            let field = match key {
                "name" => Scope::Name,
                "path" => Scope::Path,
                "content" => Scope::Content,
                "ocr" => Scope::Ocr,
                _ => scope,
            };
            let text = if field == Scope::Path {
                s.replace('\\', "/")
            } else {
                s
            };
            return Ok(Expr::Text(Term {
                field,
                text,
                quoted,
            }));
        }
        "ext" | "type" => {
            let mut items = Vec::new();
            for v in s.split(',') {
                if v.is_empty() || items.len() >= 12 {
                    return Err("Use up to 12 nonempty comma-separated values".into());
                }
                if key == "type"
                    && !matches!(
                        v,
                        "document" | "image" | "audio" | "video" | "archive" | "other"
                    )
                {
                    return Err("Choose document, image, audio, video, archive or other".into());
                }
                if !items.iter().any(|a| a == v) {
                    items.push(v.to_string())
                }
            }
            if key == "ext" {
                Filter::Extensions(items)
            } else {
                Filter::Categories(items)
            }
        }
        "location" => Filter::Location(
            s.parse::<i64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("Choose an indexed location")?,
        ),
        "size" => range(Column::Size, &s)?,
        "modified" => range(Column::Modified, &s)?,
        "created" => range(Column::Created, &s)?,
        "width" => range(Column::Width, &s)?,
        "height" => range(Column::Height, &s)?,
        "taken" => range(Column::Taken, &s)?,
        _ => super::visual::parse(key, &s)?,
    };
    Ok(Expr::Meta(filter))
}

#[derive(Debug, PartialEq)]
enum Token {
    Open,
    Close,
    And,
    Or,
    Not,
    Value(Expr),
}
fn lex(text: &str, scope: Scope) -> Result<Vec<Token>, String> {
    if text.len() > 512 || text.contains('\0') {
        return Err("Use up to 512 bytes without null characters".into());
    }
    let mut it = text.chars().peekable();
    let mut tokens = vec![];
    let (mut words, mut atoms) = (0, 0);
    while let Some(&c) = it.peek() {
        if c.is_whitespace() {
            it.next();
            continue;
        }
        if tokens.len() >= 64 {
            return Err("Simplify the query to at most 64 tokens".into());
        }
        if matches!(c, '(' | ')' | '-') {
            it.next();
            tokens.push(match c {
                '(' => Token::Open,
                ')' => Token::Close,
                _ => Token::Not,
            });
            continue;
        }
        let mut value = String::new();
        let mut key = String::new();
        let mut quoted = false;
        let mut escaped = false;
        while let Some(&c) = it.peek() {
            if c.is_whitespace() || matches!(c, '(' | ')') {
                break;
            }
            it.next();
            if c == '"' {
                if !value.is_empty() {
                    return Err("Add a space before the quoted phrase".into());
                }
                quoted = true;
                loop {
                    match it.next() {
                        None => return Err("Close the quoted phrase".into()),
                        Some('"') => break,
                        Some('\\') if matches!(it.peek(), Some('"') | Some('\\')) => {
                            value.push(it.next().unwrap())
                        }
                        Some(x) => value.push(x),
                    }
                }
                if it
                    .peek()
                    .is_some_and(|x| !x.is_whitespace() && !matches!(x, '(' | ')'))
                {
                    return Err("Add a space after the quoted phrase".into());
                }
                break;
            } else if c == ':' && key.is_empty() {
                if value.is_empty() {
                    return Err("Specify a field before the colon or quote the text".into());
                }
                key = value.to_lowercase();
                value.clear();
            } else if c == '\\' && matches!(it.peek(), Some('"' | '(' | ')' | ':' | '-')) {
                escaped = true;
                value.push(it.next().unwrap());
            } else {
                value.push(c)
            }
        }
        if key.is_empty() && !quoted && !escaped {
            let op = match value.as_str() {
                "AND" => Some(Token::And),
                "OR" => Some(Token::Or),
                "NOT" => Some(Token::Not),
                _ => None,
            };
            if let Some(op) = op {
                tokens.push(op);
                continue;
            }
        }
        let node = atom(&key, &value, quoted, scope)?;
        atoms += 1;
        words += usize::from(matches!(node, Expr::Text(_)));
        if words > 8 {
            return Err("Use up to eight search terms".into());
        }
        if atoms > 24 {
            return Err("Use at most 24 terms and filters together".into());
        }
        tokens.push(Token::Value(node));
    }
    Ok(tokens)
}
struct Parser(std::iter::Peekable<std::vec::IntoIter<Token>>);
impl Parser {
    fn expression(&mut self, depth: u8) -> Result<Expr, String> {
        let mut branches = vec![self.conjunction(depth)?];
        while self.0.peek() == Some(&Token::Or) {
            self.0.next();
            let next = self.conjunction(depth)?;
            if !branches.contains(&next) {
                branches.push(next)
            }
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(Expr::Or(branches))
        }
    }
    fn conjunction(&mut self, depth: u8) -> Result<Expr, String> {
        let mut nodes = vec![self.unary(depth)?];
        while !matches!(self.0.peek(), None | Some(Token::Or | Token::Close)) {
            if self.0.peek() == Some(&Token::And) {
                self.0.next();
            }
            let next = self.unary(depth)?;
            if !nodes.contains(&next) {
                nodes.push(next)
            }
        }
        if nodes.len() == 1 {
            Ok(nodes.pop().unwrap())
        } else {
            Ok(Expr::And(nodes))
        }
    }
    fn unary(&mut self, depth: u8) -> Result<Expr, String> {
        if depth > 8 {
            return Err("Limit grouping and NOT nesting to eight levels".into());
        }
        match self.0.next() {
            Some(Token::Not) => Ok(match self.unary(depth + 1)? {
                Expr::Not(inner) => *inner,
                value => Expr::Not(Box::new(value)),
            }),
            Some(Token::Open) => {
                let group = self.expression(depth + 1)?;
                if self.0.next() != Some(Token::Close) {
                    return Err("Close the parenthesis".into());
                }
                Ok(group)
            }
            Some(Token::Value(x)) => Ok(x),
            _ => Err("Expected a search term or filter. Quote literal AND, OR or NOT".into()),
        }
    }
}
pub fn parse(text: &str, scope: Scope) -> Result<Expr, String> {
    let mut parser = Parser(lex(text, scope)?.into_iter().peekable());
    if parser.0.peek().is_none() {
        return Ok(Expr::And(vec![]));
    }
    let result = parser.expression(0)?;
    if parser.0.next().is_some() {
        return Err("Remove the extra closing parenthesis".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Expr {
        parse(s, Scope::All).unwrap()
    }
    #[test]
    fn precedence_and_literals() {
        assert_eq!(p("a OR b AND NOT c"), p("a OR (b -c)"));
        assert_ne!(p("a OR b c"), p("(a OR b) c"));
        assert_eq!(p("report report"), p("report"));
        assert_eq!(
            p(r#"name:"say \"yes\"""#),
            Expr::Text(Term {
                field: Scope::Name,
                text: "say \"yes\"".into(),
                quoted: true
            })
        );
        assert_eq!(
            p(r#"path:"Projects\Client""#),
            p(r#"path:"projects/client""#)
        );
        for s in [
            "\"OR\"",
            "\"NOT\"",
            "\"AND\"",
            "and",
            "\"bad:filter\"",
            "foo-bar",
            r"a\(b\)",
        ] {
            assert!(matches!(p(s), Expr::Text(_)))
        }
    }
    #[test]
    fn bounded() {
        for s in [
            "()",
            "(x",
            "a AND",
            "OR b",
            "x OR OR y",
            "x )",
            "-",
            "name:",
            "size:-1",
            "size:9000000000000000GB",
            "size:2MB..1KB",
            "modified:2026-02-29",
            "created:2026-01-03..2026-01-01",
            "ext:pdf,",
            "type:folder",
            "\"",
            "a b c d e f g h i",
            "(((((((((x)))))))))",
            &"x".repeat(513),
            &"ext:txt ".repeat(25),
            &"-".repeat(65),
        ] {
            assert!(parse(s, Scope::All).is_err(), "{s}")
        }
        assert_eq!(p(" "), Expr::And(vec![]));
        assert_eq!(
            p("size:1MB..2MB"),
            Expr::Meta(Filter::Range(Column::Size, Some(1048576), Some(2097152)))
        );
    }
}
