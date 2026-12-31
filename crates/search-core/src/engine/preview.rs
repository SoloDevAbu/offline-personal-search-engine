// Only one selected result can own a preview. Never accept a path over IPC.
mod documents;
mod media;
use super::*;
pub use documents::Section;
pub use media::MediaChunk;
use std::collections::VecDeque;

const CACHE: usize = 12 << 20;
type Response<T> = std::result::Result<T, &'static str>;
const GONE: &str = "File changed or unavailable. Check the location and rescan.";
const CANCELLED: &str = "Preview closed";

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct PreviewRequest {
    pub id: i64,
    pub request: u64,
    pub edge: u32,
    pub part: Option<usize>,
    pub location: Option<String>,
    pub matched: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Preview {
    Document {
        format: String,
        part: usize,
        parts: usize,
        sections: Vec<Section>,
        truncated: bool,
    },
    Media {
        token: String,
        mime: &'static str,
    },
    #[serde(skip)]
    Image(Vec<u8>),
}

#[derive(Default)]
pub(super) struct Service {
    serial: AtomicU64,
    selected: std::sync::atomic::AtomicI64,
    pub(super) version: AtomicU64,
    slot: Mutex<()>,
    cache: Mutex<VecDeque<Cached>>,
    media: Mutex<Option<media::Lease>>,
}
struct Cached {
    key: Source,
    edge: u32,
    frame: Vec<u8>,
}
#[derive(PartialEq, Clone)]
pub(super) struct Source {
    id: i64,
    pub(super) path: PathBuf,
    pub(super) identity: String,
    stamp: i64,
    pub(super) size: u64,
    pub(super) status: String,
    ext: String,
    cap: usize,
}
impl Service {
    pub(super) fn clear(&self) {
        self.cache.lock().unwrap().clear();
    }
    // Called under the existing writer lock. Publish a scalar in the sequenced
    // snapshot instead of sending file IDs or refreshing on unrelated writes.
    pub(super) fn changed(&self, id: i64) {
        if self.selected.load(Ordering::Acquire) == id {
            let mut lease = self.media.lock().unwrap();
            if self.selected.load(Ordering::Acquire) == id {
                self.version.fetch_add(1, Ordering::Release);
                *lease = None;
            }
        }
        self.cache.lock().unwrap().retain(|c| c.key.id != id);
    }
    pub(super) fn revoke(&self) {
        let mut lease = self.media.lock().unwrap();
        self.version.fetch_add(1, Ordering::Release);
        *lease = None;
        self.clear();
    }
    pub(super) fn remember(&self, key: Source, edge: u32, frame: &[u8]) {
        if frame.len() > CACHE || !key.status.starts_with("IMG1|") {
            return;
        }
        let mut cache = self.cache.lock().unwrap();
        if cache.iter().any(|c| c.key == key && c.edge == edge) {
            return;
        }
        let mut used = cache.iter().map(|c| c.frame.len()).sum::<usize>();
        while cache.len() >= 6 || used + frame.len() > CACHE {
            used -= cache.pop_front().unwrap().frame.len();
        }
        cache.push_back(Cached {
            key,
            edge,
            frame: frame.to_vec(),
        });
    }
    pub(super) fn lookup(&self, key: &Source, edge: u32) -> Option<Vec<u8>> {
        let mut cache = self.cache.lock().unwrap();
        let i = cache.iter().position(|v| &v.key == key && v.edge == edge)?;
        let cached = cache.remove(i)?;
        let result = cached.frame.clone();
        cache.push_back(cached);
        Some(result)
    }
}

impl Engine {
    // Authorize against a live, enabled owner. IO is outside the SQLite mutex.
    pub(super) fn preview_source(&self, id: i64) -> Result<Source> {
        self.authorized_source(id, None)
    }
    pub(super) fn authorized_source(&self, id: i64, visual_job: Option<i64>) -> Result<Source> {
        let privacy = self.privacy_read()?;
        let record = || {
            self.db.lock().unwrap().connection().prepare_cached(
            "SELECT f.path,f.identity,f.stamp,f.size,f.status,f.ext,s.cap,l.id,l.generation,l.root,l.anchor,s.exclusions,s.images,l.rules,s.patterns
             FROM files f JOIN links k ON f.id=k.file JOIN locations l ON l.id=k.location CROSS JOIN settings s
             WHERE l.enabled AND f.id=?1 AND (?2 IS NULL OR (
                EXISTS(SELECT 1 FROM visual_owners WHERE location=l.id AND file=f.id)
                AND EXISTS(SELECT 1 FROM visual_jobs WHERE file=f.id AND job=?2))) ORDER BY length(l.root) DESC,l.id LIMIT 1")?.query_row((id,visual_job),|r|{
                let source=Source{id,path:path(r.get(0)?),identity:r.get(1)?,stamp:r.get(2)?,size:r.get(3)?,status:r.get(4)?,ext:r.get(5)?,cap:r.get(6)?};
                let spec=live::Spec{id:r.get(7)?,epoch:r.get(8)?,root:path(r.get(9)?),anchor:r.get(10)?,cap:source.cap,
                    rules:Filters::from_row(r,11,13)?,images:r.get(12)?,data:self.file.parent().unwrap().into()};
                Ok((source,spec))
             })
        };
        let expected = record()?;
        let (src, spec) = &expected;
        if !spec.available()
            || !spec.inspect(&src.path)?.is_some_and(|m| {
                m.is_file()
                    && identity(&m) == src.identity
                    && stamp(&m) == src.stamp
                    && m.len() == src.size
                    && stable(&src.path, &m)
            })
            || record()? != expected
        {
            return Err(Error::InvalidQuery);
        }
        self.privacy_verify(privacy)?;
        Ok(expected.0)
    }

    #[doc(hidden)]
    pub fn preview_cache(&self) -> (usize, usize) {
        let c = self.previews.cache.lock().unwrap();
        (c.len(), c.iter().map(|v| v.frame.len()).sum())
    }
    pub fn close_preview(&self, request: u64, clear: bool) {
        let service = &self.previews;
        let end = request.saturating_mul(2).saturating_add(1);
        let mut lease = service.media.lock().unwrap();
        if service.serial.fetch_max(end, Ordering::AcqRel) <= end {
            *lease = None;
            service.selected.store(0, Ordering::Release);
            if clear {
                service.clear();
            }
        }
    }
    pub fn preview(&self, q: PreviewRequest) -> Response<Preview> {
        let service = &self.previews;
        let serial = q.request.checked_mul(2).ok_or(CANCELLED)?;
        {
            let mut lease = service.media.lock().unwrap();
            if service.serial.fetch_max(serial, Ordering::AcqRel) >= serial {
                return Err(CANCELLED);
            }
            *lease = None;
            service.selected.store(q.id, Ordering::Release);
        }
        let version = service.version.load(Ordering::Acquire);
        let stop = || {
            service.serial.load(Ordering::Acquire) != serial
                || service.version.load(Ordering::Acquire) != version
        };
        // Later selections cancel a blocked decoder before waiting for the slot.
        let _slot = service.slot.lock().unwrap();
        let _urgent = self.policy.foreground();
        if stop() {
            return Err(CANCELLED);
        }
        let rev = self.revision.load(Ordering::Acquire);
        let src = self.preview_source(q.id).map_err(|_| GONE)?;
        let result = if matches!(
            src.ext.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "webp"
        ) {
            if let Some(frame) = service.lookup(&src, q.edge) {
                Preview::Image(frame)
            } else {
                let file = open(&src.path, &src.identity).ok_or(GONE)?;
                let frame = crate::photos::preview::render(file, src.size, q.edge, &stop)
                    .ok_or("Image damaged, unsupported or beyond safe preview limits.")?;
                Preview::Image(frame)
            }
        } else if let Some(mime) = media::mime(&src.ext) {
            media::create(&src, mime)?
        } else if is_document(&src.path) || kind(&src.ext).1 {
            self.document(&src, &q, &stop)?
        } else {
            return Err("Preview unavailable for this format.");
        };
        if stop() {
            return Err(CANCELLED);
        }
        if self.preview_source(q.id).as_ref().ok() != Some(&src)
            || self.revision.load(Ordering::Acquire) != rev
        {
            return Err(GONE);
        }
        let mut lease = service.media.lock().unwrap();
        if stop() {
            return Err(CANCELLED);
        }
        match &result {
            Preview::Media { token, mime } => {
                *lease = Some(media::Lease::new(token.clone(), src, mime))
            }
            Preview::Image(frame) => service.remember(src, q.edge, frame),
            _ => (),
        }
        Ok(result)
    }
}
