use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use animemoria_media::{
    AudioFormat, CropRatio, EncodeSettings, MediaError, Monotonic, PixelLayout, Recorder,
    RingError, VideoEncoder, VideoFormat, detect_encoder, export, first_usable,
};

const RATE: u32 = 48_000;
const STEP: Duration = Duration::from_millis(100);
const BARS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];

fn settings() -> EncodeSettings {
    EncodeSettings {
        ffmpeg: "ffmpeg".into(),
        encoder: VideoEncoder::X264,
        bitrate_mbps: 16,
        audio: AudioFormat {
            sample_rate: RATE,
            channels: 2,
        },
    }
}

fn format(width: u32, height: u32) -> VideoFormat {
    VideoFormat {
        width,
        height,
        layout: PixelLayout::Bgra,
    }
}

fn bars(width: u32, height: u32) -> Vec<u8> {
    (0..height)
        .flat_map(|_| 0..width)
        .flat_map(|x| {
            let [r, g, b] = BARS[(x * 8 / width) as usize];
            [b, g, r, 255]
        })
        .collect()
}

fn record(recorder: &mut Recorder, ticks: std::ops::Range<u32>, width: u32, height: u32) {
    let silence = vec![0; (RATE / 10) as usize * 8];
    let picture = bars(width, height);
    for tick in ticks {
        let at = STEP * tick;
        recorder
            .push_video(at, format(width, height), picture.clone())
            .unwrap();
        recorder.push_audio(at, &silence).unwrap();
    }
}

fn recorder() -> Recorder {
    Recorder::new(settings(), Duration::from_secs(60), 64 << 20)
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("animemoria-media-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn probe(file: &Path, entries: &str) -> String {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
        .args(["-show_entries", entries, "-of", "default=nw=1"])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().replace('\r', "")
}

fn first_picture(file: &Path) -> Vec<u8> {
    Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=in_color_matrix=bt709:in_range=tv",
        ])
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout
}

#[test]
fn saves_the_recording_as_tagged_bt709_with_accurate_colors() {
    let folder = Folder::new("color");
    let mut recorder = recorder();
    record(&mut recorder, 0..30, 320, 180);
    recorder.seal().unwrap();
    let output = folder.0.join("bars.mp4");
    let clips = recorder.tail(Duration::from_secs(60)).unwrap();
    export(&settings(), &clips, None, &output).unwrap();

    let info = probe(
        &output,
        "stream=color_space,color_transfer,color_primaries,color_range,nb_read_frames",
    );
    for expected in [
        "color_space=bt709",
        "color_transfer=bt709",
        "color_primaries=bt709",
        "color_range=tv",
        "nb_read_frames=30",
    ] {
        assert!(info.contains(expected), "{expected} missing in {info}");
    }
    let picture = first_picture(&output);
    for (bar, expected) in BARS.iter().enumerate() {
        let at = (90 * 320 + bar * 40 + 20) * 3;
        for (channel, value) in expected.iter().enumerate() {
            let found = picture[at + channel];
            assert!(found.abs_diff(*value) <= 4, "bar {bar}: {found} != {value}");
        }
    }
}

#[test]
fn keeps_recording_across_a_resize_and_exports_at_the_first_size() {
    let folder = Folder::new("resize");
    let mut recorder = recorder();
    record(&mut recorder, 0..20, 320, 180);
    record(&mut recorder, 20..40, 401, 301);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).unwrap();
    let sizes: Vec<_> = clips
        .iter()
        .map(|c| (c.info.width, c.info.height))
        .collect();
    assert_eq!(sizes, [(320, 180), (400, 300)]);
    assert_eq!(clips[1].info.start, Duration::from_millis(2_300));
    let output = folder.0.join("resized.mp4");
    export(&settings(), &clips, None, &output).unwrap();
    let info = probe(&output, "stream=width,height,nb_read_frames,duration");
    assert!(info.contains("width=320\nheight=180"), "{info}");
    assert!(info.contains("nb_read_frames=37"), "{info}");
}

#[test]
fn joins_sealed_segments_without_encoding_again() {
    let folder = Folder::new("seal");
    let mut recorder = recorder();
    record(&mut recorder, 0..15, 320, 180);
    recorder.seal().unwrap();
    record(&mut recorder, 15..30, 320, 180);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).unwrap();
    assert_eq!(clips.len(), 2);
    let output = folder.0.join("joined.mp4");
    export(&settings(), &clips, None, &output).unwrap();
    assert!(probe(&output, "stream=nb_read_frames").contains("nb_read_frames=30"));
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);
}

