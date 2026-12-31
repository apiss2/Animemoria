use std::io::{self, Write};
use std::time::Duration;

const TICK_NANOS: u64 = 100_000;
const VIDEO_NUMBER: u8 = 1;
const AUDIO_NUMBER: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelLayout {
    Bgra,
    Nv12,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub layout: PixelLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Video,
    Audio,
}

pub struct MatroskaWriter<W> {
    output: W,
}

impl<W: Write> MatroskaWriter<W> {
    pub fn new(mut output: W, video: VideoFormat, audio: AudioFormat) -> io::Result<Self> {
        output.write_all(&header(video, audio))?;
        Ok(Self { output })
    }

    pub fn write(&mut self, track: Track, timestamp: Duration, data: &[u8]) -> io::Result<()> {
        let ticks = (timestamp.as_nanos() / u128::from(TICK_NANOS)) as u64;
        let time = uint(&[0xE7], ticks);
        let number = match track {
            Track::Video => VIDEO_NUMBER,
            Track::Audio => AUDIO_NUMBER,
        };
        let block_head = [0x80 | number, 0, 0, 0x80];
        let block_length = (block_head.len() + data.len()) as u64;
        let mut head = vec![0x1F, 0x43, 0xB6, 0x75];
        head.extend(size(time.len() as u64 + 1 + 8 + block_length));
        head.extend(time);
        head.push(0xA3);
        head.extend(size(block_length));
        head.extend(block_head);
        self.output.write_all(&head)?;
        self.output.write_all(data)
    }
}

fn size(value: u64) -> [u8; 8] {
    (value | 1 << 56).to_be_bytes()
}

fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_vec();
    bytes.extend(size(body.len() as u64));
    bytes.extend_from_slice(body);
    bytes
}

fn uint(id: &[u8], value: u64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

fn text(id: &[u8], value: &str) -> Vec<u8> {
    element(id, value.as_bytes())
}

fn track(number: u8, kind: u8, codec: &str, settings: Vec<u8>) -> Vec<u8> {
    let body = [
        uint(&[0xD7], u64::from(number)),
        uint(&[0x73, 0xC5], u64::from(number)),
        uint(&[0x83], u64::from(kind)),
        text(&[0x86], codec),
        settings,
    ]
    .concat();
    element(&[0xAE], &body)
}

fn header(video: VideoFormat, audio: AudioFormat) -> Vec<u8> {
    let ebml = [
        uint(&[0x42, 0x86], 1),
        uint(&[0x42, 0xF7], 1),
        uint(&[0x42, 0xF2], 4),
        uint(&[0x42, 0xF3], 8),
        text(&[0x42, 0x82], "matroska"),
        uint(&[0x42, 0x87], 4),
        uint(&[0x42, 0x85], 2),
    ]
    .concat();
    let four_cc = match video.layout {
        PixelLayout::Bgra => "BGRA",
        PixelLayout::Nv12 => "NV12",
    };
    let video_settings = [
        uint(&[0xB0], u64::from(video.width)),
        uint(&[0xBA], u64::from(video.height)),
        text(&[0x2E, 0xB5, 0x24], four_cc),
    ]
    .concat();
    let audio_settings = [
        element(&[0xB5], &f64::from(audio.sample_rate).to_be_bytes()),
        uint(&[0x9F], u64::from(audio.channels)),
        uint(&[0x62, 0x64], 32),
    ]
    .concat();
    let tracks = [
        track(
            VIDEO_NUMBER,
            1,
            "V_UNCOMPRESSED",
            element(&[0xE0], &video_settings),
        ),
        track(
            AUDIO_NUMBER,
            2,
            "A_PCM/FLOAT/IEEE",
            element(&[0xE1], &audio_settings),
        ),
    ]
    .concat();
    let mut bytes = element(&[0x1A, 0x45, 0xDF, 0xA3], &ebml);
    bytes.extend([0x18, 0x53, 0x80, 0x67]);
    bytes.extend([0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    bytes.extend(element(
        &[0x15, 0x49, 0xA9, 0x66],
        &uint(&[0x2A, 0xD7, 0xB1], TICK_NANOS),
    ));
    bytes.extend(element(&[0x16, 0x54, 0xAE, 0x6B], &tracks));
    bytes
}
