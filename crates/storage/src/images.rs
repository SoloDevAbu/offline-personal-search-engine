use crate::search::Hit;
use palette::{IntoColor, Oklab, Srgb};
use rusqlite::{Result, Transaction, params, params_from_iter};
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Photo {
    pub format: String,
    // Display axes. Orientations 5–8 swap the stored axes, including mirrors.
    pub width: u32,
    pub height: u32,
    pub rotation: u8,
    pub transparent: Option<bool>,
    pub animated: Option<bool>,
    pub frames: Option<u32>,
    pub space: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub taken: Option<i32>,
    pub iso: Option<u32>,
    pub aperture: Option<f64>,
    pub exposure: Option<f64>,
    pub focal: Option<f64>,
    pub brightness: Option<u8>,
    pub saturation: Option<u8>,
    pub grayscale: Option<bool>,
    pub palette: Vec<Swatch>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Swatch {
    pub rgb: u32,
    // Coverage in basis points relative to total visible alpha.
    pub weight: u16,
}
pub fn lab(rgb: u32) -> [i32; 3] {
    let c: Oklab = Srgb::new((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
        .into_format::<f32>()
        .into_color();
    [c.l, c.a, c.b].map(|x| (x * 1000.).round() as i32)
}
pub fn save(tx: &Transaction, id: i64, p: &Photo) -> Result<()> {
    tx.prepare_cached("INSERT INTO images VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")?
        .execute(params![
            id,
            p.format,
            p.width,
            p.height,
            p.rotation,
            p.transparent,
            p.animated,
            p.frames,
            p.space,
            p.make,
            p.model,
            p.taken,
            p.iso,
            p.aperture,
            p.exposure,
            p.focal,
            p.brightness,
            p.saturation,
            p.grayscale
        ])?;
    let mut add = tx
        .prepare_cached("INSERT INTO swatches(file,slot,rgb,weight,l,a,b) VALUES(?,?,?,?,?,?,?)")?;
    for (slot, c) in p.palette.iter().enumerate() {
        let [l, a, b] = lab(c.rgb);
        add.execute(params![id, slot, c.rgb, c.weight, l, a, b])?;
    }
    Ok(())
}

// One bounded lookup for the whole search page, including explicit sorts.
pub(crate) fn load(tx: &Transaction, hits: &mut [Hit]) -> Result<()> {
    let index = hits
        .iter()
        .enumerate()
        .filter(|(_, h)| h.category == "image")
        .map(|(i, h)| (h.id, i))
        .collect::<std::collections::HashMap<_, _>>();
    if index.is_empty() {
        return Ok(());
    }
    let placeholders = vec!["?"; index.len()].join(",");
    let mut stmt = tx.prepare_cached(&format!(
        "SELECT i.*,s.rgb,s.weight FROM images i LEFT JOIN swatches s USING(file)
          WHERE i.file IN ({placeholders}) ORDER BY i.file,s.slot"
    ))?;
    let mut rows = stmt.query(params_from_iter(index.keys()))?;
    while let Some(r) = rows.next()? {
        let hit = &mut hits[index[&r.get::<_, i64>(0)?]];
        if hit.image.is_none() {
            hit.image = Some(Photo {
                format: r.get(1)?,
                width: r.get(2)?,
                height: r.get(3)?,
                rotation: r.get(4)?,
                transparent: r.get(5)?,
                animated: r.get(6)?,
                frames: r.get(7)?,
                space: r.get(8)?,
                make: r.get(9)?,
                model: r.get(10)?,
                taken: r.get(11)?,
                iso: r.get(12)?,
                aperture: r.get(13)?,
                exposure: r.get(14)?,
                focal: r.get(15)?,
                brightness: r.get(16)?,
                saturation: r.get(17)?,
                grayscale: r.get(18)?,
                palette: Vec::new(),
            });
        }
        if let Some(rgb) = r.get(19)? {
            hit.image.as_mut().unwrap().palette.push(Swatch {
                rgb,
                weight: r.get(20)?,
            })
        }
    }
    Ok(())
}
