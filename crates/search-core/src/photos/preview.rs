use crate::{pdf::INPUT, process::Process};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, metadata::Orientation};
use std::io::{self, Cursor, Read, Write};

pub const FLAG: &str = "--offline-preview-worker";
pub const MAX_EDGE: u32 = 2048;
const HEADER: usize = 16;

// Same codec whitelist, first canvas and allocation limits for OCR and display.
pub(crate) fn raster(data: &[u8]) -> Option<(DynamicImage, Option<Orientation>)> {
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
    Some((image, orientation))
}

pub(crate) fn worker() -> io::Result<()> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let edge = std::env::args()
        .nth(2)
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|e| (1..=MAX_EDGE).contains(e))
        .ok_or_else(invalid)?;
    let mut input = io::stdin().lock();
    let mut n = [0; 4];
    input.read_exact(&mut n)?;
    let size = u32::from_le_bytes(n) as u64;
    if size > INPUT {
        return Err(invalid());
    }
    let mut data = vec![0; size as usize];
    input.read_exact(&mut data)?;
    let (mut image, orientation) = raster(&data).ok_or_else(invalid)?;
    drop(data);
    let (mut w, mut h) = (image.width(), image.height());
    if w.max(h) > edge {
        image = image.thumbnail(edge, edge);
    }
    if let Some(o) = orientation {
        if o.to_exif() >= 5 {
            std::mem::swap(&mut w, &mut h);
        }
        image.apply_orientation(o);
    }
    let mut out = io::stdout().lock();
    for n in [image.width(), image.height(), w, h] {
        out.write_all(&n.to_le_bytes())?;
    }
    out.write_all(image.into_rgba8().as_raw())?;
    out.flush()
}

pub(crate) fn render(
    file: std::fs::File,
    size: u64,
    edge: u32,
    stop: &impl Fn() -> bool,
) -> Option<Vec<u8>> {
    if size > INPUT || !(1..=MAX_EDGE).contains(&edge) || stop() {
        return None;
    }
    let mut child = Process::start(FLAG, Some(edge as usize), move |reader| {
        let mut header = [0; HEADER];
        reader.read_exact(&mut header).ok()?;
        let [w, h, ow, oh] =
            [0, 4, 8, 12].map(|i| u32::from_le_bytes(header[i..i + 4].try_into().unwrap()));
        if w == 0
            || h == 0
            || w.max(h) > edge
            || ow.max(oh) > 32768
            || w > ow
            || h > oh
            || u64::from(ow) * u64::from(oh) > 24_000_000
        {
            return None;
        }
        let mut frame = vec![0; HEADER + (w * h * 4) as usize];
        frame[..HEADER].copy_from_slice(&header);
        reader.read_exact(&mut frame[HEADER..]).ok()?;
        Some(frame)
    })?;
    child.request(file, size, false, 8, stop)
}
