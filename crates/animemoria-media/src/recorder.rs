use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::ffmpeg::{self, VideoEncoder, bt709_filter};
use crate::{
    AudioFormat, Clip, FragmentRing, MatroskaWriter, MediaError, Track, VideoFormat, clips,
};

const RESIZE_SETTLE: Duration = Duration::from_millis(300);
const TICK: Duration = Duration::from_micros(100);

#[derive(Debug, Clone)]
pub struct EncodeSettings {
    pub ffmpeg: PathBuf,
    pub encoder: VideoEncoder,
    pub bitrate_mbps: u32,
    pub audio: AudioFormat,
}

#[derive(Debug, Default)]
pub struct Monotonic {
    last: Option<Duration>,
}

impl Monotonic {
    pub fn next(&mut self, at: Duration) -> Duration {
        let next = self.last.map_or(at, |last| {
            if at / 100_000 > last / 100_000 {
                at
            } else {
                last + TICK
            }
        });
        self.last = Some(next);
        next
    }
}

struct Session {
    child: Child,
    muxer: MatroskaWriter<ChildStdin>,
    reader: JoinHandle<Result<(), MediaError>>,
    errors: Option<JoinHandle<String>>,
    start: Duration,
    video: Monotonic,
    audio: Monotonic,
}

impl Session {
    fn spawn(
        settings: &EncodeSettings,
        format: VideoFormat,
        start: Duration,
        ring: Arc<Mutex<FragmentRing>>,
    ) -> Result<Self, MediaError> {
        let mut child = ffmpeg::command(&settings.ffmpeg)
            .args(["-f", "matroska", "-i", "pipe:0"])
            .args(["-map", "0:v", "-map", "0:a"])
            .args(["-vf", bt709_filter(format.layout)])
            .args(["-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"])
            .args(["-af", "aresample=async=1"])
            .args(settings.encoder.output_args(settings.bitrate_mbps))
            .args(["-movflags", "frag_keyframe+empty_moov+default_base_moof"])
            .args(["-f", "mp4", "pipe:1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let errors = ffmpeg::collect_errors(&mut child);
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(MediaError::Io(io::Error::other("encoder pipes missing")));
        };
        let reader = thread::spawn(move || fill(output, &ring));
        let muxer = MatroskaWriter::new(input, format, settings.audio)?;
        Ok(Self {
            child,
            muxer,
            reader,
            errors,
            start,
            video: Monotonic::default(),
            audio: Monotonic::default(),
        })
    }

    fn write(&mut self, track: Track, at: Duration, data: &[u8]) -> io::Result<()> {
        let Some(relative) = at.checked_sub(self.start) else {
            return Ok(());
        };
        let guard = match track {
            Track::Video => &mut self.video,
            Track::Audio => &mut self.audio,
        };
        self.muxer.write(track, guard.next(relative), data)
    }

    fn finish(self) -> Result<(), MediaError> {
        let Self {
            mut child,
            muxer,
            reader,
            errors,
            ..
        } = self;
        drop(muxer);
        let read = reader.join();
        let status = child.wait()?;
        let message = errors.and_then(|e| e.join().ok()).unwrap_or_default();
        read.map_err(|_| io::Error::other("encoder reader panicked"))??;
        if status.success() {
            Ok(())
        } else {
            Err(MediaError::Encoder(message))
        }
    }
}

fn fill(mut encoded: impl Read, ring: &Mutex<FragmentRing>) -> Result<(), MediaError> {
    let mut chunk = vec![0; 1 << 16];
    loop {
        let length = encoded.read(&mut chunk)?;
        if length == 0 {
            return Ok(());
        }
        lock(ring).push(&chunk[..length])?;
    }
}

fn lock(ring: &Mutex<FragmentRing>) -> MutexGuard<'_, FragmentRing> {
    ring.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct Held {
    format: VideoFormat,
    pixels: Vec<u8>,
    since: Duration,
}

pub struct Recorder {
    settings: EncodeSettings,
    ring: Arc<Mutex<FragmentRing>>,
    session: Option<Session>,
    held: Option<Held>,
    origin: Option<Duration>,
}

impl Recorder {
    pub fn new(settings: EncodeSettings, retain: Duration, max_bytes: usize) -> Self {
        Self {
            settings,
            ring: Arc::new(Mutex::new(FragmentRing::new(retain, max_bytes))),
            session: None,
            held: None,
            origin: None,
        }
    }

    pub fn push_video(
        &mut self,
        at: Duration,
        format: VideoFormat,
        pixels: Vec<u8>,
    ) -> Result<(), MediaError> {
        let resized = self.held.as_ref().is_some_and(|h| h.format != format);
        let since = self
            .held
            .as_ref()
            .filter(|_| !resized)
            .map_or(at, |h| h.since);
        self.held = Some(Held {
            format,
            pixels,
            since,
        });
        if resized {
            self.seal()?;
        }
        if self.session.is_some() {
            return self.deliver(Track::Video, at, None);
        }
        self.resume(at)
    }

    pub fn push_audio(&mut self, at: Duration, samples: &[u8]) -> Result<(), MediaError> {
        self.resume(at)?;
        self.deliver(Track::Audio, at, Some(samples))
    }

    pub fn seal(&mut self) -> Result<(), MediaError> {
        self.session.take().map_or(Ok(()), Session::finish)
    }

    pub fn clips(&mut self, start: Duration, end: Duration) -> Result<Vec<Clip>, MediaError> {
        self.seal()?;
        Ok(clips::range(&lock(&self.ring), start, end)?)
    }

    pub fn tail(&mut self, length: Duration) -> Result<Vec<Clip>, MediaError> {
        self.seal()?;
        Ok(clips::tail(&lock(&self.ring), length)?)
    }

    fn deliver(
        &mut self,
        track: Track,
        at: Duration,
        samples: Option<&[u8]>,
    ) -> Result<(), MediaError> {
        let held = self.held.as_ref().map_or(&[][..], |h| &h.pixels);
        let Some(session) = self.session.as_mut() else {
            return Ok(());
        };
        if let Err(error) = session.write(track, at, samples.unwrap_or(held)) {
            self.seal()?;
            return Err(error.into());
        }
        Ok(())
    }

    pub fn elapsed(&self, at: Duration) -> Duration {
        self.origin.map_or(Duration::ZERO, |o| at.saturating_sub(o))
    }

    pub fn buffered_bytes(&self) -> usize {
        lock(&self.ring).byte_len()
    }

    fn resume(&mut self, at: Duration) -> Result<(), MediaError> {
        if self.session.is_some() {
            return Ok(());
        }
        let Some(held) = self.held.as_ref() else {
            return Ok(());
        };
        let first = self.origin.is_none();
        if !first && at < held.since + RESIZE_SETTLE {
            return Ok(());
        }
        let origin = *self.origin.get_or_insert(at);
        lock(&self.ring).begin_segment(
            at.saturating_sub(origin),
            held.format.width & !1,
            held.format.height & !1,
        );
        let mut session = Session::spawn(&self.settings, held.format, at, self.ring.clone())?;
        session.write(Track::Video, at, &held.pixels)?;
        self.session = Some(session);
        Ok(())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(mut session) = self.session.take() {
            session.child.kill().ok();
            session.child.wait().ok();
        }
    }
}
