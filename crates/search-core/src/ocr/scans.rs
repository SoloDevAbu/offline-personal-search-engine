// Extract only an actually painted, single scan. Never enumerate unused
// images, attachments, masked content or arbitrary embedded resources.
use super::{GrayImage, Provider};
use lopdf::{Document, LoadOptions, Object, ObjectId, content::Content};
const MAX: usize = 24 << 20;

// Deliberately reject masks, annotations, optional layers, clipping and
// off-page pixels. This path cannot simulate a general PDF renderer.
fn media(doc: &Document, mut id: ObjectId) -> Option<[f32; 4]> {
    let mut area = None;
    let mut crop = None;
    for _ in 0..32 {
        let d = doc.get_dictionary(id).ok()?;
        if d.has(b"Annots")
            || d.has(b"Group")
            || d.has(b"OC")
            || (d.has(b"Rotate") && d.get(b"Rotate").ok()?.as_i64().ok()? != 0)
        {
            return None;
        }
        let bounds = |key: &[u8]| -> Option<[f32; 4]> {
            let [x, y, right, top] = d.get(key).ok()?.as_array().ok()?.as_slice() else {
                return None;
            };
            Some([
                x.as_float().ok()?,
                y.as_float().ok()?,
                right.as_float().ok()?,
                top.as_float().ok()?,
            ])
        };
        if area.is_none() && d.has(b"MediaBox") {
            area = Some(bounds(b"MediaBox")?)
        }
        if crop.is_none() && d.has(b"CropBox") {
            crop = Some(bounds(b"CropBox")?)
        }
        if !d.has(b"Parent") {
            return if crop.is_none() || crop == area {
                area
            } else {
                None
            };
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn scan(doc: &Document, id: ObjectId) -> Option<GrayImage> {
    let data = doc.get_page_content_with_limit(id, 1 << 20).ok()?;
    let ops = Content::decode(&data).ok()?;
    let [left, bottom, right, top] = media(doc, id)?;
    let mut name = None;
    let mut transform = false;
    let mut saved = false;
    for op in ops.operations {
        match op.operator.as_str() {
            "Do" if transform && name.is_none() => {
                name = Some(op.operands.first()?.as_name().ok()?.to_vec())
            }
            "q" if !saved && !transform => saved = true,
            "Q" if saved && name.is_some() => saved = false,
            "cm" if !transform => {
                let [w, a, b, h, x, y] = op.operands.as_slice() else {
                    return None;
                };
                let (w, h, x, y) = (
                    w.as_float().ok()?,
                    h.as_float().ok()?,
                    x.as_float().ok()?,
                    y.as_float().ok()?,
                );
                if !(a.as_float().ok()? == 0.
                    && b.as_float().ok()? == 0.
                    && x >= left
                    && y >= bottom
                    && x + w <= right + 0.01
                    && y + h <= top + 0.01
                    && w >= 1.
                    && h >= 1.)
                {
                    return None;
                }
                transform = true;
            }
            _ => return None,
        }
    }
    let (direct, indirect) = doc.get_page_resources(id).ok()?;
    let resources = direct.or_else(|| doc.get_dictionary(*indirect.first()?).ok())?;
    let objects = doc.get_dict_in_dict(resources, b"XObject").ok()?;
    let stream = objects
        .get(&name?)
        .ok()?
        .as_reference()
        .ok()
        .and_then(|id| doc.get_object(id).ok())?
        .as_stream()
        .ok()?;
    let d = &stream.dict;
    if d.get(b"Subtype").ok()?.as_name().ok()? != b"Image"
        || [
            b"SMask".as_slice(),
            b"Mask",
            b"ImageMask",
            b"Decode",
            b"F",
            b"OC",
            b"Alternates",
        ]
        .iter()
        .any(|k| d.has(k))
    {
        return None;
    }
    let number = |key: &[u8]| u32::try_from(d.get(key).ok()?.as_i64().ok()?).ok();
    let (w, h) = (number(b"Width")?, number(b"Height")?);
    if w == 0 || h == 0 || w.max(h) > 32768 || w as u64 * h as u64 > 24_000_000 {
        return None;
    }
    let filter = d.get(b"Filter").ok();
    let filter = match filter {
        None => b"".as_slice(),
        Some(Object::Array(a)) if a.len() == 1 => a[0].as_name().ok()?,
        Some(f) => f.as_name().ok()?,
    };
    if number(b"BitsPerComponent")? != 8 {
        return None;
    }
    let space = d.get(b"ColorSpace").ok()?.as_name().ok()?;
    if filter == b"DCTDecode"
        && matches!(space, b"DeviceRGB" | b"DeviceGray")
        && stream.content.starts_with(&[255, 216])
    {
        let im = super::raster(&stream.content)?;
        return (im.dimensions() == (w, h)).then_some(im);
    }
    let bytes = match filter {
        b"" => stream.content.clone(),
        b"FlateDecode" => stream.decompressed_content_with_limit(MAX).ok()?,
        _ => return None,
    };
    match space {
        b"DeviceGray" if bytes.len() == (w * h) as usize => GrayImage::from_raw(w, h, bytes),
        b"DeviceRGB" if bytes.len() == (w * h * 3) as usize => Some(
            image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, bytes)?).into_luma8(),
        ),
        _ => None,
    }
}

pub(super) fn read(p: &impl Provider, data: &[u8], cap: usize) -> (&'static str, String) {
    let fail = |s| (s, String::new());
    if !data.starts_with(b"%PDF-")
        || !data[data.len().saturating_sub(1024)..]
            .windows(5)
            .any(|s| s == b"%%EOF")
    {
        return fail("Invalid PDF");
    }
    let options = LoadOptions {
        strict: true,
        ..LoadOptions::with_max_decompressed_size(8 << 20)
    };
    let doc = match Document::load_mem_with_options(data, options) {
        Ok(d) => d,
        Err(lopdf::Error::InvalidPassword | lopdf::Error::Decryption(_)) => {
            return fail("Protected");
        }
        Err(_) => return fail("Invalid PDF"),
    };
    if doc.trailer.has(b"Encrypt") || doc.encryption_state.is_some() || doc.is_encrypted() {
        return fail("Protected");
    }
    let mut body = String::new();
    let mut skipped = false;
    let mut embedded = 0;
    let mut pages = 0;
    let mut attempted = 0;
    for (i, id) in doc.page_iter().take(33).enumerate() {
        if i == 32 || body.len() >= cap {
            return ("Truncated", body);
        }
        pages += 1;
        if i != 0 {
            body.push('\x0c')
        }
        if doc
            .extract_text_chunks_with_limit(&[pages], 8 << 20)
            .into_iter()
            .flatten()
            .any(|chunk| chunk.chars().any(char::is_alphanumeric))
        {
            embedded += 1;
            continue;
        }
        if let Some(im) = scan(&doc, id) {
            attempted += 1;
            if let Some(text) = p.recognize(im) {
                body.push_str(&text);
                continue;
            }
        }
        skipped = true;
    }
    if pages == 0 {
        return fail("Invalid PDF");
    }
    if pages == embedded {
        return fail("Embedded text");
    }
    if body.trim().is_empty() {
        return fail(if skipped && attempted == 0 {
            "Unsupported layout"
        } else if skipped {
            "Partial"
        } else {
            "No text"
        });
    }
    (if skipped { "Partial" } else { "Recognized" }, body)
}
