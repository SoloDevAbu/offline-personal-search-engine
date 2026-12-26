use super::*;
use std::collections::HashSet;

#[derive(Default)]
struct References {
    headers: Vec<(&'static str, String)>,
    hidden: bool,
}

// A run can split even a single word. Only explicit breaks, tabs and
// paragraph boundaries introduce whitespace. Skip hidden subtrees.
fn paragraphs(
    pkg: &mut Package,
    path: &str,
    root: &str,
    place: Option<Location>,
    out: &mut Output,
) -> Result<References> {
    let mut refs = References::default();
    let mut stack = Vec::<(u32, String, bool)>::new();
    let mut paragraph = 0;
    let mut text = false;
    let mut skip = 0;
    let mut hide_run = false;

    pkg.visit(path, root, |event| {
        if skip > 0 {
            match event {
                Xml::Start(..) => skip += 1,
                Xml::End(_) => skip -= 1,
                _ => (),
            }
            return Ok(());
        }
        match event {
            Xml::Start("sld", a) if matches!(a.get("show"), "0" | "false" | "off") => {
                refs.hidden = true;
                skip = 1;
            }
            Xml::Start(
                "del" | "moveFrom" | "fallback" | "Fallback" | "rPrChange" | "extLst" | "comment",
                _,
            ) => skip = 1,
            Xml::Start("footnote" | "endnote", a) if !matches!(a.get("w:type"), "" | "normal") => {
                skip = 1
            }
            Xml::Start("headerReference" | "footerReference", _) if refs.headers.len() >= 2048 => {
                return Err(Stop::Limit);
            }
            Xml::Start(name @ ("headerReference" | "footerReference"), a) => {
                refs.headers.push((
                    if name == "headerReference" {
                        "header"
                    } else {
                        "footer"
                    },
                    a.rel().into(),
                ));
            }
            Xml::Start("cNvPr", a) if yes(a.get("hidden")) => skip = 3, // cNvPr, nv*Pr, shape or group
            Xml::Start("ph", a)
                if matches!(a.get("type"), "sldNum" | "dt" | "ftr" | "hdr" | "sldImg") =>
            {
                skip = 4
            }
            Xml::Start("p", _) => {
                paragraph += 1;
                if paragraph > 100_000 {
                    return Err(Stop::Limit);
                }
                stack.push((paragraph, String::new(), false));
            }
            Xml::Start("pStyle", a) if place.is_none() => {
                let style = a.get("w:val").to_ascii_lowercase();
                if let Some(p) = stack.last_mut() {
                    p.2 = style.starts_with("heading") || style == "title";
                }
            }
            Xml::End("p") => {
                if let Some((n, buf, heading)) = stack.pop() {
                    out.emit(
                        place.unwrap_or(if heading {
                            Location::Heading(n)
                        } else {
                            Location::Paragraph(n)
                        }),
                        &buf,
                    )?;
                }
            }
            Xml::Start("r", _) | Xml::End("r") => hide_run = false,
            Xml::Start("vanish" | "webHidden", a)
                if !matches!(a.get("w:val"), "0" | "false" | "off") =>
            {
                hide_run = true
            }
            Xml::Start("t", _) => text = true,
            Xml::End("t") => text = false,
            Xml::Start("br" | "tab" | "cr", _) => {
                if let Some((_, buf, _)) = stack.last_mut() {
                    buf.push(' ')
                }
            }
            Xml::Text(s) if text && !hide_run => {
                if let Some((_, buf, _)) = stack.last_mut() {
                    buf.push_str(s)
                }
            }
            _ => (),
        }
        Ok(())
    })?;
    Ok(refs)
}

pub(super) fn word(pkg: &mut Package, root: &str, out: &mut Output) -> Result<()> {
    let mut rels = pkg.relations(root)?;
    let refs = paragraphs(pkg, root, "document", None, out)?;
    let mut seen = HashSet::new();
    let mut ids = HashSet::new();
    for (kind, id) in refs.headers {
        if !ids.insert(id.clone()) {
            continue;
        }
        let Some(path) = rels.take(&id, kind) else {
            out.partial = true;
            continue;
        };
        if seen.insert(path.clone()) {
            let (tag, place) = if kind == "header" {
                ("hdr", Location::Header)
            } else {
                ("ftr", Location::Footer)
            };
            paragraphs(pkg, &path, tag, Some(place), out)?;
        }
    }
    for (kind, place) in [
        ("footnotes", Location::Footnote),
        ("endnotes", Location::Endnote),
    ] {
        if let Some(path) = rels.take_one(kind) {
            paragraphs(pkg, &path, kind, Some(place), out)?;
        }
    }
    Ok(())
}
pub(super) fn slides(pkg: &mut Package, root: &str, out: &mut Output) -> Result<()> {
    let mut rels = pkg.relations(root)?;
    let mut order = Vec::new();
    let mut in_list = false;
    pkg.visit(root, "presentation", |event| {
        match event {
            Xml::Start("sldIdLst", _) => in_list = true,
            Xml::End("sldIdLst") => in_list = false,
            Xml::Start("sldId", a) if in_list => {
                if order.len() >= 1024 {
                    return Err(Stop::Limit);
                }
                order.push(a.rel().to_owned());
            }
            _ => (),
        }
        Ok(())
    })?;
    out.units = order.len();
    for (i, id) in order.iter().enumerate() {
        let Some(path) = rels.take(id, "slide") else {
            out.partial = true;
            continue;
        };
        let n = i as u32 + 1;
        let refs = paragraphs(pkg, &path, "sld", Some(Location::Slide(n)), out)?;
        if !refs.hidden
            && let Some(notes) = pkg.relations(&path)?.take_one("notesSlide")
        {
            paragraphs(pkg, &notes, "notes", Some(Location::Notes(n)), out)?;
        }
    }
    Ok(())
}
