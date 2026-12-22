// Stream populated cells only. Never allocate from dimension, spans, shared
// string counts, or a cell address supplied by the workbook.
use super::*;
use chrono::{Days, NaiveDate};
use std::collections::HashMap;
const COLS: u32 = 16384;
const ROWS: u32 = 1048576;

fn strings(pkg: &mut Package, path: &str) -> Result<Vec<String>> {
    let mut values = Vec::new();
    let mut buf = String::new();
    let (mut text, mut phonetic) = (false, false);
    pkg.visit(path, "sst", |event| {
        match event {
            Xml::Start("rPh", _) => phonetic = true,
            Xml::End("rPh") => phonetic = false,
            Xml::Start("t", _) => text = true,
            Xml::End("t") => text = false,
            Xml::Text(s) if text && !phonetic => buf.push_str(s),
            Xml::End("si") => {
                if values.len() >= 200_000 {
                    return Err(Stop::Limit);
                }
                values.push(std::mem::take(&mut buf));
            }
            _ => (),
        }
        Ok(())
    })?;
    Ok(values)
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Format {
    #[default]
    Raw,
    Hidden,
    Date,
    DateTime,
    Percent,
    Decimal,
}
fn styles(pkg: &mut Package, path: &str) -> Result<Vec<Format>> {
    let mut formats = Vec::new();
    let mut custom = HashMap::new();
    let mut cells = false;
    pkg.visit(path, "styleSheet", |event| {
        match event {
            Xml::Start("numFmt", a) => {
                if custom.len() >= 8192 {
                    return Err(Stop::Limit);
                }
                let fmt = match a.get("formatCode").to_ascii_lowercase().as_str() {
                    ";;;" => Format::Hidden,
                    "yyyy-mm-dd" | "mm/dd/yyyy" | "dd/mm/yyyy" | "m/d/yy" | "yyyy/mm/dd" => {
                        Format::Date
                    }
                    "yyyy-mm-dd hh:mm:ss"
                    | "yyyy-mm-dd h:mm:ss"
                    | "yyyy-mm-dd h:mm"
                    | "yyyy-mm-dd hh:mm" => Format::DateTime,
                    _ => Format::Raw,
                };
                custom.insert(a.get("numFmtId").to_owned(), fmt);
            }
            Xml::Start("cellXfs", _) => cells = true,
            Xml::End("cellXfs") => cells = false,
            Xml::Start("xf", a) if cells => {
                if formats.len() >= 65536 {
                    return Err(Stop::Limit);
                }
                formats.push(match a.get("numFmtId") {
                    "14" | "15" | "16" | "17" => Format::Date,
                    "22" => Format::DateTime,
                    "9" | "10" => Format::Percent,
                    "2" | "4" => Format::Decimal,
                    n => custom.get(n).copied().unwrap_or_default(),
                });
            }
            _ => (),
        }
        Ok(())
    })?;
    Ok(formats)
}
fn number(raw: &str, fmt: Format, mac: bool) -> Option<String> {
    let v = raw.parse::<f64>().ok().filter(|v| v.is_finite())?;
    match fmt {
        Format::Date | Format::DateTime if (0.0..2958466.0).contains(&v) => {
            if !mac && v.floor() == 60.0 {
                return None;
            }
            let date = if mac {
                NaiveDate::from_ymd_opt(1904, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(1899, 12, if v < 60. { 31 } else { 30 })
            }?
            .checked_add_days(Days::new(v as u64))?;
            if fmt == Format::Date {
                return Some(date.to_string());
            }
            let seconds = (v.fract() * 86400.).round() as u32;
            let date = date.checked_add_days(Days::new((seconds / 86400).into()))?;
            let s = seconds % 86400;
            Some(format!(
                "{date} {:02}:{:02}:{:02}",
                s / 3600,
                s / 60 % 60,
                s % 60
            ))
        }
        Format::Percent => Some(format!("{}%", v * 100.0)),
        Format::Decimal => Some(format!("{v:.2}")),
        _ => None,
    }
}
fn address(reference: &str, row: u32, last: u32) -> Result<(u32, u32)> {
    if reference.is_empty() {
        return if last < COLS && (1..=ROWS).contains(&row) {
            Ok((row, last + 1))
        } else {
            Err(Stop::Limit)
        };
    }
    let at = reference
        .find(|c: char| c.is_ascii_digit())
        .ok_or(Stop::Invalid)?;
    let (letters, digits) = reference.split_at(at);
    if !(1..=3).contains(&at) || !letters.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(Stop::Invalid);
    }
    let col = letters
        .bytes()
        .fold(0, |n, b| 26 * n + u32::from(b - b'A' + 1));
    let r = digits.parse().map_err(|_| Stop::Invalid)?;
    if col > COLS || !(1..=ROWS).contains(&r) {
        return Err(Stop::Limit);
    }
    Ok((r, col))
}
#[derive(Default)]
struct Book {
    strings: Vec<String>,
    formats: Vec<Format>,
    mac: bool,
    cells: usize,
}
impl Book {
    fn sheet(&mut self, pkg: &mut Package, path: &str, out: &mut Output) -> Result<()> {
        let mut hidden = vec![false; COLS as usize + 1];
        let (mut row, mut col, mut cell_row) = (0u32, 0u32, 0u32);
        let (mut hide_row, mut capture, mut phonetic) = (false, false, false);
        let mut cell = false;
        let mut data = false;
        let mut spans = 0;
        let mut buf = String::new();
        let mut kind = String::new();
        let mut fmt = Format::Raw;
        pkg.visit(path, "worksheet", |event| {
            match event {
                Xml::Start("col", a)
                    if yes(a.get("hidden")) || a.get("width").parse::<f32>() == Ok(0.) =>
                {
                    spans += 1;
                    if spans > 16384 {
                        return Err(Stop::Limit);
                    }
                    let min = a.get("min").parse::<usize>().map_err(|_| Stop::Invalid)?;
                    let max = a.get("max").parse::<usize>().map_err(|_| Stop::Invalid)?;
                    hidden.get_mut(min..=max).ok_or(Stop::Limit)?.fill(true);
                }
                Xml::Start("sheetData", _) => data = true,
                Xml::End("sheetData") => data = false,
                _ if !data => (),
                Xml::Start("row", a) => {
                    row = if a.get("r").is_empty() {
                        row + 1
                    } else {
                        a.get("r").parse().map_err(|_| Stop::Invalid)?
                    };
                    if row == 0 || row > ROWS {
                        return Err(Stop::Limit);
                    }
                    col = 0;
                    hide_row = yes(a.get("hidden")) || a.get("ht").parse::<f32>() == Ok(0.);
                }
                Xml::Start("c", a) => {
                    self.cells += 1;
                    if self.cells > 200_000 {
                        return Err(Stop::Limit);
                    }
                    (cell_row, col) = address(a.get("r"), row, col)?;
                    fmt = a
                        .get("s")
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| self.formats.get(n))
                        .copied()
                        .unwrap_or_default();
                    cell = !hide_row && !hidden[col as usize] && fmt != Format::Hidden;
                    kind.clear();
                    kind.push_str(a.get("t"));
                    buf.clear();
                }
                Xml::Start("rPh", _) => phonetic = true,
                Xml::End("rPh") => phonetic = false,
                Xml::Start("t", _) if kind == "inlineStr" && !phonetic => capture = true,
                Xml::Start("v", _) => capture = true,
                Xml::End("t" | "v") => capture = false,
                Xml::Text(s) if cell && capture => buf.push_str(s),
                Xml::End("c") if cell => {
                    cell = false;
                    if buf.is_empty() {
                        return Ok(());
                    }
                    let rendered;
                    let value = match kind.as_str() {
                        "s" => match buf
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| self.strings.get(i))
                        {
                            Some(s) => s,
                            None => {
                                out.partial = true;
                                return Ok(());
                            }
                        },
                        "b" => {
                            if yes(buf.trim()) {
                                "TRUE"
                            } else {
                                "FALSE"
                            }
                        }
                        "" | "n" => {
                            rendered = number(buf.trim(), fmt, self.mac);
                            rendered.as_deref().unwrap_or(&buf)
                        }
                        _ => &buf,
                    };
                    out.emit(Location::Cell(cell_row, col), value)?;
                }
                _ => (),
            }
            Ok(())
        })
    }
}
pub(super) fn read(pkg: &mut Package, root: &str, out: &mut Output) -> Result<()> {
    let mut book = Book::default();
    let mut rels = pkg.relations(root)?;
    let mut sheets = Vec::new();
    pkg.visit(root, "workbook", |event| {
        match event {
            Xml::Start("workbookPr", a) => book.mac = yes(a.get("date1904")),
            Xml::Start("sheet", a) if matches!(a.get("state"), "" | "visible") => {
                if sheets.len() >= 256 || a.get("name").chars().count() > 64 {
                    return Err(Stop::Limit);
                }
                if a.get("name").trim().is_empty() {
                    return Err(Stop::Invalid);
                }
                sheets.push((a.get("name").to_owned(), a.rel().to_owned()))
            }
            _ => (),
        }
        Ok(())
    })?;
    out.units = sheets.len();
    if let Some(path) = rels.take_one("sharedStrings") {
        book.strings = strings(pkg, &path)?;
    }
    if let Some(path) = rels.take_one("styles") {
        book.formats = styles(pkg, &path)?;
    }
    for (name, id) in sheets {
        let Some(path) = rels.take(&id, "worksheet") else {
            out.partial = true;
            continue;
        };
        out.emit(Location::Sheet, &name)?;
        book.sheet(pkg, &path, out)?;
    }
    Ok(())
}
