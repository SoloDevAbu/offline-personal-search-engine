// A bounded pass over the lexer's unquoted words. Fields and quoted text
// are already sealed as Value nodes and cannot be consumed here.
mod calendar;
use super::*;
use serde::Serialize;

const DAY_ONLY: &str =
    "Capture dates have day precision only. Remove the time or use modified or created";
#[derive(Debug, Deserialize, Default, Clone)]
#[serde(default)]
pub struct DateOptions {
    pub reference: Option<i64>,
    pub literal: bool,
    pub removed: Vec<usize>,
    pub edits: Vec<DateEdit>,
}
#[derive(Debug, Deserialize, Clone)]
pub struct DateEdit {
    pub index: usize,
    pub from: String,
    pub to: String,
}
#[derive(Debug, Serialize)]
pub struct Interpretation {
    pub reference: i64,
    pub next: i64,
    pub chips: Vec<Chip>,
}
#[derive(Debug, Serialize)]
pub struct Chip {
    pub index: usize,
    pub label: String,
    pub from: Option<String>,
    pub to: Option<String>,
}
pub(super) struct Clock<T> {
    pub zone: T,
    pub reference: i64,
    pub dated: bool,
}
impl<T: TimeZone> Clock<T> {
    fn day(&self, t: i64) -> Result<NaiveDate, String> {
        if !(-62135596800..=253370764799).contains(&t) {
            return Err("Reference time is out of range".into());
        }
        self.zone
            .timestamp_opt(t, 0)
            .single()
            .map(|v| v.date_naive())
            .ok_or_else(|| "Invalid reference time".into())
    }
    pub(super) fn today(&self) -> Result<NaiveDate, String> {
        self.day(self.reference)
    }
}

struct Bounds {
    lo: Option<i64>,
    hi: Option<i64>,
    first: Option<NaiveDate>,
    last: Option<NaiveDate>,
    label: String,
}
impl Bounds {
    fn days<T: TimeZone>(
        column: Column,
        first: Option<NaiveDate>,
        last: Option<NaiveDate>,
        clock: &Clock<T>,
    ) -> Result<Self, String> {
        let print = |d: NaiveDate| d.format("%b %-d, %Y").to_string();
        let label = match (first, last) {
            (Some(a), Some(b)) if a > b => {
                return Err("Start of range must not exceed its end".into());
            }
            (Some(a), Some(b)) if a == b => print(a),
            (Some(a), Some(b)) => format!("{} – {}", print(a), print(b)),
            (Some(a), _) => format!("{} onward", print(a)),
            (_, Some(b)) => format!("Through {}", print(b)),
            _ => return Err("Set at least one date".into()),
        };
        let (lo, hi) = calendar_bounds(column, first, last, &clock.zone)?;
        Ok(Self {
            lo,
            hi,
            first,
            last,
            label,
        })
    }
    fn seconds<T: TimeZone>(lo: i64, hi: i64, clock: &Clock<T>) -> Result<Self, String> {
        let first = clock.day(lo)?;
        let last = clock.day(hi)?;
        let fmt = |t: i64, full: bool| {
            let local = clock.zone.timestamp_opt(t, 0).unwrap().naive_local();
            local
                .format(if full {
                    "%b %-d, %Y %H:%M:%S"
                } else {
                    "%H:%M:%S"
                })
                .to_string()
        };
        Ok(Self {
            lo: Some(lo),
            hi: Some(hi),
            first: Some(first),
            last: Some(last),
            label: format!("{} – {}", fmt(lo, true), fmt(hi, first != last)),
        })
    }
}

