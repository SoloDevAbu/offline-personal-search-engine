//! Fixed-shape CPU encoder for the single pinned English MiniLM checkpoint.
//! No executable model graph or user-supplied weights.
mod tokenizer;
pub mod visual;
use memmap2::MmapMut;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, BufReader, Read},
    path::Path,
};
pub use tokenizer::{Chunk, Tokenizer};

pub const PROFILE: &str = "en/minilm-l6-v2/a28827df/wp126-20/q8/sign-v1";
pub const HASH: &str = "a28827df100c91379721ce30e9446d19c26b427ca3ea8f9dd991673436504158";
pub const DIM: usize = 384;
pub const FILE: &str = "minilm.q8";
const VOCAB: usize = 30522;
const HEAD: usize = 32;
const FF: usize = 1536;
const BYTES: u64 = 23289915;

pub type Vector = [u8; DIM];

pub fn similarity<const N: usize>(a: &[u8; N], b: &[u8; N]) -> f32 {
    let mut x = 0i32;
    let mut y = 0;
    let mut dot = 0;
    for (&v, &w) in a.iter().zip(b) {
        let (i, j) = (v as i8 as i32, w as i8 as i32);
        dot += i * j;
        x += i * i;
        y += j * j;
    }
    dot as f32 / (x as f32 * y as f32).sqrt().max(1.)
}

pub struct Model {
    pub tokenizer: Tokenizer,
    words: MmapMut,
    scales: Vec<f32>,
    positions: Vec<f32>,
    norm: Norm,
    layers: Vec<Layer>,
}
struct Layer {
    q: Linear,
    k: Linear,
    v: Linear,
    project: Linear,
    attention: Norm,
    up: Linear,
    down: Linear,
    output: Norm,
}
struct Norm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}
struct Linear {
    weight: MmapMut,
    bias: Vec<f32>,
}