#[test]
fn crops_by_ratio() {
    let folder = Folder::new("crop");
    let mut recorder = recorder();
    record(&mut recorder, 0..12, 320, 180);
    recorder.seal().unwrap();
    let clips = recorder
        .clips(Duration::ZERO, Duration::from_secs(1))
        .unwrap();
    let output = folder.0.join("cropped.mp4");
    let crop = CropRatio {
        x: 0.125,
        y: 0.0,
        width: 0.75,
        height: 1.0,
    };
    export(&settings(), &clips, Some(crop), &output).unwrap();
    let info = probe(&output, "stream=width,height");
    assert!(info.contains("width=240\nheight=180"), "{info}");
}

#[test]
fn rejects_exports_that_cannot_be_made() {
    let folder = Folder::new("reject");
    let output = folder.0.join("none.mp4");
    let empty = export(&settings(), &[], None, &output);
    assert!(matches!(empty, Err(MediaError::EmptyClip)));
    let mut recorder = recorder();
    record(&mut recorder, 0..12, 64, 64);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(1)).unwrap();
    let outside = CropRatio {
        x: 0.5,
        y: 0.0,
        width: 0.6,
        height: 1.0,
    };
    let result = export(&settings(), &clips, Some(outside), &output);
    assert!(matches!(result, Err(MediaError::InvalidCrop)));
    let mut broken = clips.clone();
    broken[0].bytes = b"not a movie".to_vec();
    let result = export(&settings(), &broken, None, &output);
    assert!(matches!(result, Err(MediaError::Encoder(message)) if !message.is_empty()));
    assert!(!folder.0.join("none.mp4.parts").exists());
}

#[test]
fn reports_why_the_encoder_failed() {
    let mut recorder = recorder();
    record(&mut recorder, 0..1, 1, 1);
    assert!(matches!(recorder.seal(), Err(MediaError::Encoder(message)) if !message.is_empty()));
}

#[test]
fn records_nothing_before_the_first_picture() {
    let mut recorder = recorder();
    recorder.push_audio(Duration::ZERO, &[0; 8]).unwrap();
    recorder.seal().unwrap();
    assert!(recorder.tail(Duration::from_secs(1)).unwrap().is_empty());
    assert_eq!(recorder.buffered_bytes(), 0);
    assert_eq!(recorder.elapsed(STEP), Duration::ZERO);
}

#[test]
fn falls_back_to_the_software_encoder() {
    let hardware_fails = |encoder| encoder == VideoEncoder::X264;
    assert_eq!(
        first_usable(VideoEncoder::WINDOWS, hardware_fails),
        Some(VideoEncoder::X264)
    );
    assert_eq!(
        first_usable(VideoEncoder::MACOS, |_| true),
        Some(VideoEncoder::VideoToolbox)
    );
    assert_eq!(first_usable(VideoEncoder::MACOS, |_| false), None);
    let found = detect_encoder(Path::new("ffmpeg"), &[VideoEncoder::X264]);
    assert_eq!(found.unwrap(), VideoEncoder::X264);
    let none = detect_encoder(Path::new("ffmpeg"), &[]);
    assert!(matches!(none, Err(MediaError::NoEncoder)));
    let missing = detect_encoder(Path::new("no-such-ffmpeg"), &[VideoEncoder::X264]);
    assert!(matches!(missing, Err(MediaError::Io(_))));
}

#[test]
fn keeps_timestamps_strictly_increasing() {
    let mut clock = Monotonic::default();
    let at = Duration::from_micros;
    assert_eq!(clock.next(at(1_000)), at(1_000));
    assert_eq!(clock.next(at(1_000)), at(1_100));
    assert_eq!(clock.next(at(900)), at(1_200));
    assert_eq!(clock.next(at(1_250)), at(1_300));
    assert_eq!(clock.next(at(2_000)), at(2_000));
}

#[test]
fn saving_includes_the_pictures_still_being_encoded() {
    let folder = Folder::new("open");
    let mut recorder = recorder();
    record(&mut recorder, 0..15, 320, 180);
    let clips = recorder.tail(Duration::from_secs(60)).unwrap();
    record(&mut recorder, 15..20, 320, 180);
    let output = folder.0.join("open.mp4");
    export(&settings(), &clips, None, &output).unwrap();
    assert!(probe(&output, "stream=nb_read_frames").contains("nb_read_frames=15"));
    assert_eq!(recorder.tail(Duration::from_secs(60)).unwrap().len(), 2);
}

#[test]
fn reports_a_memory_limit_that_cannot_hold_the_stream() {
    let mut recorder = Recorder::new(settings(), Duration::from_secs(60), 16);
    record(&mut recorder, 0..1, 64, 64);
    let result = recorder.seal();
    assert!(matches!(
        result,
        Err(MediaError::Ring(RingError::BoxTooLarge))
    ));
}
