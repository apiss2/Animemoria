use std::io::{BufWriter, Read};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use animemoria_media::{FragmentRing, MatroskaWriter, Track};
use anyhow::{Context as _, Result, bail, ensure};

use super::AUDIO;
use super::grab::Packet;

#[derive(Default)]
pub struct Fed {
    pub writes: Vec<Duration>,
    pub duplicates: u32,
}

pub fn spawn_encoder(ffmpeg: &str) -> Result<Child> {
    let child = Command::new(ffmpeg)
        .args(["-v", "error", "-f", "matroska", "-i", "pipe:0"])
        .args(["-map", "0:v", "-map", "0:a"])
        .args(["-fps_mode", "passthrough", "-enc_time_base:v", "1:90000"])
        .args(["-c:v", "h264_videotoolbox", "-b:v", "16M", "-bf", "0"])
        .args(["-force_key_frames", "expr:gte(t,n_forced*1)", "-g", "600"])
        .args([
            "-bsf:v",
            "h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0",
        ])
        .args(["-af", "aresample=async=1", "-c:a", "aac", "-b:a", "192k"])
        .args(["-movflags", "frag_keyframe+empty_moov+default_base_moof"])
        .args(["-f", "mp4", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    Ok(child)
}

pub fn feed_encoder(
    input: ChildStdin,
    packets: Receiver<Packet>,
    count_duplicates: bool,
) -> Result<Fed> {
    let mut writer = None;
    let mut input = Some(input);
    let mut fed = Fed::default();
    let mut previous = Vec::new();
    for packet in packets {
        match packet {
            Packet::Video { time, size, pixels } => {
                if let Some(input) = input.take() {
                    let muxer = MatroskaWriter::new(input, size, AUDIO)?;
                    writer = Some((muxer, size, time));
                }
                let (muxer, expected, origin) = writer.as_mut().context("muxer missing")?;
                ensure!(size == *expected, "window was resized during the recording");
                let began = Instant::now();
                muxer.write(Track::Video, time.saturating_sub(*origin), &pixels)?;
                fed.writes.push(began.elapsed());
                if count_duplicates {
                    fed.duplicates += u32::from(pixels == previous);
                    previous = pixels;
                }
            }
            Packet::Audio { time, samples } => {
                if let Some((muxer, _, origin)) = writer.as_mut()
                    && time >= *origin
                {
                    muxer.write(Track::Audio, time - *origin, &samples)?;
                }
            }
        }
    }
    Ok(fed)
}

pub fn fill_ring(mut encoded: impl Read, retain: Duration) -> Result<FragmentRing> {
    let mut ring = FragmentRing::new(retain, usize::MAX);
    let mut chunk = vec![0; 1 << 16];
    loop {
        let length = encoded.read(&mut chunk)?;
        if length == 0 {
            return Ok(ring);
        }
        ring.push(&chunk[..length])?;
    }
}

pub fn save(ring: &FragmentRing, ffmpeg: &str, output: &str) -> Result<()> {
    let mut remuxer = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-i", "pipe:0", "-c", "copy"])
        .args(["-movflags", "+faststart", output])
        .stdin(Stdio::piped())
        .spawn()?;
    let input = remuxer.stdin.take().context("remuxer stdin missing")?;
    let mut input = Some(input);
    ring.write_range(Duration::ZERO, Duration::MAX, |_| {
        input
            .take()
            .map(BufWriter::new)
            .ok_or_else(|| std::io::Error::other("ring holds several segments"))
    })?;
    let status = remuxer.wait()?;
    if !status.success() {
        bail!("remux failed: {status}");
    }
    Ok(())
}
