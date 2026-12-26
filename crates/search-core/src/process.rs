use crate::pdf::{STARTED, WORKER};

use std::{
    fs::File,
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        atomic::Ordering,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};
pub const BYTES: u64 = 128 << 20;
pub(crate) struct Process<T> {
    child: Child,
    input: mpsc::SyncSender<(File, u64, bool)>,
    output: mpsc::Receiver<T>,
    pump: Option<thread::JoinHandle<()>>,
    start: Instant,
    count: usize,
    bytes: u64,
}
impl<T> Drop for Process<T> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Close the request channel before joining the pipe thread.
        let (closed, _) = mpsc::sync_channel(0);
        self.input = closed;
        if let Some(pump) = self.pump.take() {
            let _ = pump.join();
        }
    }
}
impl<T: serde::de::DeserializeOwned + Send + 'static> Process<T> {
    pub(crate) fn new(flag: &str, cap: Option<usize>, response: u64) -> Option<Self> {
        Self::start(flag, cap, move |reader| {
            use std::io::BufRead;
            let mut buf = Vec::new();
            reader.take(response).read_until(b'\n', &mut buf).ok()?;
            if !buf.ends_with(b"\n") {
                return None;
            }
            serde_json::from_slice(&buf).ok()
        })
    }
}
impl<T: Send + 'static> Process<T> {
    pub(crate) fn start(
        flag: &str,
        cap: Option<usize>,
        decode: impl Fn(&mut io::BufReader<std::process::ChildStdout>) -> Option<T> + Send + 'static,
    ) -> Option<Self> {
        let mut cmd = Command::new(WORKER.get()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.arg(flag);
        if let Some(n) = cap {
            cmd.arg(n.to_string());
            if flag == crate::ocr::FLAG {
                cmd.env("TESSEROXIDE_THREADS", "1");
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000 | 0x00004000);
            }
        }
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        STARTED.fetch_add(1, Ordering::Relaxed);
        let (input, files) = mpsc::sync_channel::<(File, u64, bool)>(1);
        let (replies, output) = mpsc::sync_channel(1);
        let mut process = Self {
            child,
            input,
            output,
            pump: None,
            start: Instant::now(),
            count: 0,
            bytes: 0,
        };
        let mut to = process.child.stdin.take()?;
        let mut from = io::BufReader::new(process.child.stdout.take()?);
        process.pump = Some(
            thread::Builder::new()
                .spawn(move || {
                    for (file, n, pdf) in files {
                        if to
                            .write_all(&((n as u32) | ((pdf as u32) << 31)).to_le_bytes())
                            .is_err()
                            || io::copy(&mut file.take(n), &mut to).ok() != Some(n)
                        {
                            break;
                        }
                        let Some(reply) = decode(&mut from) else {
                            break;
                        };
                        if replies.send(reply).is_err() {
                            break;
                        }
                    }
                })
                .ok()?,
        );
        Some(process)
    }
    pub(crate) fn expired(&self, n: u64, count: usize, seconds: u64) -> bool {
        self.count >= count
            || self.bytes + n > BYTES
            || self.start.elapsed() >= Duration::from_secs(seconds)
    }
    pub(crate) fn request(
        &mut self,
        file: File,
        n: u64,
        pdf: bool,
        seconds: u64,
        stop: &impl Fn() -> bool,
    ) -> Option<T> {
        self.count += 1;
        self.bytes += n;
        self.input.try_send((file, n, pdf)).ok()?;
        let start = Instant::now();
        while !stop() && start.elapsed() < Duration::from_secs(seconds) {
            match self.output.recv_timeout(Duration::from_millis(5)) {
                Ok(reply) => return Some(reply),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => (),
            }
        }
        None
    }
}
