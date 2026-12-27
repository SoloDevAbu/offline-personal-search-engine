//! Fixed, digest-pinned TinyCLIP checkpoint. Expand only one matrix at a time.
//! Both towers target the same 512-dimensional space. No MiniLM weights here.
use super::{Reader, multiply};
use memmap2::MmapMut;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read},
    path::Path,
};
pub type Vector = [u8; 512];
pub const FILE: &str = "tinyclip.q8";
pub const BYTES: usize = 58223902;
pub const HASH: &str = "075113627529428243785320ae43a116e5e27d01b4db3bd708a5a5244de75692";
pub const PROFILE: &str = "tinyclip22-07511362-rgb224-center-q8-sign1";
type Pair = (u16, u16);
pub struct Clip {
    weights: MmapMut,
    merges: HashMap<Pair, u16>,
    vision: usize,
    text: usize,
}
impl Clip {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() != BYTES as u64 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut weights = MmapMut::map_anon(BYTES)?;
        file.read_exact(&mut weights)?;
        if Sha256::digest(&weights)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            != HASH
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut r = Reader(&weights[256..]);
        let mut merges = HashMap::with_capacity(48894);
        for id in 512..49406 {
            let [a, b, c, d] = r.bytes(4) else {
                unreachable!()
            };
            merges.insert(
                (u16::from_le_bytes([*a, *b]), u16::from_le_bytes([*c, *d])),
                id,
            );
        }
        let text = r.number();
        let vision = BYTES - r.0.len();
        Ok(Self {
            weights,
            merges,
            vision,
            text,
        })
    }
    fn tokens(&self, s: &str) -> Option<Vec<usize>> {
        if s.len() > 4096 {
            return None;
        }
        let input = s.to_lowercase();
        let mut ids = vec![49406];
        let mut rest = input.trim();
        while let Some(first) = rest.chars().next() {
            let len = if let Some(word) = ["'s", "'t", "'re", "'ve", "'m", "'ll", "'d"]
                .iter()
                .find(|v| rest.starts_with(**v))
            {
                word.len()
            } else if first.is_numeric() {
                first.len_utf8()
            } else {
                rest.chars()
                    .take_while(|c| {
                        !c.is_whitespace()
                            && !c.is_numeric()
                            && c.is_alphabetic() == first.is_alphabetic()
                    })
                    .map(char::len_utf8)
                    .sum()
            };
            if len == 0 || len > 256 {
                return None;
            }
            let mut pieces = rest.as_bytes()[..len]
                .iter()
                .map(|&b| self.weights[b as usize] as u16)
                .collect::<Vec<_>>();
            *pieces.last_mut()? += 256;
            while let Some((id, pair)) = pieces
                .windows(2)
                .filter_map(|p| {
                    let pair = (p[0], p[1]);
                    Some((*self.merges.get(&pair)?, pair))
                })
                .min()
            {
                let mut i = 0;
                while i + 1 < pieces.len() {
                    if (pieces[i], pieces[i + 1]) == pair {
                        pieces[i] = id;
                        pieces.remove(i + 1);
                    }
                    i += 1;
                }
            }
            ids.extend(pieces.into_iter().map(usize::from));
            if ids.len() > 76 {
                return None;
            }
            rest = rest[len..].trim_start();
        }
        if ids.len() == 1 {
            return None;
        }
        ids.push(49407);
        Some(ids)
    }
    pub fn text(&self, description: &str, stop: &impl Fn() -> bool) -> Option<Vector> {
        let ids = self.tokens(description)?;
        let mut r = Reader(&self.weights[self.text..]);
        let dim = r.number();
        let mut x = r.values(77 * dim);
        x.truncate(ids.len() * dim);
        let scales = r.bytes(49408 * 4);
        let data = r.bytes(49408 * dim);
        for (row, i) in x.chunks_exact_mut(dim).zip(ids) {
            let scale = f32::from_le_bytes(scales[i * 4..][..4].try_into().ok()?);
            for (p, &b) in row.iter_mut().zip(&data[i * dim..]) {
                *p += scale * b as i8 as f32;
            }
        }
        r.tower(x, dim, true, stop)
    }
    /// Center-cropped, oriented RGB with row-major interleaved channels.
    pub fn image(&self, rgb: &[u8], stop: &impl Fn() -> bool) -> Option<Vector> {
        if rgb.len() != 224 * 224 * 3 || stop() {
            return None;
        }
        let mut r = Reader(&self.weights[self.vision..]);
        let dim = r.number();
        let patch: usize = 32;
        let mut x = r.values((1 + (224 / patch).pow(2)) * dim);
        for (v, bias) in x.iter_mut().zip(r.values(dim)) {
            *v += bias
        }
        let mut patches = Vec::with_capacity(rgb.len());
        for y in (0..224).step_by(patch) {
            for x in (0..224).step_by(patch) {
                for row in y..y + patch {
                    for col in x..x + patch {
                        for ch in 0..3 {
                            let value = rgb[(row * 224 + col) * 3 + ch] as f32 / 255.;
                            patches.push(
                                (value - [0.48145466, 0.4578275, 0.40821073][ch])
                                    / [0.26862954, 0.2613026, 0.2757771][ch],
                            )
                        }
                    }
                }
            }
        }
        add(
            &mut x[dim..],
            r.affine(&patches, patch * patch * 3, dim, false),
        );
        r.norm_clip(&mut x, dim);
        r.tower(x, dim, false, stop)
    }
}
fn add(x: &mut [f32], other: Vec<f32>) {
    for (v, b) in x.iter_mut().zip(other) {
        *v += b
    }
}

