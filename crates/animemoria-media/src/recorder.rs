use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::ffmpeg::{self, VideoEncoder, bt709_filter};
use crate::shared::{Shared, Snapshot};
use crate::{AudioFormat, CropRatio, MatroskaWriter, MediaError, Track, VideoFormat};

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
        const TICK: Duration = Duration::from_micros(100);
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
    format: AudioFormat,
    heard: Duration,
}

impl Session {
    const HEARTBEAT: Duration = Duration::from_millis(100);

    fn spawn(
        settings: &EncodeSettings,
        format: VideoFormat,
        start: Duration,
        shared: Arc<Shared>,
    ) -> Result<Self, MediaError> {
        let mut child = ffmpeg::command(&settings.ffmpeg)
            .args(["-f", "matroska", "-i", "pipe:0"])
            .args(["-map", "0:v", "-map", "0:a"])
            .args(["-vf", bt709_filter(format.layout)])
            .args(["-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"])
            .args(["-af", "aresample=async=1"])
            .args(settings.encoder.output_args(settings.bitrate_mbps))
            .args(["-movflags", "frag_keyframe+empty_moov+default_base_moof"])
            .args(["-flush_packets", "1"])
            .args(["-f", "mp4", "pipe:1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let errors = ffmpeg::collect_errors(&mut child);
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(MediaError::Io(io::Error::other("encoder pipes missing")));
        };
        shared.open();
        let reader = thread::spawn(move || {
            let result = fill(output, &shared);
            shared.close();
            result
        });
        let muxer = MatroskaWriter::new(input, format, settings.audio)?;
        Ok(Self {
            child,
            muxer,
            reader,
            errors,
            start,
            video: Monotonic::default(),
            audio: Monotonic::default(),
            format: settings.audio,
            heard: Duration::ZERO,
        })
    }

    fn write(&mut self, track: Track, at: Duration, data: &[u8]) -> io::Result<()> {
        let Some(relative) = at.checked_sub(self.start) else {
            return Ok(());
        };
        let guard = match track {
            Track::Video => &mut self.video,
            Track::Audio => {
                let length = data.len() as f64 / bytes_per_second(self.format);
                self.heard = self.heard.max(relative + Duration::from_secs_f64(length));
                &mut self.audio
            }
        };
        self.muxer.write(track, guard.next(relative), data)
    }

    fn stale(&self, at: Duration) -> bool {
        let shown = self.start + self.video.last.unwrap_or_default();
        at >= shown + Self::HEARTBEAT
    }

    fn fill_silence(&mut self, at: Duration) -> io::Result<()> {
        const SILENCE_LAG: Duration = Duration::from_millis(500);
        let Some(until) = at.checked_sub(self.start + SILENCE_LAG) else {
            return Ok(());
        };
        let gap = until.saturating_sub(self.heard);
        if gap < Self::HEARTBEAT {
            return Ok(());
        }
        let frame = usize::from(self.format.channels) * 4;
        let frames = (gap.as_secs_f64() * f64::from(self.format.sample_rate)) as usize;
        let silence = vec![0; frames * frame];
        self.write(Track::Audio, self.start + self.heard, &silence)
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

fn bytes_per_second(format: AudioFormat) -> f64 {
    f64::from(format.sample_rate) * f64::from(format.channels) * 4.0
}

fn fill(mut encoded: impl Read, shared: &Shared) -> Result<(), MediaError> {
    let mut chunk = vec![0; 1 << 16];
    loop {
        let length = encoded.read(&mut chunk)?;
        if length == 0 {
            return Ok(());
        }
        shared.push(&chunk[..length])?;
    }
}

struct Held {
    format: VideoFormat,
    pixels: Vec<u8>,
    crop: Option<CropRatio>,
}

pub struct Recorder {
    settings: EncodeSettings,
    shared: Arc<Shared>,
    session: Option<Session>,
    held: Option<Held>,
    resized: Option<Duration>,
    origin: Option<Duration>,
    latest: Duration,
}

impl Recorder {
    pub fn new(settings: EncodeSettings, retain: Duration, max_bytes: usize) -> Self {
        const RETAIN_MARGIN: Duration = Duration::from_secs(2);
        Self {
            settings,
            shared: Arc::new(Shared::new(retain + RETAIN_MARGIN, max_bytes)),
            session: None,
            held: None,
            resized: None,
            origin: None,
            latest: Duration::ZERO,
        }
    }

    pub fn push_video(
        &mut self,
        at: Duration,
        format: VideoFormat,
        pixels: Vec<u8>,
        crop: Option<CropRatio>,
    ) -> Result<(), MediaError> {
        let resized = self.held.as_ref().is_some_and(|h| h.format != format);
        let reframed = self.held.as_ref().is_some_and(|h| h.crop != crop);
        self.held = Some(Held {
            format,
            pixels,
            crop,
        });
        if resized {
            self.resized = Some(at);
            self.seal()?;
        } else if reframed {
            self.reframe(at, crop)?;
        }
        if self.session.is_some() {
            self.observe(at);
            return self.deliver(Track::Video, at, None);
        }
        self.resume(at)
    }

    fn reframe(&mut self, at: Duration, crop: Option<CropRatio>) -> Result<(), MediaError> {
        const LATE_REPORT: Duration = Duration::from_secs(1);
        let Some(session) = self.session.as_ref() else {
            return Ok(());
        };
        if at >= session.start + LATE_REPORT {
            return self.seal();
        }
        self.shared.reframe(crop);
        Ok(())
    }

    pub fn push_audio(&mut self, at: Duration, samples: &[u8]) -> Result<(), MediaError> {
        self.tick(at)?;
        self.deliver(Track::Audio, at, Some(samples))
    }

    pub fn tick(&mut self, at: Duration) -> Result<(), MediaError> {
        self.resume(at)?;
        self.observe(at);
        if self.session.as_ref().is_some_and(|s| s.stale(at)) {
            self.deliver(Track::Video, at, None)?;
        }
        let silenced = self.session.as_mut().map_or(Ok(()), |s| s.fill_silence(at));
        if let Err(error) = silenced {
            self.seal()?;
            return Err(error.into());
        }
        Ok(())
    }

    pub fn seal(&mut self) -> Result<(), MediaError> {
        self.session.take().map_or(Ok(()), Session::finish)
    }

    pub fn clips(&self, start: Duration, end: Duration) -> Snapshot {
        Snapshot::new(self.shared.clone(), start, end)
    }

    pub fn tail(&self, length: Duration) -> Snapshot {
        self.clips(self.latest.saturating_sub(length), self.latest)
    }

    pub fn position(&self) -> Duration {
        self.latest
    }

    fn observe(&mut self, at: Duration) {
        self.latest = self.latest.max(self.elapsed(at));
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
        self.shared.byte_len()
    }

    fn resume(&mut self, at: Duration) -> Result<(), MediaError> {
        const RESIZE_SETTLE: Duration = Duration::from_millis(300);
        let settling = self.resized.is_some_and(|since| at < since + RESIZE_SETTLE);
        if self.session.is_some() || settling {
            return Ok(());
        }
        let Some(held) = self.held.as_ref() else {
            return Ok(());
        };
        let origin = *self.origin.get_or_insert(at);
        self.shared.begin_segment(
            at.saturating_sub(origin),
            held.format.width & !1,
            held.format.height & !1,
        );
        self.shared.reframe(held.crop);
        let mut session = Session::spawn(&self.settings, held.format, at, self.shared.clone())?;
        session.write(Track::Video, at, &held.pixels)?;
        self.session = Some(session);
        self.resized = None;
        self.observe(at);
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
