use std::collections::HashMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Byte positions address the original indexed UTF-8, never a normalized copy.
pub struct Chunk {
    pub ids: Vec<u16>,
    pub start: usize,
    pub end: usize,
    pub next: usize,
}
pub struct Tokenizer(HashMap<String, u16>);
impl Tokenizer {
    pub(super) fn new(vocab: &str) -> Self {
        Self(
            vocab
                .lines()
                .enumerate()
                .map(|(i, s)| (s.into(), i as u16))
                .collect(),
        )
    }
    pub(super) fn pieces(&self, text: &str, limit: usize) -> Vec<(u16, usize, usize)> {
        let mut out = vec![];
        let mut iter = text.char_indices().peekable();
        while let Some((start, c)) = iter.next() {
            if c.is_control() || c.is_whitespace() || c == '\u{fffd}' {
                continue;
            }
            let mut end = start + c.len_utf8();
            if c.is_alphanumeric() {
                while let Some(&(i, c)) = iter.peek() {
                    if !c.is_alphanumeric() && !is_combining_mark(c) {
                        break;
                    }
                    iter.next();
                    end = i + c.len_utf8();
                }
            }
            let base = out.len();
            if end - start <= 400 {
                let word = text[start..end]
                    .to_lowercase()
                    .nfd()
                    .filter(|&c| !is_combining_mark(c))
                    .collect::<String>();
                let mut tail = word.as_str();
                while !tail.is_empty() {
                    let mut size = tail.len();
                    let prefix = if out.len() == base { "" } else { "##" };
                    while size > 0 {
                        if let Some(&id) = self.0.get(&format!("{prefix}{}", &tail[..size])) {
                            out.push((id, start, end));
                            break;
                        }
                        size = tail.floor_char_boundary(size - 1);
                    }
                    if size == 0 {
                        out.truncate(base);
                        break;
                    }
                    tail = &tail[size..];
                }
            }
            if out.len() == base {
                out.push((100, start, end))
            }
            if out.len() >= limit {
                break;
            }
        }
        out
    }
    // Keep pages and Office labels separate. Pack overlapping windows within
    // a long passage and align both ends to whole words.
    pub fn next(&self, body: &str, offset: usize) -> Option<Chunk> {
        let mut pos = offset;
        while pos < body.len() {
            let rest = body.get(pos..)?;
            let window = &rest[..rest.floor_char_boundary(rest.len().min(8192))];
            let passage = window.split('\x0c').next()?;
            let pieces = self.pieces(passage, 127);
            let mut n = pieces.len().min(126);
            while n > 0 && n < pieces.len() && pieces[n - 1].1 == pieces[n].1 {
                n -= 1;
            }
            let mut next = pos + passage.len();
            if body.as_bytes().get(next) == Some(&12) {
                next += 1;
            }
            if n == 0 {
                if !pieces.is_empty() {
                    n = 1;
                    next = pos + pieces[0].2;
                } else {
                    pos = next;
                    continue;
                }
            } else if n < pieces.len() {
                let mut overlap = n.saturating_sub(20).max(1);
                while overlap < n && pieces[overlap].1 == pieces[0].1 {
                    overlap += 1;
                }
                next = pos + pieces[overlap].1;
            }
            return Some(Chunk {
                ids: pieces[..n].iter().map(|x| x.0).collect(),
                start: pos + pieces[0].1,
                end: pos + pieces[n - 1].2,
                next,
            });
        }
        None
    }
}
