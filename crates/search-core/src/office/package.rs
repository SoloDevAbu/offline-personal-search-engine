use super::{Result, Stop};
use quick_xml::{Reader, XmlVersion, events::Event};
use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Read},
};
use zip::{CompressionMethod, ZipArchive};

const MIB: u64 = 1 << 20;
pub(super) struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    remaining: u64,
    events: usize,
}
#[derive(Default)]
pub(super) struct Relations(HashMap<String, (String, String)>);
impl Relations {
    pub fn take_one(&mut self, kind: &str) -> Option<String> {
        let id = self
            .0
            .iter()
            .filter(|(_, v)| v.0 == kind)
            .map(|(k, _)| k)
            .min()?
            .clone();
        self.take(&id, kind)
    }
    pub fn take(&mut self, id: &str, kind: &str) -> Option<String> {
        self.0.remove(id).filter(|v| v.0 == kind).map(|v| v.1)
    }
}
pub(super) fn yes(s: &str) -> bool {
    matches!(s, "1" | "true" | "on")
}
pub(super) struct Attrs(Vec<(String, String)>);
impl Attrs {
    pub fn get(&self, k: &str) -> &str {
        self.0.iter().find(|a| a.0 == k).map_or("", |a| &a.1)
    }
    pub fn rel(&self) -> &str {
        self.0
            .iter()
            .find(|a| a.0.ends_with(":id"))
            .map_or("", |a| &a.1)
    }
}
pub(super) enum Xml<'a> {
    Start(&'a str, Attrs),
    End(&'a str),
    Text(&'a str),
}

// Package URIs are never converted to filesystem paths. Only local,
// explicitly referenced parts can be selected for inflation.
fn target(base: &str, part: &str) -> Result<String> {
    if part.starts_with("//") || part.contains(['\\', ':', '\0']) {
        return Err(Stop::Invalid);
    }
    let mut path = Vec::new();
    if !part.starts_with('/') {
        path.extend(base.split('/').filter(|p| !p.is_empty()));
    }
    for component in part.split('/') {
        match component {
            "" | "." => (),
            ".." => {
                path.pop().ok_or(Stop::Invalid)?;
            }
            p => path.push(p),
        }
    }
    let s = path.join("/");
    if s.is_empty() || s.len() > 1024 {
        return Err(Stop::Invalid);
    }
    Ok(s)
}
impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        if bytes.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
            let marker: Vec<_> = "EncryptedPackage"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            return Err(if bytes.windows(marker.len()).any(|w| w == marker) {
                Stop::Protected
            } else {
                Stop::Unsupported
            });
        }
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| Stop::Invalid)?;
        if archive.len() > 2048 {
            return Err(Stop::Limit);
        }
        let mut names = HashSet::new();
        for i in 0..archive.len() {
            let entry = archive.by_index_data(i).map_err(|_| Stop::Invalid)?;
            if entry.encrypted() {
                return Err(Stop::Protected);
            }
            let name = entry.name().map_err(|_| Stop::Invalid)?;
            if entry.is_symlink()
                || name.len() > 1024
                || name.contains(['\\', ':', '\0'])
                || name
                    .trim_end_matches('/')
                    .split('/')
                    .any(|p| matches!(p, "." | ".." | ""))
                || !names.insert(name.to_ascii_lowercase())
            {
                return Err(Stop::Invalid);
            }
        }
        if archive
            .has_overlapping_entries()
            .map_err(|_| Stop::Invalid)?
        {
            return Err(Stop::Invalid);
        }
        Ok(Self {
            archive,
            remaining: 48 * MIB,
            events: 1_500_000,
        })
    }

    pub fn relations(&mut self, source: &str) -> Result<Relations> {
        let (dir, file) = source
            .rsplit_once('/')
            .map_or(("", source), |(dir, file)| (&source[..dir.len() + 1], file));
        let path = format!("{dir}_rels/{file}.rels");
        let mut rels = Relations::default();
        if self.archive.index_for_name(&path).is_none() {
            return Ok(rels);
        }
        self.visit(&path, "Relationships", |event| {
            if let Xml::Start("Relationship", a) = event
                && matches!(a.get("TargetMode"), "" | "Internal")
                && let Some((_, kind)) = a.get("Type").rsplit_once('/')
                && matches!(
                    kind,
                    "officeDocument"
                        | "header"
                        | "footer"
                        | "footnotes"
                        | "endnotes"
                        | "sharedStrings"
                        | "styles"
                        | "worksheet"
                        | "slide"
                        | "notesSlide"
                )
            {
                if rels.0.len() >= 2048 || a.get("Id").len() > 256 {
                    return Err(Stop::Limit);
                }
                let value = (kind.to_owned(), target(dir, a.get("Target"))?);
                if rels.0.insert(a.get("Id").into(), value).is_some() {
                    return Err(Stop::Invalid);
                }
            }
            Ok(())
        })?;
        Ok(rels)
    }

    pub fn visit(
        &mut self,
        path: &str,
        root: &str,
        mut handle: impl FnMut(Xml) -> Result<()>,
    ) -> Result<()> {
        let entry = self.archive.by_name(path).map_err(|_| Stop::Invalid)?;
        if !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(Stop::Unsupported);
        }
        let limit = self.remaining.min(16 * MIB).min(
            entry
                .compressed_size()
                .saturating_mul(250)
                .saturating_add(65536),
        );
        let size = entry.size();
        if size > limit {
            return Err(Stop::Limit);
        }
        let mut data = Vec::new();
        entry
            .take(limit + 1)
            .read_to_end(&mut data)
            .map_err(|_| Stop::Invalid)?;
        if data.len() as u64 > limit {
            return Err(Stop::Limit);
        }
        if data.len() as u64 != size {
            return Err(Stop::Invalid);
        }
        self.remaining -= size;
        let xml = std::str::from_utf8(&data).map_err(|_| Stop::Unsupported)?;
        let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}'));
        reader.config_mut().expand_empty_elements = true;
        let mut depth = 0;
        let mut seen = false;
        loop {
            self.events = self.events.checked_sub(1).ok_or(Stop::Limit)?;
            match reader.read_event().map_err(|_| Stop::Invalid)? {
                Event::Eof => {
                    return if depth == 0 && seen {
                        Ok(())
                    } else {
                        Err(Stop::Invalid)
                    };
                }
                Event::DocType(_) => return Err(Stop::Invalid),
                Event::Start(start) => {
                    let local = start.local_name();
                    let name = local.as_ref();
                    if depth == 0 && (seen || name != root) {
                        return Err(Stop::Invalid);
                    }
                    seen = true;
                    depth += 1;
                    if depth > 64 || start.len() > 65536 {
                        return Err(Stop::Limit);
                    }
                    let mut attrs = Vec::new();
                    for attr in start.attributes() {
                        if attrs.len() >= 128 {
                            return Err(Stop::Limit);
                        }
                        let a = attr.map_err(|_| Stop::Invalid)?;
                        attrs.push((
                            a.key.0.to_string(),
                            a.normalized_value(XmlVersion::Implicit1_0)
                                .map_err(|_| Stop::Invalid)?
                                .into_owned(),
                        ));
                    }
                    handle(Xml::Start(name, Attrs(attrs)))?;
                }
                Event::End(end) => {
                    depth -= 1;
                    handle(Xml::End(end.local_name().as_ref()))?;
                }
                Event::Text(t) if depth == 0 && !t.trim().is_empty() => return Err(Stop::Invalid),
                Event::Text(t) => handle(Xml::Text(&t))?,
                Event::CData(t) => handle(Xml::Text(&t))?,
                Event::GeneralRef(r) => {
                    let c = match &*r {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => r
                            .resolve_char_ref()
                            .map_err(|_| Stop::Invalid)?
                            .ok_or(Stop::Invalid)?,
                    };
                    handle(Xml::Text(c.encode_utf8(&mut [0; 4])))?;
                }
                _ => (),
            }
        }
    }
}
