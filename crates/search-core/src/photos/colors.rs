// A fixed RGB histogram bounds work independently of source resolution.
// Convert occupied centroids only, then merge in perceptual space.
use image::ColorType;
use storage::images::{Photo, Swatch, lab};

#[derive(Default, Clone, Copy)]
struct Bin {
    mass: u64,
    sums: [u64; 3],
}
impl Bin {
    fn rgb(self) -> u32 {
        self.sums.iter().fold(0, |rgb, v| {
            (rgb << 8) | ((v + self.mass / 2) / self.mass) as u32
        })
    }
    fn add(&mut self, b: &Bin) {
        self.mass += b.mass;
        for (sum, x) in self.sums.iter_mut().zip(b.sums) {
            *sum += x
        }
    }
}
fn distance(x: [i32; 3], y: [i32; 3]) -> i32 {
    x.into_iter().zip(y).map(|(a, b)| (a - b).pow(2)).sum()
}
fn palette(mut bins: Vec<Bin>, total: u64) -> Vec<Swatch> {
    bins.retain(|b| b.mass != 0);
    bins.sort_by_key(|b| std::cmp::Reverse(b.mass));
    let colors: Vec<_> = bins.iter().map(|b| lab(b.rgb())).collect();
    let mut centers = Vec::new();
    // Frequent backgrounds retain their real share, but close variants
    // cannot take all five slots before distinct accents are considered.
    for &c in &colors {
        if centers.iter().all(|&x| distance(x, c) > 65 * 65) {
            centers.push(c)
        }
        if centers.len() == 5 {
            break;
        }
    }
    let mut groups = vec![Bin::default(); centers.len()];
    for _ in 0..3 {
        groups.fill(Bin::default());
        for (bin, &color) in bins.iter().zip(&colors) {
            let index = (0..centers.len())
                .min_by_key(|&i| distance(centers[i], color))
                .unwrap();
            groups[index].add(bin);
        }
        for (c, b) in centers.iter_mut().zip(&groups) {
            if b.mass > 0 {
                *c = lab(b.rgb())
            }
        }
    }
    groups.retain(|b| b.mass > 0);
    groups.sort_by_key(|b| std::cmp::Reverse(b.mass));
    groups
        .iter()
        .map(|b| Swatch {
            rgb: b.rgb(),
            weight: ((10000 * b.mass + total / 2) / total) as u16,
        })
        .collect()
}
pub(super) fn analyze(
    p: &mut Photo,
    data: &[u8],
    width: u32,
    height: u32,
    color: ColorType,
) -> bool {
    let channels = color.channel_count() as usize;
    let stride = color.bytes_per_pixel() as usize;
    let depth = stride / channels;
    let component =
        |at: usize| match depth {
            1 => data[at],
            2 => data[at + usize::from(cfg!(target_endian = "little"))],
            _ => (f32::from_ne_bytes(data[at..at + 4].try_into().unwrap()).clamp(0., 1.) * 255.)
                .round() as u8,
        };
    p.transparent = Some(
        color.has_alpha()
            && data.chunks_exact(stride).any(|pixel| match depth {
                1 => pixel[stride - 1] != 255,
                2 => pixel[stride - 2..] != [255, 255],
                _ => f32::from_ne_bytes(pixel[stride - 4..].try_into().unwrap()) < 1.,
            }),
    );
    let mut bins = vec![Bin::default(); 4096];
    let (mut light, mut saturation, mut total, mut gray) = (0u64, 0u64, 0u64, 0u64);
    let grid = |n: u32| {
        let tiles = u64::from(n.min(128));
        (0..tiles).map(move |i| {
            let edge = |i| i * u64::from(n) / tiles;
            let (a, b) = (edge(i), edge(i + 1));
            (((a + b) / 2) as usize, b - a)
        })
    };
    for (y, dy) in grid(height) {
        for (x, dx) in grid(width) {
            let base = (y * width as usize + x) * stride;
            let alpha = if color.has_alpha() {
                component(base + stride - depth)
            } else {
                255
            };
            if alpha == 0 {
                continue;
            }
            let mass = alpha as u64 * dx * dy;
            let r = component(base);
            let (g, b) = if channels < 3 {
                (r, r)
            } else {
                (component(base + depth), component(base + depth * 2))
            };
            let [r, g, b] = [r, g, b].map(u64::from);
            let max = r.max(g).max(b);
            let delta = max - r.min(g).min(b);
            if delta <= 6 {
                gray += mass
            }
            light += (2126 * r + 7152 * g + 722 * b) * mass;
            saturation += delta * 1000 / max.max(1) * mass;
            total += mass;
            let key = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
            bins[key as usize].add(&Bin {
                mass,
                sums: [r * mass, g * mass, b * mass],
            });
        }
    }
    if total == 0 {
        return false;
    }
    p.grayscale = Some(gray * 100 >= total * 99);
    p.brightness = Some(((light + total * 12750) / (total * 25500)) as u8);
    p.saturation = Some(((saturation + total * 5) / (total * 10)) as u8);
    p.palette = palette(bins, total);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_pixels_do_not_dilute_coverage() {
        let mut p = Photo::default();
        let pixels = [255, 0, 0, 255, 0, 0, 255, 85, 0, 255, 0, 0];
        assert!(analyze(&mut p, &pixels, 3, 1, ColorType::Rgba8));
        assert_eq!(p.palette.len(), 2);
        assert_eq!((p.palette[0].rgb, p.palette[0].weight), (0xff0000, 7500));
        assert_eq!(p.palette[1].weight, 2500);
        assert_eq!(p.saturation, Some(100));
        assert_eq!(p.transparent, Some(true));
        let mut empty = Photo::default();
        assert!(!analyze(&mut empty, &[0; 4], 1, 1, ColorType::Rgba8));
        assert!(empty.palette.is_empty());
    }

    #[test]
    fn accents_survive_neutral_backgrounds() {
        let mut data = vec![255; 300];
        data[..60].fill(0);
        let mut p = Photo::default();
        assert!(analyze(&mut p, &data, 100, 1, ColorType::Rgb8));
        assert_eq!((p.grayscale, p.brightness), (Some(true), Some(80)));
        data[60..66].copy_from_slice(&[255, 0, 0, 255, 0, 0]);
        let mut p = Photo::default();
        assert!(analyze(&mut p, &data, 100, 1, ColorType::Rgb8));
        assert_eq!(p.grayscale, Some(false));
        assert_eq!(p.palette[0].weight, 7800);
        assert_eq!((p.palette[2].rgb, p.palette[2].weight), (0xff0000, 200));
    }
}