// Only called after the fixed file size and exact digest have been verified.
impl<'a> Reader<&'a [u8]> {
    fn bytes(&mut self, n: usize) -> &'a [u8] {
        let (bytes, rest) = self.0.split_at(n);
        self.0 = rest;
        bytes
    }
    fn number(&mut self) -> usize {
        u32::from_le_bytes(self.bytes(4).try_into().unwrap()) as usize
    }
    fn values(&mut self, n: usize) -> Vec<f32> {
        self.floats(n).unwrap()
    }
    fn norm_clip(&mut self, x: &mut [f32], dim: usize) {
        let a = self.values(dim);
        let b = self.values(dim);
        for row in x.chunks_exact_mut(dim) {
            let mean = row.iter().sum::<f32>() / dim as f32;
            let inv = (row.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / dim as f32
                + 1e-5)
                .sqrt()
                .recip();
            for ((p, a), b) in row.iter_mut().zip(&a).zip(&b) {
                *p = (*p - mean) * inv * a + b
            }
        }
    }
    fn affine(&mut self, x: &[f32], input: usize, output: usize, bias: bool) -> Vec<f32> {
        let scales = self.values(output);
        let mut w = Vec::with_capacity(input * output);
        for (row, s) in self.bytes(input * output).chunks_exact(input).zip(scales) {
            w.extend(row.iter().map(|&v| v as i8 as f32 * s));
        }
        let n = x.len() / input;
        let mut out = vec![0.; n * output];
        multiply(
            (x, input),
            (&w, input),
            (&mut out, output),
            [n, input, output],
            true,
        );
        if bias {
            let b = self.values(output);
            for row in out.chunks_exact_mut(output) {
                for (v, b) in row.iter_mut().zip(&b) {
                    *v += b
                }
            }
        }
        out
    }
    fn tower(
        &mut self,
        mut x: Vec<f32>,
        dim: usize,
        text: bool,
        stop: &impl Fn() -> bool,
    ) -> Option<Vector> {
        let n = x.len() / dim;
        for _ in 0..self.number() {
            if stop() {
                return None;
            }
            let qkv = self.number();
            if qkv > 0 {
                let mut y = x.clone();
                self.norm_clip(&mut y, dim);
                let input = self.affine(&y, dim, qkv, true);
                let attended = attention(&input, n, qkv, text);
                add(&mut x, self.affine(&attended, qkv / 3, dim, true));
            }
            let hidden = self.number();
            if hidden > 0 {
                let mut y = x.clone();
                self.norm_clip(&mut y, dim);
                let mut wide = self.affine(&y, dim, hidden, true);
                for v in &mut wide {
                    *v *= 0.5 * (1. + (0.7978846 * *v * (1. + 0.044715 * *v * *v)).tanh())
                }
                add(&mut x, self.affine(&wide, hidden, dim, true));
            }
        }
        let at = if text { (n - 1) * dim } else { 0 };
        let row = &mut x[at..at + dim];
        self.norm_clip(row, dim);
        let projected = self.affine(row, dim, 512, false);
        let peak = projected.iter().map(|v| v.abs()).fold(0f32, f32::max);
        if stop() || !peak.is_finite() || peak == 0. {
            return None;
        }
        Some(std::array::from_fn(|i| {
            (projected[i] * 127. / peak).round() as i8 as u8
        }))
    }
}

fn attention(input: &[f32], n: usize, stride: usize, causal: bool) -> Vec<f32> {
    let width = stride / 3;
    let mut out = vec![0.; n * width];
    let mut scores = vec![0.; n * n];
    for offset in (0..width).step_by(64) {
        multiply(
            (&input[offset..], stride),
            (&input[width + offset..], stride),
            (&mut scores, n),
            [n, 64, n],
            true,
        );
        for (i, row) in scores.chunks_exact_mut(n).enumerate() {
            if causal {
                row[i + 1..].fill(f32::NEG_INFINITY)
            }
            let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let mut sum = 0.;
            for v in &mut *row {
                *v = ((*v - max) / 8.).exp();
                sum += *v
            }
            for v in row {
                *v /= sum
            }
        }
        multiply(
            (&scores, n),
            (&input[2 * width + offset..], stride),
            (&mut out[offset..], width),
            [n, n, 64],
            false,
        );
    }
    out
}
