use super::*;
use std::io::{Read, Seek, SeekFrom};
pub(super) struct Lease {
    token: String,
    source: Source,
    mime: &'static str,
    used: Instant,
}
impl Lease {
    pub(super) fn new(token: String, source: Source, mime: &'static str) -> Self {
        Self {
            token,
            source,
            mime,
            used: Instant::now(),
        }
    }
}

pub(super) fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        _ => return None,
    })
}
pub(super) fn create(src: &Source, mime: &'static str) -> Response<Preview> {
    // Do not feed playlists, HTML or active content disguised by a media suffix to the WebView.
    let mut h = [0u8; 12];
    open(&src.path, &src.identity)
        .ok_or(GONE)?
        .read_exact(&mut h)
        .map_err(|_| GONE)?;
    let valid = match src.ext.as_str() {
        "wav" => h.starts_with(b"RIFF") && &h[8..] == b"WAVE",
        "avi" => h.starts_with(b"RIFF") && &h[8..] == b"AVI ",
        "flac" => h.starts_with(b"fLaC"),
        "ogg" => h.starts_with(b"OggS"),
        "mp3" => h.starts_with(b"ID3") || (h[0] == 255 && h[1] & 224 == 224),
        "mov" | "mp4" | "m4a" => &h[4..8] == b"ftyp",
        "webm" | "mkv" => h.starts_with(&[26, 69, 223, 163]),
        _ => false,
    };
    if !valid {
        return Err("Unsupported or invalid media container.");
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| GONE)?;
    Ok(Preview::Media {
        mime,
        token: format!("{:032x}", u128::from_le_bytes(random)),
    })
}

pub struct MediaChunk {
    pub mime: &'static str,
    pub from: u64,
    pub to: u64,
    pub size: u64,
    pub data: Vec<u8>,
}
const CHUNK: u64 = 1 << 20;
fn range(header: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let last = size.checked_sub(1)?;
    let Some(header) = header else {
        return Some((0, last.min(CHUNK - 1)));
    };
    let (start, end) = header.strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = if start.is_empty() {
        (size.saturating_sub(end.parse::<u64>().ok()?), last)
    } else {
        (
            start.parse().ok()?,
            if end.is_empty() {
                last
            } else {
                last.min(end.parse().ok()?)
            },
        )
    };
    (from <= to).then(|| (from, to.min(from.saturating_add(CHUNK - 1))))
}
impl Engine {
    pub fn media_chunk(
        &self,
        token: &str,
        header: Option<&str>,
        head: bool,
    ) -> Response<MediaChunk> {
        let (source, mime) = {
            let mut lease = self.previews.media.lock().unwrap();
            let l = lease.as_mut().ok_or(GONE)?;
            if l.token != token || l.used.elapsed() > Duration::from_secs(600) {
                return Err(GONE);
            }
            l.used = Instant::now();
            (l.source.clone(), l.mime)
        };
        let valid = || {
            self.preview_source(source.id).as_ref().ok() == Some(&source)
                && self
                    .previews
                    .media
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|l| l.token == token)
        };
        if !valid() {
            return Err(GONE);
        }
        let size = source.size;
        let (from, to) = range(header, size).ok_or("range")?;
        let mut data = vec![];
        if !head {
            let mut file = open(&source.path, &source.identity).ok_or(GONE)?;
            file.seek(SeekFrom::Start(from)).map_err(|_| GONE)?;
            data.resize((to - from + 1) as usize, 0);
            file.read_exact(&mut data).map_err(|_| GONE)?;
            if !valid() {
                return Err(GONE);
            }
        }
        Ok(MediaChunk {
            mime,
            from,
            to,
            size,
            data,
        })
    }
}
