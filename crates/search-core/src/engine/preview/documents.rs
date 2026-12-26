use super::*;
const LIMIT: usize = 16 * 1024;
#[derive(Serialize, Debug)]
pub struct Section {
    pub label: String,
    pub text: String,
    pub line: usize,
}

fn clip(value: &str, matched: Option<&str>) -> String {
    if value.len() <= LIMIT {
        return value.into();
    }
    let pos = matched.and_then(|m| value.find(m)).unwrap_or(0);
    let i = value.floor_char_boundary(pos.saturating_sub(LIMIT / 3).min(value.len() - LIMIT));
    let end = value.floor_char_boundary(i + LIMIT);
    format!(
        "{}{}{}",
        if i > 0 { "…" } else { "" },
        &value[i..end],
        if end < value.len() { "…" } else { "" }
    )
}

impl Engine {
    pub(super) fn document(
        &self,
        src: &Source,
        q: &PreviewRequest,
        stop: &impl Fn() -> bool,
    ) -> Response<Preview> {
        if src.cap == 0 {
            return Err("Text indexing is off. No extracted preview is stored.");
        }
        if src.status.ends_with("|Protected") {
            return Err("Protected document.");
        }
        if q.matched.as_ref().is_some_and(|v| v.len() > 1024)
            || q.location.as_ref().is_some_and(|v| v.len() > 512)
        {
            return Err(GONE);
        }
        // Copy just this indexed record. No new extraction, inference or I/O on the original.
        let (native, ocr) = {
            let db = Database::reader(&self.file).map_err(|_| GONE)?;
            db.connection().query_row(
                "SELECT (SELECT body FROM docs WHERE rowid=?1),
                 (SELECT body FROM recognized WHERE rowid=?1 AND EXISTS(SELECT 1 FROM ocr_eligible WHERE id=?1))
                 FROM settings WHERE cap=?2 AND cap>0",
                (src.id,src.cap),|r|Ok((r.get::<_,Option<String>>(0)?.unwrap_or_default(),r.get::<_,Option<String>>(1)?.unwrap_or_default()))
            ).map_err(|_|GONE)?
        };
        if stop() {
            return Err(CANCELLED);
        }
        let format = src.ext.clone();
        let mut truncated = src.status.ends_with("Truncated") || src.status.ends_with("Partial");
        if format == "pdf" {
            let count = src
                .status
                .split('|')
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let parts = count.max(ocr.split('\x0c').count()).clamp(1, 4096);
            let part = q.part.unwrap_or(1).clamp(1, parts);
            let mut sections = vec![];
            for (label, body) in [("Extracted text", &native), ("OCR", &ocr)] {
                if let Some(value) = body
                    .split('\x0c')
                    .nth(part - 1)
                    .filter(|v| !v.trim().is_empty())
                {
                    truncated |= value.len() > LIMIT;
                    sections.push(Section {
                        label: label.into(),
                        text: clip(value, q.matched.as_deref()),
                        line: 0,
                    });
                    break;
                }
            }
            return Ok(Preview::Document {
                format,
                part,
                parts,
                sections,
                truncated,
            });
        }
        if native.is_empty() {
            return Err("No indexed text is available for this file.");
        }
        if kind(&format).1 {
            let mut rest = native.as_str();
            let (mut parts, mut part, mut line) = (0, 0, 1);
            let mut sections = vec![];
            let mut found = false;
            let needle = q.matched.as_ref().map(|s| s.to_lowercase());
            while !rest.is_empty() {
                if stop() {
                    return Err(CANCELLED);
                }
                let end = rest.floor_char_boundary(LIMIT.min(rest.len()));
                let prefix = &rest[..end];
                let mut breaks = prefix.match_indices('\n').map(|(i, _)| i + 1).take(200);
                let mut lines = 0;
                let last = breaks.by_ref().inspect(|_| lines += 1).last();
                let n = if lines == 200 || end < rest.len() {
                    last.unwrap_or(end)
                } else {
                    end
                };
                let (chunk, next) = rest.split_at(n);
                parts += 1;
                let hit = !found
                    && q.part.is_none()
                    && needle
                        .as_ref()
                        .is_some_and(|m| chunk.to_lowercase().contains(m));
                if hit || part == 0 || q.part.is_some_and(|p| p >= parts) {
                    found |= hit;
                    part = parts;
                    sections = vec![Section {
                        label: String::new(),
                        text: chunk.into(),
                        line,
                    }];
                }
                line += lines;
                rest = next;
            }
            return Ok(Preview::Document {
                format,
                part,
                parts,
                sections,
                truncated,
            });
        }

        // OFF1 windows stop at sheet and slide boundaries. Keep only the
        // requested window (or the first one containing the match).
        let mut sheet = None;
        let mut group = String::new();
        let (mut part, mut parts) = (0, 0);
        let mut sections = vec![];
        let mut current = vec![];
        let mut used = 0;
        let mut found = false;
        for (i, block) in native.split('\x0c').skip(1).enumerate() {
            if i % 128 == 0 && stop() {
                return Err(CANCELLED);
            }
            let (tag, value) = block.split_once('\x04').ok_or(GONE)?;
            let label = storage::office::describe(tag, value, "", "", sheet).ok_or(GONE)?;
            let new_group = match format.as_str() {
                "xlsx" if tag == "\x13" => {
                    sheet = Some(value);
                    Some(label.clone())
                }
                "pptx" => Some(label.split(" ·").next().unwrap().into()),
                _ => None,
            };
            let boundary = new_group.as_ref().is_some_and(|s| *s != group);
            if let Some(name) = new_group {
                group = name
            }
            if parts == 0 || boundary || current.len() == 48 || used + value.len() > LIMIT {
                parts += 1;
                used = 0;
                current.clear();
            }
            used += value.len();
            let hit = !found
                && q.part.is_none()
                && q.location.as_deref() == Some(&label)
                && q.matched
                    .as_deref()
                    .is_none_or(|needle| value.contains(needle));
            current.push((label, value));
            if hit || part == 0 || q.part.is_some_and(|p| p >= parts) {
                part = parts;
                found |= hit;
            }
            if part == parts {
                if current.len() == 1 || hit {
                    sections.clear();
                    for (name, passage) in &current[..current.len() - 1] {
                        sections.push(Section {
                            label: name.clone(),
                            text: clip(passage, None),
                            line: 0,
                        });
                    }
                }
                let (name, passage) = current.last().unwrap();
                truncated |= passage.len() > LIMIT;
                sections.push(Section {
                    label: name.clone(),
                    text: clip(passage, q.matched.as_deref()),
                    line: 0,
                });
            }
        }
        if parts == 0 {
            return Err("No extracted passages.");
        }
        Ok(Preview::Document {
            format,
            part,
            parts,
            sections,
            truncated,
        })
    }
}
