use anyhow::{Context, Result};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::{
    fs::File,
    io::{BufReader, Read},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub struct Player {
    output: Option<(OutputStream, OutputStreamHandle)>,
    sink: Option<Sink>,
    stream_error: Option<Arc<AtomicBool>>,
    pub volume: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            output: None,
            sink: None,
            stream_error: None,
            volume: 0.7,
        }
    }
}

impl Player {
    fn sink(&mut self) -> Result<Sink> {
        if self.output.is_none() {
            self.output =
                Some(OutputStream::try_default().context("No audio output device is available")?);
        }
        let sink = Sink::try_new(&self.output.as_ref().unwrap().1)?;
        sink.set_volume(self.volume);
        Ok(sink)
    }

    pub fn play_file(&mut self, path: &std::path::Path) -> Result<()> {
        let decoder =
            Decoder::new(BufReader::new(File::open(path)?)).context("Unsupported audio format")?;
        let sink = self.sink()?;
        sink.append(decoder);
        self.stop();
        self.sink = Some(sink);
        Ok(())
    }

    pub fn play_stream(&mut self, url: &str) -> Result<()> {
        crate::download::http_url(url)?;
        let sink = self.sink()?;
        let error = Arc::new(AtomicBool::new(false));
        let stream = PcmStream::new(url, error.clone())?;
        sink.append(stream);
        self.stop();
        self.sink = Some(sink);
        self.stream_error = Some(error);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.stream_error = None;
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }

    pub fn toggle(&self) {
        if let Some(sink) = &self.sink {
            if sink.is_paused() {
                sink.play();
            } else {
                sink.pause();
            }
        }
    }

    pub fn adjust(&mut self, delta: f32) {
        self.volume = (self.volume + delta).clamp(0.0, 1.0);
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    pub fn playing(&self) -> bool {
        self.sink
            .as_ref()
            .is_some_and(|s| !s.empty() && !s.is_paused())
    }

    pub fn ended(&self) -> bool {
        self.sink.as_ref().is_some_and(Sink::empty)
    }

    pub fn stream_failed(&self) -> bool {
        self.stream_error
            .as_ref()
            .is_some_and(|e| e.load(Ordering::Relaxed))
    }
}

struct PcmStream {
    child: Child,
    samples: Receiver<Vec<f32>>,
    chunk: Vec<f32>,
    index: usize,
    error: Arc<AtomicBool>,
    received: bool,
}

impl PcmStream {
    fn new(url: &str, error: Arc<AtomicBool>) -> Result<Self> {
        let mut child = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-rw_timeout",
                "15000000",
                "-i",
                url,
                "-f",
                "f32le",
                "-ac",
                "2",
                "-ar",
                "44100",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("ffmpeg is required for streams")?;
        let stdout = child.stdout.take().context("No PCM output")?;
        let (tx, samples) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut bytes = [0; 8192];
                if reader.read_exact(&mut bytes).is_err() {
                    break;
                }
                let chunk = bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                if tx.send(chunk).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            samples,
            chunk: Vec::new(),
            index: 0,
            error,
            received: false,
        })
    }
}

impl Iterator for PcmStream {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index == self.chunk.len() {
            match self.samples.try_recv() {
                Ok(chunk) => {
                    self.chunk = chunk;
                    self.index = 0;
                    self.received = true;
                }
                Err(TryRecvError::Empty) => return Some(0.0),
                Err(TryRecvError::Disconnected) => {
                    let failed = !self.received
                        || self
                            .child
                            .try_wait()
                            .ok()
                            .flatten()
                            .is_some_and(|s| !s.success());
                    self.error.store(failed, Ordering::Relaxed);
                    return None;
                }
            }
        }
        let sample = self.chunk[self.index];
        self.index += 1;
        Some(sample)
    }
}

impl Source for PcmStream {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        44100
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Drop for PcmStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
