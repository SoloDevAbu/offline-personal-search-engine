use super::Photo;
use chrono::{Datelike, NaiveDate};
use exif::{In, Tag, Value};
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

const META: usize = 512 * 1024;
fn tags(bytes: &[u8], p: &mut Photo) {
    let bytes = bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes);
    if bytes.len() > META {
        return;
    }
    let Ok(exif) = exif::Reader::new().read_raw(bytes.to_owned()) else {
        return;
    };
    let value = |tag| exif.get_field(tag, In::PRIMARY).map(|f| &f.value);
    let text = |tag| -> Option<String> {
        let Value::Ascii(v) = value(tag)? else {
            return None;
        };
        let s = std::str::from_utf8(v.first()?).ok()?.trim();
        (!s.is_empty() && s.len() <= 96 && !s.chars().any(char::is_control)).then(|| s.to_owned())
    };
    let number = |tag| -> Option<f64> {
        let Value::Rational(v) = value(tag)? else {
            return None;
        };
        let n = v.first()?.to_f64();
        (n.is_finite() && n > 0. && n < 1e6).then_some(n)
    };
    p.make = text(Tag::Make);
    p.model = text(Tag::Model);
    p.iso = value(Tag::PhotographicSensitivity).and_then(|v| v.get_uint(0));
    p.aperture = number(Tag::FNumber);
    p.exposure = number(Tag::ExposureTime);
    p.focal = number(Tag::FocalLength);
    if let Some(s) = text(Tag::DateTimeOriginal)
        && let Some(date) = s.get(..10)
        && let Ok(d) = NaiveDate::parse_from_str(date, "%Y:%m:%d")
    {
        p.taken = Some(d.year() * 10000 + d.month() as i32 * 100 + d.day() as i32)
    }
    if let Some(n @ 1..=8) = value(Tag::Orientation).and_then(|v| v.get_uint(0)) {
        p.rotation = n as u8;
    }
    if value(Tag::ColorSpace).and_then(|v| v.get_uint(0)) == Some(1) {
        p.space = Some("sRGB".into())
    }
}
fn svg(data: &[u8]) -> Option<Photo> {
    use quick_xml::{Reader, events::Event};
    let prefix = &data[..data.len().min(65536)];
    let mut reader = Reader::from_str(
        std::str::from_utf8(prefix)
            .ok()?
            .trim_start_matches('\u{feff}'),
    );
    for _ in 0..64 {
        match reader.read_event().ok()? {
            Event::Decl(_) | Event::Comment(_) => (),
            Event::Text(v) if v.trim().is_empty() => (),
            Event::Start(s) | Event::Empty(s) if s.local_name().as_ref() == "svg" => {
                let (mut width, mut height) = (None, None);
                for a in s.attributes().take(64) {
                    let a = a.ok()?;
                    let n = || {
                        let v = a.value.trim();
                        v.strip_suffix("px")
                            .unwrap_or(v)
                            .parse::<u32>()
                            .ok()
                            .filter(|v| (1..=1_000_000).contains(v))
                    };
                    match a.key.0 {
                        "width" => width = n(),
                        "height" => height = n(),
                        _ => (),
                    }
                }
                return Some(Photo {
                    format: "SVG".into(),
                    width: width?,
                    height: height?,
                    rotation: 1,
                    ..Default::default()
                });
            }
            _ => break,
        }
    }
    None
}

fn frames(data: &[u8], kind: ImageFormat) -> Option<u32> {
    use ImageFormat::*;
    match kind {
        Gif => {
            let mut config = gif::DecodeOptions::new();
            config.skip_frame_decoding(true);
            let mut reader = config.read_info(data).ok()?;
            for n in 0..=256 {
                if reader.read_next_frame().ok()?.is_none() {
                    return Some(n);
                }
            }
            Some(257)
        }
        WebP => Some(
            image_webp::WebPDecoder::new(Cursor::new(data))
                .ok()?
                .num_frames()
                .max(1),
        ),
        Png => {
            let mut reader = png::Decoder::new(Cursor::new(data));
            reader.set_ignore_text_chunk(true);
            reader.set_ignore_iccp_chunk(true);
            Some(
                reader
                    .read_info()
                    .ok()?
                    .info()
                    .animation_control
                    .map_or(1, |v| v.num_frames),
            )
        }
        Tiff => None,
        _ => Some(1),
    }
}

pub(super) fn read(data: &[u8]) -> (u8, Option<Photo>) {
    use ImageFormat::*;
    let Ok(kind) = image::guess_format(data) else {
        return svg(data).map_or((4, None), |p| (1, Some(p)));
    };
    let format = match kind {
        Jpeg => "JPEG",
        Png => "PNG",
        Gif => "GIF",
        WebP => "WebP",
        Bmp => "BMP",
        Tiff => "TIFF",
        _ => return (5, None),
    };
    let mut reader = ImageReader::with_format(Cursor::new(data), kind);
    let mut limits = Limits::default();
    limits.max_alloc = Some(96 << 20);
    reader.limits(limits);
    let Ok(mut decoder) = reader.into_decoder() else {
        return (4, None);
    };
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return (4, None);
    }
    let color = decoder.color_type();
    let mut p = Photo {
        width,
        height,
        format: format.into(),
        rotation: 1,
        ..Default::default()
    };
    if kind == Tiff {
        tags(&data[..data.len().min(META)], &mut p);
        if let Ok(o) = decoder.orientation() {
            p.rotation = o.to_exif()
        }
    } else if let Ok(Some(raw)) = decoder.exif_metadata() {
        tags(&raw, &mut p)
    }
    if p.rotation >= 5 {
        std::mem::swap(&mut p.width, &mut p.height)
    }
    if color.channel_count() <= 2 {
        p.space = Some("Grayscale".into())
    }
    let count = frames(data, kind);
    p.frames = count.filter(|&n| (1..=256).contains(&n));
    p.animated = if kind == Tiff {
        Some(false)
    } else {
        count.map(|n| n > 1)
    };
    if u64::from(width) * u64::from(height) > 24_000_000
        || width.max(height) > 32768
        || decoder.total_bytes() > 80 << 20
    {
        return (2, Some(p));
    }
    // Decoders return the first canvas. APNG can carry a separate poster.
    let mut pixels = vec![0; decoder.total_bytes() as usize];
    if decoder.read_image(&mut pixels).is_err() {
        return (3, Some(p));
    }
    let state = if super::colors::analyze(&mut p, &pixels, width, height, color) {
        0
    } else {
        3
    };
    (state, Some(p))
}
