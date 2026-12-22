// Only reached inside the disposable document worker.
mod package;
mod text;
mod workbook;

use package::{Package, Xml, yes};
use storage::office::Location;

#[derive(Debug, Clone, Copy)]
enum Stop {
    Full,
    Protected,
    Unsupported,
    Invalid,
    Limit,
}
type Result<T> = std::result::Result<T, Stop>;

struct Output {
    body: String,
    cap: usize,
    units: usize,
    partial: bool,
}
impl Output {
    fn emit(&mut self, place: Location, text: &str) -> Result<()> {
        let start = self.body.len();
        place.mark(&mut self.body);
        let prefix = self.body.len();
        let mut space = false;
        for ch in text.chars() {
            if ch.is_whitespace() || ch.is_control() {
                space = self.body.len() > prefix;
                continue;
            }
            if self.body.len() + usize::from(space) + ch.len_utf8() > self.cap {
                if self.body.len() == prefix {
                    self.body.truncate(start)
                }
                return Err(Stop::Full);
            }
            if space {
                self.body.push(' ');
                space = false;
            }
            self.body.push(ch);
        }
        if self.body.len() == prefix {
            self.body.truncate(start);
        }
        Ok(())
    }
}
fn extract(input: &[u8], kind: &str, out: &mut Output) -> Result<()> {
    let mut pkg = Package::open(input)?;
    let root = pkg
        .relations("")?
        .take_one("officeDocument")
        .ok_or(Stop::Invalid)?;
    let mut supported = false;
    let mime = match kind {
        "docx" => "wordprocessingml.document",
        "xlsx" => "spreadsheetml.sheet",
        _ => "presentationml.presentation",
    };
    let expected = format!("application/vnd.openxmlformats-officedocument.{mime}.main+xml");
    pkg.visit("[Content_Types].xml", "Types", |event| {
        if let Xml::Start("Override", attrs) = event
            && attrs.get("PartName").trim_start_matches('/') == root
        {
            supported = attrs.get("ContentType") == expected;
        }
        Ok(())
    })?;
    if !supported {
        return Err(Stop::Unsupported);
    }
    match kind {
        "docx" => text::word(&mut pkg, &root, out),
        "xlsx" => workbook::read(&mut pkg, &root, out),
        _ => text::slides(&mut pkg, &root, out),
    }
}
pub(super) fn parse(input: &[u8], cap: usize, kind: &str) -> (usize, usize, String) {
    let mut out = Output {
        body: String::new(),
        cap,
        units: 0,
        partial: false,
    };
    let state = match extract(input, kind, &mut out) {
        Ok(()) if out.partial => 1,
        Ok(()) if out.body.is_empty() => 4,
        Ok(()) => 0,
        Err(Stop::Full) => 2,
        Err(reason) => {
            return (
                match reason {
                    Stop::Protected => 3,
                    Stop::Unsupported => 5,
                    Stop::Limit => 7,
                    _ => 6,
                },
                0,
                String::new(),
            );
        }
    };
    (state, out.units, out.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn archive(items: &[(&str, &str)]) -> Vec<u8> {
        let mut w = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        for (name, data) in items {
            w.start_file(
                *name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            w.write_all(data.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
    const ROOT: &str = "<Relationships><Relationship Id='m' Type='rel/officeDocument' Target='word/document.xml'/></Relationships>";
    const CT: &str = "<Types><Override PartName='/word/document.xml' ContentType='application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml'/></Types>";
    fn doc(xml: &str) -> Vec<u8> {
        archive(&[
            ("_rels/.rels", ROOT),
            ("[Content_Types].xml", CT),
            ("word/document.xml", xml),
        ])
    }
    #[test]
    fn reject_untrusted_resources() {
        for xml in [
            "<!DOCTYPE document SYSTEM 'file:///x'><document/>",
            "<document><p><t>&unknown;</t></p></document>",
            "<document><p></document>",
            "<document><p><t>never publish</t></p>",
        ] {
            assert_eq!(parse(&doc(xml), 100, "docx"), (6, 0, String::new()));
        }
        for xml in [
            format!("<document>{}</document>", "a".repeat(500000)),
            format!("<document>{}</document>", "<p>".repeat(70)),
        ] {
            assert_eq!(parse(&doc(&xml), 100, "docx").0, 7);
        }
        let data = archive(&[("../out", "x"), ("_rels/.rels", ROOT)]);
        assert!(matches!(Package::open(&data), Err(Stop::Invalid)));
        let data = archive(&[("_rels/.rels", &ROOT.replace("word/", "../"))]);
        assert_eq!(parse(&data, 100, "docx").0, 6);
        let external = ROOT.replace("Target=", "TargetMode='External' Target=");
        let data = archive(&[("_rels/.rels", &external)]);
        assert!(
            Package::open(&data)
                .unwrap()
                .relations("")
                .unwrap()
                .take_one("officeDocument")
                .is_none()
        );
        let data = doc("<document><p><t>éééé</t></p></document>");
        assert_eq!(parse(&data, 7, "docx").2.len(), 6);
        assert_eq!(parse(&data, 100, "pptx").0, 5);
    }
    #[test]
    fn untrusted_lengths_and_encryption_flags() {
        let mut data = doc("<document><p><t>Valid</t></p></document>");
        let directory = data.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        data[directory + 8] |= 1;
        assert_eq!(parse(&data, 100, "docx").0, 3);
        data[directory + 8] &= !1;
        data[directory + 24..directory + 28].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse(&data, 100, "docx").0, 6);
    }
}