#[derive(Clone, Copy)]
struct Words<'a>(&'a [Token]);
impl<'a> Words<'a> {
    fn at(self, n: usize) -> &'a str {
        match self.0.get(n) {
            Some(Token::Word(w)) => w,
            Some(Token::And) => "and",
            _ => "",
        }
    }
    fn skip(self, n: usize) -> Self {
        Self(self.0.get(n..).unwrap_or_default())
    }
}
fn kind(w: Words<'_>) -> Option<(&'static str, &'static str, &'static str, usize)> {
    Some(match (w.at(0), w.at(1)) {
        ("pdfs", _) => ("ext", "pdf", "PDFs", 1),
        ("pdf", "files") => ("ext", "pdf", "PDFs", 2),
        ("documents", _) => ("type", "document", "Documents", 1),
        ("spreadsheets", _) => ("ext", "xls,xlsx,ods,csv,tsv", "Spreadsheets", 1),
        ("excel", "files") => ("ext", "xls,xlsx", "Excel files", 2),
        ("presentations", _) => ("ext", "ppt,pptx", "PowerPoint presentations", 1),
        ("images" | "photos", _) => ("type", "image", "Images", 1),
        ("videos", _) => ("type", "video", "Videos", 1),
        ("audio", "files") => ("type", "audio", "Audio files", 2),
        ("archives", _) => ("type", "archive", "Archives", 1),
        ("files", _) => ("", "", "", 1),
        _ => return None,
    })
}
fn intent(word: &str) -> (Column, usize) {
    match word {
        "modified" | "changed" | "updated" | "edited" | "from" => (Column::Modified, 1),
        "created" => (Column::Created, 1),
        "taken" | "photographed" | "captured" => (Column::Taken, 1),
        _ => (Column::Modified, 0),
    }
}
struct Inferred {
    column: Column,
    bounds: Bounds,
    consumed: usize,
}
fn recognize<T: TimeZone>(w: Words<'_>, clock: &Clock<T>) -> Result<Option<Inferred>, String> {
    let (column, mut n) = intent(w.at(0));
    if n == 1 && w.at(0) != "from" && matches!(w.at(1), "on" | "in") && w.at(2) != "the" {
        n += 1
    }
    let Some((bounds, k)) = calendar::resolve(w.skip(n), column, clock)? else {
        return Ok(None);
    };
    Ok(Some(Inferred {
        column,
        bounds,
        consumed: n + k,
    }))
}

// Consume a leading file noun only in an unambiguous request frame.
// Keep quoted values, explicit fields and Boolean text in the original grammar.
fn subject(w: Words<'_>) -> Option<(&'static str, &'static str, &'static str, usize)> {
    let article = usize::from(matches!(w.at(0), "the" | "that" | "a" | "my" | "an"));
    let noun = w.skip(article);
    let (key, value, label, n) = match noun.at(0) {
        "screenshot" | "screenshots" => ("", "screen", "Prefer screenshots", 1),
        "document" => ("type", "document", "Documents", 1),
        "pdf" => ("ext", "pdf", "PDFs", 1),
        "presentation" | "powerpoint" => ("ext", "ppt,pptx", "PowerPoint presentations", 1),
        "spreadsheet" => ("ext", "xls,xlsx,ods,csv,tsv", "Spreadsheets", 1),
        "photo" | "photograph" | "photographs" | "image" | "picture" | "pictures" => {
            ("type", "image", "Images", 1)
        }
        "png" => ("ext", "png", "PNG images", 1),
        "jpeg" | "jpg" => ("ext", "jpg,jpeg", "JPEG images", 1),
        _ => kind(noun)?,
    };
    let rest = noun.skip(n);
    let extra = match (rest.at(0), rest.at(1), rest.at(2), rest.at(3)) {
        ("where", "i", "read", "about") => 4,
        ("about" | "of" | "containing" | "showing" | "with", a, _, _) if !a.is_empty() => {
            1 + usize::from(matches!(a, "a" | "an" | "the"))
        }
        ("i", verb, _, _) if intent(verb).1 == 1 => 1,
        (verb, _, _, _) if intent(verb).1 == 1 => 0,
        _ => return None,
    };
    if rest.at(extra).is_empty() {
        return None;
    }
    Some((key, value, label, article + n + extra))
}

