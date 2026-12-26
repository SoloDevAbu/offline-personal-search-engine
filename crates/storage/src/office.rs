// OFF1. The separators and base-16 digits are all unicode61 delimiters.
// No additional tokens, duplicate text, or per-cell rows. Source controls
// are normalized before encoding. FF separates passages, EOT ends a label.
#[derive(Clone, Copy)]
pub enum Location {
    Paragraph(u32),
    Heading(u32),
    Header,
    Footer,
    Footnote,
    Endnote,
    Sheet,
    Cell(u32, u32),
    Slide(u32),
    Notes(u32),
}
impl Location {
    pub fn mark(self, body: &mut String) {
        use Location::*;
        let (tag, mut n): (u8, u64) = match self {
            Heading(n) => (9, n.into()),
            Paragraph(n) => (0, n.into()),
            Header => (1, 0),
            Footer => (2, 0),
            Footnote => (3, 0),
            Endnote => (4, 0),
            Sheet => (5, 0),
            Cell(r, c) => (6, ((r as u64) << 14) | (c - 1) as u64),
            Slide(n) => (7, n.into()),
            Notes(n) => (8, n.into()),
        };
        body.push('\x0c');
        body.push((14 + tag) as char);
        while n != 0 {
            body.push((14 + (n & 15) as u8) as char);
            n >>= 4;
        }
        body.push('\x04');
    }
}
pub(crate) fn locate(before: &str, matched: &str, rest: &str) -> Option<String> {
    let (label, head) = before.rsplit_once('\x0c')?.1.split_once('\x04')?;
    let sheet = before
        .rsplit_once("\x0c\x13\x04")
        .and_then(|(_, v)| v.split('\x0c').next());
    describe(label, head, matched, rest, sheet)
}
pub fn describe(
    label: &str,
    head: &str,
    matched: &str,
    rest: &str,
    sheet: Option<&str>,
) -> Option<String> {
    let (tag, digits) = label.as_bytes().split_first()?;
    let n = digits.iter().rev().try_fold(0u64, |n, d| {
        n.checked_mul(16)?.checked_add(d.checked_sub(14)?.into())
    })?;
    Some(match tag.checked_sub(14)? {
        9 => format!("Heading {n}"),
        0 => format!("Paragraph {n}"),
        1 => "Header".into(),
        2 => "Footer".into(),
        3 => "Footnote".into(),
        4 => "Endnote".into(),
        5 => {
            let name = head
                .chars()
                .chain(matched.chars())
                .chain(rest.chars().take_while(|c| *c != '\x0c'))
                .filter(|c| !c.is_control())
                .take(64)
                .collect::<String>();
            format!("Sheet {name}")
        }
        6 => {
            let name = sheet?;
            let mut col = (n & 16383) + 1;
            let mut letters = String::new();
            while col > 0 {
                col -= 1;
                letters.insert(0, (b'A' + (col % 26) as u8) as char);
                col /= 26;
            }
            format!(
                "Sheet {} · {letters}{}",
                name.chars().take(64).collect::<String>(),
                n >> 14
            )
        }
        7 => format!("Slide {n}"),
        8 => format!("Slide {n} · Speaker notes"),
        _ => return None,
    })
}