struct Reader<R>(R);
impl<R: Read> Reader<R> {
    fn floats(&mut self, n: usize) -> io::Result<Vec<f32>> {
        let mut bytes = vec![0; n * 4];
        self.0.read_exact(&mut bytes)?;
        Ok(bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect())
    }
    fn norm(&mut self) -> io::Result<Norm> {
        Ok(Norm {
            weight: self.floats(DIM)?,
            bias: self.floats(DIM)?,
        })
    }
    fn linear(&mut self, input: usize, output: usize) -> io::Result<Linear> {
        let scale = self.floats(output)?;
        let mut bytes = vec![0; input * output];
        self.0.read_exact(&mut bytes)?;
        // Anonymous pages are released directly to the OS on eviction.
        // No live mapping of a file that could change after verification.
        let mut weight = MmapMut::map_anon(bytes.len() * 4)?;
        let dst: &mut [f32] = bytemuck::cast_slice_mut(&mut weight);
        for ((row, s), out) in bytes
            .chunks_exact(input)
            .zip(scale)
            .zip(dst.chunks_exact_mut(input))
        {
            for (x, y) in out.iter_mut().zip(row) {
                *x = *y as i8 as f32 * s;
            }
        }
        Ok(Linear {
            weight,
            bias: self.floats(output)?,
        })
    }
}
impl Model {
    pub fn load(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        if file.metadata()?.len() != BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Verify exactly the bytes used below. Keep the large vocabulary table
        // quantized throughout its lifetime.
        let mut buf = MmapMut::map_anon(BYTES as usize)?;
        BufReader::new(file).read_exact(&mut buf)?;
        if Sha256::digest(&buf)
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect::<String>()
            != HASH
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut r = Reader(&buf[..]);
        let scales = r.floats(VOCAB)?;
        let mut words = MmapMut::map_anon(DIM * VOCAB)?;
        r.0.read_exact(&mut words)?;
        let positions = r.floats(256 * DIM)?;
        let norm = r.norm()?;
        let mut layers = Vec::new();
        for _ in 0..6 {
            layers.push(Layer {
                q: r.linear(DIM, DIM)?,
                k: r.linear(DIM, DIM)?,
                v: r.linear(DIM, DIM)?,
                project: r.linear(DIM, DIM)?,
                attention: r.norm()?,
                up: r.linear(DIM, FF)?,
                down: r.linear(FF, DIM)?,
                output: r.norm()?,
            })
        }
        let tokenizer =
            Tokenizer::new(std::str::from_utf8(r.0).map_err(|_| io::ErrorKind::InvalidData)?);
        Ok(Self {
            tokenizer,
            words,
            scales,
            positions,
            norm,
            layers,
        })
    }
    pub fn embed(&self, text: &str, stop: &impl Fn() -> bool) -> Option<Vector> {
        let pieces = self.tokenizer.pieces(text, 255);
        if pieces.len() > 254 {
            return None;
        }
        self.encode(&pieces.iter().map(|x| x.0).collect::<Vec<_>>(), stop)
    }
    pub fn encode(&self, pieces: &[u16], stop: &impl Fn() -> bool) -> Option<Vector> {
        if pieces.is_empty() || pieces.len() > 254 || stop() {
            return None;
        }
        let n = pieces.len() + 2;
        let mut x = Vec::with_capacity(n * DIM);
        for (pos, id) in std::iter::once(101)
            .chain(pieces.iter().copied())
            .chain([102])
            .enumerate()
        {
            let i = id as usize;
            let scale = *self.scales.get(i)?;
            let row = &self.words[i * DIM..(i + 1) * DIM];
            x.extend(
                row.iter()
                    .zip(&self.positions[pos * DIM..])
                    .map(|(&q, &p)| q as i8 as f32 * scale + p),
            )
        }
        self.norm.apply(&mut x, &[]);
        for layer in &self.layers {
            if stop() {
                return None;
            }
            let q = layer.q.apply(&x);
            let k = layer.k.apply(&x);
            let v = layer.v.apply(&x);
            let mut att = vec![0.; n * DIM];
            for h in (0..DIM).step_by(HEAD) {
                let mut logits = vec![0.; n * n];
                multiply(
                    (&q[h..], DIM),
                    (&k[h..], DIM),
                    (&mut logits, n),
                    [n, HEAD, n],
                    true,
                );
                for row in logits.chunks_exact_mut(n) {
                    let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    let mut sum = 0.;
                    for v in row.iter_mut() {
                        *v = ((*v - max) / (HEAD as f32).sqrt()).exp();
                        sum += *v
                    }
                    for v in row {
                        *v /= sum
                    }
                }
                multiply(
                    (&logits, n),
                    (&v[h..], DIM),
                    (&mut att[h..], DIM),
                    [n, n, HEAD],
                    false,
                );
            }
            let mut projected = layer.project.apply(&att);
            layer.attention.apply(&mut projected, &x);
            if stop() {
                return None;
            }
            let mut wide = layer.up.apply(&projected);
            // Standard tanh approximation of GELU.
            for v in &mut wide {
                *v *= 0.5 * (1. + (0.7978846 * *v * (1. + 0.044715 * *v * *v)).tanh());
            }
            x = layer.down.apply(&wide);
            layer.output.apply(&mut x, &projected);
        }
        let mut sum = [0f32; DIM];
        for row in x.chunks_exact(DIM) {
            for (s, &v) in sum.iter_mut().zip(row) {
                *s += v;
            }
        }
        // Mean pooling followed by vector-wise symmetric int8. The common
        // scale cancels in cosine, including the division by sequence length.
        let max = sum.iter().fold(0f32, |m, v| m.max(v.abs()));
        if !max.is_finite() || max == 0. || stop() {
            return None;
        }
        Some(sum.map(|v| (127. * v / max).round() as i8 as u8))
    }
}
impl Norm {
    fn apply(&self, x: &mut [f32], residual: &[f32]) {
        for (v, r) in x.iter_mut().zip(residual) {
            *v += r;
        }
        for row in x.chunks_exact_mut(DIM) {
            let mean = row.iter().sum::<f32>() / DIM as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / DIM as f32;
            let scale = (var + 1e-12).sqrt().recip();
            for ((v, &a), &b) in row.iter_mut().zip(&self.weight).zip(&self.bias) {
                *v = (*v - mean) * scale * a + b
            }
        }
    }
}
impl Linear {
    fn apply(&self, x: &[f32]) -> Vec<f32> {
        let cols = self.bias.len();
        let weights: &[f32] = bytemuck::cast_slice(&self.weight);
        let dim = weights.len() / cols;
        let rows = x.len() / dim;
        let mut y = vec![0.; rows * cols];
        multiply(
            (x, dim),
            (weights, dim),
            (&mut y, cols),
            [rows, dim, cols],
            true,
        );
        for row in y.chunks_exact_mut(cols) {
            for (v, &b) in row.iter_mut().zip(&self.bias) {
                *v += b;
            }
        }
        y
    }
}

fn multiply(
    (a, sa): (&[f32], usize),
    (b, sb): (&[f32], usize),
    (out, sc): (&mut [f32], usize),
    [m, k, n]: [usize; 3],
    transpose: bool,
) {
    let (r, c) = if transpose { (1, sb) } else { (sb, 1) };
    assert!(
        a.len() >= (m - 1) * sa + k
            && b.len() > (k - 1) * r + (n - 1) * c
            && sc >= n
            && out.len() >= (m - 1) * sc + n
    );
    // SAFETY: private fixed shapes (at most 1536), positive strides, bounds
    // checked above. The exclusive output slice has non-overlapping rows.
    unsafe {
        matrixmultiply::sgemm(
            m,
            k,
            n,
            1.,
            a.as_ptr(),
            sa as isize,
            1,
            b.as_ptr(),
            r as isize,
            c as isize,
            0.,
            out.as_mut_ptr(),
            sc as isize,
            1,
        )
    }
}