pub(super) fn interpret<T: TimeZone>(
    mut raw: Vec<Token>,
    q: &crate::search::Query,
    clock: &mut Clock<T>,
    routing: &mut Intent,
) -> Result<(Vec<Token>, Option<Interpretation>), String> {
    let options = &q.dates;
    if options.removed.len() > 24 || options.edits.len() > 24 {
        return Err("Too many filter changes".into());
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut chips = vec![];
    let (mut i, mut terms, mut atoms) = (0, 0, 0);
    let mut index = 0;
    if q.smart {
        routing.precise = options.literal
            || q.scope != Scope::All
            || raw.iter().any(|token| match token {
                Token::Value(Expr::Text(t)) => t.field != Scope::Path,
                Token::And | Token::Or | Token::Not | Token::Open | Token::Close => true,
                _ => false,
            });
        if !routing.precise
            && let Some((key, value, label, n)) = subject(Words(&raw))
        {
            if !options.removed.contains(&index) {
                if key.is_empty() {
                    routing.screenshot = value == "screen";
                } else {
                    out.push(Token::Value(atom(key, value, false, q.scope, clock)?));
                    atoms += 1;
                }
                chips.push(Chip {
                    index,
                    label: label.into(),
                    from: None,
                    to: None,
                });
            }
            clock.dated = true;
            index += 1;
            i = n;
        }
    }
    // Describe negation without turning the chips into a separate AND list.
    // The original Boolean grammar still determines which operands it affects.
    let mut groups = vec![false];
    let mut negate = false;
    while i < raw.len() {
        let w = Words(&raw[i..]);
        if !options.literal && matches!(raw[i], Token::Word(_)) {
            let alias = kind(w);
            let offset = alias.map_or(0, |(_, _, _, n)| n);
            if let Some(Inferred {
                column,
                mut bounds,
                consumed,
            }) = recognize(w.skip(offset), clock)?
            {
                clock.dated = true;
                let prefix = if groups.last() == Some(&true) || negate {
                    "Inside NOT · "
                } else {
                    ""
                };
                negate = false;
                let mut nodes = vec![];
                if let Some((key, value, label, _)) = alias
                    && !key.is_empty()
                {
                    if !options.removed.contains(&index) {
                        nodes.push(atom(key, value, false, q.scope, clock)?);
                        chips.push(Chip {
                            index,
                            label: format!("{prefix}{label}"),
                            from: None,
                            to: None,
                        });
                    }
                    index += 1;
                    atoms += 1;
                }
                if !options.removed.contains(&index) {
                    if let Some(edit) = options.edits.iter().find(|e| e.index == index) {
                        let parse = |s: &str| (!s.is_empty()).then(|| date(s)).transpose();
                        bounds = Bounds::days(column, parse(&edit.from)?, parse(&edit.to)?, clock)?;
                    }
                    let field = match column {
                        Column::Created => "Created",
                        Column::Taken => "Taken",
                        _ => "Modified",
                    };
                    nodes.push(Expr::Meta(Filter::Range(column, bounds.lo, bounds.hi)));
                    chips.push(Chip {
                        index,
                        label: format!("{prefix}{field} · {}", bounds.label),
                        from: bounds.first.map(|d| d.to_string()),
                        to: bounds.last.map(|d| d.to_string()),
                    });
                }
                index += 1;
                atoms += 1;
                i += offset + consumed;
                out.push(Token::Value(combine(nodes, false)));
                continue;
            }
        }
        let token = match std::mem::replace(&mut raw[i], Token::Close) {
            Token::Word(text) => Token::Value(Expr::Text(Term {
                field: q.scope,
                text: if q.scope == Scope::Path {
                    text.replace('\\', "/")
                } else {
                    text
                },
                quoted: false,
            })),
            t => t,
        };
        match token {
            Token::Not => negate = true,
            Token::Open => {
                groups.push(negate || groups.last() == Some(&true));
                negate = false;
            }
            Token::Close => {
                groups.pop();
            }
            _ => negate = false,
        }
        terms += usize::from(matches!(token, Token::Value(Expr::Text(_))));
        atoms += usize::from(matches!(token, Token::Value(_)));
        out.push(token);
        i += 1;
    }
    if !q.semantic && terms > 8 {
        return Err("Use up to eight search terms".into());
    }
    if atoms > 24 {
        return Err("Use at most 24 terms and filters together".into());
    }
    let details = if clock.dated {
        let next = midnight(
            &clock.zone,
            clock.today()?.succ_opt().ok_or("Date too late")?,
        )?;
        Some(Interpretation {
            reference: clock.reference,
            next,
            chips,
        })
    } else {
        None
    };
    Ok((out, details))
}
