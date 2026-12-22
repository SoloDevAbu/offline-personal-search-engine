// The only implementation that opens trained data runs inside the disposable worker.
mod scans;
use image::{
    DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType,
};
use sha2::{Digest, Sha256};
use std::{
    io::{self, BufRead, Cursor, Read, Write},
    sync::OnceLock,
    time::Instant,
};
use tesseroxide::{Engine, Gray, PageOptions};

pub const FLAG: &str = "--offline-ocr-worker";
pub const PROFILE: &str = "tesseroxide-0.1.0/eng-fast-7d4322bd/v1";
const DIGEST: &str = "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2";
static FIXTURE: OnceLock<&str> = OnceLock::new();
#[doc(hidden)]
pub fn fixture_model(path: &'static str) {
    let _ = FIXTURE.set(path);
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Reading {
    pub state: String,
    pub text: String,
    pub hash: String,
    pub init_us: u64,
}
trait Provider {
    fn recognize(&self, image: GrayImage) -> Option<String>;
}
struct English(Engine);
impl English {
    fn load() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        let path = if let Some(path) = FIXTURE.get() {
            (*path).into()
        } else if cfg!(target_os = "macos") && dir.ends_with("Contents/MacOS") {
            dir.parent()?.join("Resources/eng.traineddata")
        } else {
            dir.join("eng.traineddata")
        };
        let mut data = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(4113089)
            .read_to_end(&mut data)
            .ok()?;
        if crate::pdf::fingerprint(Sha256::digest(&data)) != DIGEST {
            return None;
        }
        Engine::from_bytes(&data, None).ok().map(Self)
    }
}
impl Provider for English {
    fn recognize(&self, mut im: GrayImage) -> Option<String> {
        let (w, h) = im.dimensions();
        let mut lo = u8::MAX;
        let mut hi = 0;
        let mut sum = 0u64;
        for &x in im.as_raw() {
            lo = lo.min(x);
            hi = hi.max(x);
            sum += x as u64;
        }
        if hi - lo < 5 {
            return Some(String::new());
        }
        let invert = sum < (w as u64 * h as u64) * (lo as u64 + hi as u64) / 2;
        if invert || hi - lo < 100 {
            for x in im.as_mut() {
                let val = if hi - lo < 100 {
                    (((*x - lo) as u16 * 255) / (hi - lo) as u16) as u8
                } else {
                    *x
                };
                *x = if invert { 255 - val } else { val };
            }
        }
        // Preserve small UI labels. Large scans retain up to 6 MP.
        let area = w as f64 * h as f64;
        let scale = if area <= 1_200_000. && w.max(h) <= 2048 {
            2.0
        } else {
            (6_000_000. / area)
                .sqrt()
                .min(1.)
                .min(6500. / w.max(h) as f64)
        };
        if scale != 1. {
            im = image::imageops::resize(
                &im,
                (w as f64 * scale).round().max(1.) as u32,
                (h as f64 * scale).round().max(1.) as u32,
                FilterType::Triangle,
            );
        }
        let gray = Gray {
            w: im.width() as usize,
            h: im.height() as usize,
            data: im.into_raw(),
        };
        let page = self
            .0
            .session()
            .recognize_page(
                &gray,
                &PageOptions {
                    psm: 6,
                    threads: 1,
                    ..Default::default()
                },
            )
            .ok()?;
        let mut lines = vec![];
        for line in page
            .blocks
            .iter()
            .flat_map(|b| &b.paragraphs)
            .flat_map(|p| &p.lines)
        {
            let words = line
                .words
                .iter()
                .filter(|w| w.confidence >= 20.)
                .flat_map(|w| w.text.split_whitespace())
                .collect::<Vec<_>>();
            if !words.is_empty() {
                lines.push(words.join(" "))
            }
        }
        Some(
            lines
                .join("\n")
                .chars()
                .filter(|&c| c == '\n' || !c.is_control())
                .collect(),
        )
    }
}

fn raster(data: &[u8]) -> Option<GrayImage> {
    use ImageFormat::*;
    let kind = image::guess_format(data).ok()?;
    if !matches!(kind, Png | Jpeg | Gif | WebP | Bmp | Tiff) {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), kind);
    let mut limits = Limits::default();
    limits.max_alloc = Some(96 << 20);
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w as u64 * h as u64 > 24_000_000 || decoder.total_bytes() > 80 << 20 {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let image = DynamicImage::from_decoder(decoder).ok()?;
    let mut gray = if image.color().has_alpha() {
        let mut pixels = image.into_luma_alpha8();
        let mut output = Vec::with_capacity((w * h) as usize);
        for px in pixels.pixels_mut() {
            let [l, a] = px.0;
            output.push(255 - ((255 - l as u16) * a as u16 / 255) as u8);
        }
        DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, output)?)
    } else {
        DynamicImage::ImageLuma8(image.into_luma8())
    };
    if let Some(o) = orientation {
        gray.apply_orientation(o)
    }
    Some(gray.into_luma8())
}

pub(super) fn worker() -> io::Result<()> {
    #[cfg(unix)]
    // SAFETY: lower only this disposable process's scheduling priority.
    unsafe {
        libc::nice(10);
    }
    let cap = std::env::args()
        .nth(2)
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (1..=2 << 20).contains(n))
        .ok_or(io::ErrorKind::InvalidInput)?
        .min(256 << 10);
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut left = crate::process::BYTES;
    let mut engine = None;
    for _ in 0..16 {
        if input.fill_buf()?.is_empty() {
            break;
        }
        let mut header = [0; 4];
        input.read_exact(&mut header)?;
        let n = u32::from_le_bytes(header);
        let is_pdf = n >> 31 == 1;
        let size = (n & 0x7fffffff) as u64;
        if size > left.min(crate::pdf::INPUT) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        left -= size;
        let mut data = vec![0; size as usize];
        input.read_exact(&mut data)?;
        let start = Instant::now();
        let mut init_us = 0;
        if engine.is_none() {
            engine = English::load();
            init_us = start.elapsed().as_micros() as u64;
        }
        let (mut state, mut text) = match &engine {
            None => ("Model unavailable", String::new()),
            Some(p) if is_pdf => scans::read(p, &data, cap),
            Some(p) => match raster(&data).and_then(|im| p.recognize(im)) {
                Some(t) if t.is_empty() => ("No text", t),
                Some(t) => ("Recognized", t),
                None => ("Invalid or unsupported", String::new()),
            },
        };
        if text.len() > cap {
            text.truncate(text.floor_char_boundary(cap));
            state = "Truncated";
        }
        let hash = crate::pdf::fingerprint(Sha256::digest(&data));
        serde_json::to_writer(
            &mut out,
            &Reading {
                state: state.into(),
                text,
                hash,
                init_us,
            },
        )?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}
