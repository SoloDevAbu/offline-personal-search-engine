// A short batch amortizes startup. Requests are strictly sequential. No paths,
// filesystem commands, or access to the database cross the worker protocol.
mod colors;
mod decode;
pub(crate) mod preview;
use crate::{
    pdf::{INPUT, fingerprint},
    process::{BYTES, Process},
};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Write},
};
use storage::images::Photo;
pub const FLAG: &str = "--offline-image-worker";
const RESPONSE: u64 = 8192;
const COUNT: usize = 32;

type Response = (String, u8, Option<Photo>);
const STATES: [&str; 6] = [
    "Indexed",
    "Dimensions only",
    "Pixel limit",
    "Color unavailable",
    "Failed",
    "Unsupported",
];

pub(super) fn worker() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut budget = BYTES;
    for _ in 0..COUNT {
        let mut header = [0; 4];
        if std::io::BufRead::fill_buf(&mut input)?.is_empty() {
            break;
        }
        input.read_exact(&mut header)?;
        let size = u32::from_le_bytes(header) as u64;
        if size > INPUT.min(budget) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        budget -= size;
        let mut data = vec![0; size as usize];
        input.read_exact(&mut data)?;
        let hash = fingerprint(Sha256::digest(&data));
        let (state, photo) = decode::read(&data);
        serde_json::to_writer(&mut out, &(hash, state, photo))?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Batch(Option<Process<Response>>);
impl Batch {
    pub(crate) fn close(&mut self) {
        self.0 = None
    }
    pub(crate) fn parse(
        &mut self,
        file: File,
        size: u64,
        stop: &impl Fn() -> bool,
    ) -> Option<(String, Option<Photo>)> {
        if size > INPUT || stop() {
            return None;
        }
        if self.0.as_ref().is_some_and(|p| p.expired(size, COUNT, 4)) {
            self.close()
        }
        if self.0.is_none() {
            self.0 = Some(Process::new(FLAG, None, RESPONSE)?)
        }
        let result = self.0.as_mut()?.request(file, size, false, 4, stop);
        let Some((hash, state, photo)) = result else {
            self.close();
            return None;
        };
        if hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || photo.as_ref().is_some_and(|p| {
                p.palette.len() > 5
                    || p.palette
                        .iter()
                        .any(|c| c.rgb > 0xffffff || c.weight > 10000)
                    || p.width == 0
                    || p.height == 0
                    || !(1..=8).contains(&p.rotation)
            })
        {
            self.close();
            return None;
        }
        Some((
            format!("IMG1|0|{hash}|{}", STATES.get(state as usize)?),
            photo,
        ))
    }
}
