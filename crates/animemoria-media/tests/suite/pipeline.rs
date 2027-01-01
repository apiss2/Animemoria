use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use animemoria_core::PixelRect;
use animemoria_media::{
    AudioFormat, Clip, CropRatio, Cut, EncodeSettings, MediaError, Monotonic, PixelLayout,
    Recorder, RingError, VideoEncoder, VideoFormat, detect_encoder, export, first_usable,
    picture_at, read_pictures,
};

const RATE: u32 = 48_000;
const WAIT: Duration = Duration::from_secs(20);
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

fn cut(clips: &[Clip], crop: CropRatio) -> Vec<Clip> {
    let mut clips = clips.to_vec();
    for clip in &mut clips {
        clip.info.crop = Some(crop);
    }
    clips
}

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
            .push_video(at, format(width, height), picture.clone(), None)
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
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    export(&settings(), &clips, &output).unwrap();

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
fn keeps_recording_across_a_resize_and_exports_at_the_last_size() {
    let folder = Folder::new("resize");
    let mut recorder = recorder();
    record(&mut recorder, 0..20, 320, 180);
    record(&mut recorder, 20..40, 401, 301);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    let sizes: Vec<_> = clips
        .iter()
        .map(|c| (c.info.width, c.info.height))
        .collect();
    assert_eq!(sizes, [(320, 180), (400, 300)]);
    assert_eq!(clips[1].info.start, Duration::from_millis(2_300));
    let output = folder.0.join("resized.mp4");
    export(&settings(), &clips, &output).unwrap();
    let info = probe(&output, "stream=width,height,nb_read_frames,duration");
    assert!(info.contains("width=400\nheight=300"), "{info}");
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
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    assert_eq!(clips.len(), 2);
    let output = folder.0.join("joined.mp4");
    export(&settings(), &clips, &output).unwrap();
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
        .wait(WAIT)
        .unwrap();
    let output = folder.0.join("cropped.mp4");
    let crop = CropRatio {
        x: 0.125,
        y: 0.0,
        width: 0.75,
        height: 1.0,
    };
    export(&settings(), &cut(&clips, crop), &output).unwrap();
    let info = probe(&output, "stream=width,height");
    assert!(info.contains("width=240\nheight=180"), "{info}");
}

#[test]
fn rejects_exports_that_cannot_be_made() {
    let folder = Folder::new("reject");
    let output = folder.0.join("none.mp4");
    let empty = export(&settings(), &[], &output);
    assert!(matches!(empty, Err(MediaError::EmptyClip)));
    let mut recorder = recorder();
    record(&mut recorder, 0..12, 64, 64);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(1)).wait(WAIT).unwrap();
    let outside = CropRatio {
        x: 0.5,
        y: 0.0,
        width: 0.6,
        height: 1.0,
    };
    let result = export(&settings(), &cut(&clips, outside), &output);
    assert!(matches!(result, Err(MediaError::InvalidCrop)));
    let mut broken = clips.clone();
    broken[0].bytes = b"not a movie".to_vec();
    let result = export(&settings(), &broken, &output);
    assert!(matches!(result, Err(MediaError::Encoder(message)) if !message.is_empty()));
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);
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
    assert!(
        recorder
            .tail(Duration::from_secs(1))
            .wait(WAIT)
            .unwrap()
            .is_empty()
    );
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

fn frames(folder: &Folder, name: &str, clips: &[Clip]) -> u32 {
    let output = folder.0.join(name);
    export(&settings(), clips, &output).unwrap();
    let info = probe(&output, "stream=nb_read_frames");
    info.trim().rsplit('=').next().unwrap().parse().unwrap()
}

#[test]
fn saves_while_recording_without_splitting_the_stream() {
    let folder = Folder::new("live");
    let mut recorder = recorder();
    record(&mut recorder, 0..15, 320, 180);
    let requested = recorder.tail(Duration::from_secs(60));
    let waiting = std::thread::spawn(move || requested.wait(WAIT).unwrap());
    record(&mut recorder, 15..30, 320, 180);
    let first = waiting.join().unwrap();
    assert_eq!(first.len(), 1);
    let saved = frames(&folder, "first.mp4", &first);
    assert!((15..=20).contains(&saved), "{saved}");
    recorder.seal().unwrap();
    let all = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(frames(&folder, "all.mp4", &all), 30);
}

#[test]
fn a_still_silent_picture_is_still_saved() {
    let folder = Folder::new("still");
    let mut recorder = recorder();
    recorder
        .push_video(Duration::ZERO, format(320, 180), bars(320, 180), None)
        .unwrap();
    for tick in 1..=30 {
        recorder.tick(STEP * tick).unwrap();
    }
    let requested = recorder.clips(Duration::ZERO, Duration::from_secs(2));
    let clips = requested.wait(WAIT).unwrap();
    let saved = frames(&folder, "still.mp4", &clips);
    assert!(saved >= 20, "{saved}");
}

#[test]
fn gives_up_when_the_requested_time_is_never_recorded() {
    let mut recorder = recorder();
    record(&mut recorder, 0..5, 320, 180);
    let future = recorder.clips(Duration::ZERO, Duration::from_secs(100));
    let result = future.wait(Duration::from_millis(200));
    assert!(matches!(result, Err(MediaError::NotCovered)));
}

#[test]
fn a_leftover_working_folder_does_not_block_an_export() {
    let folder = Folder::new("leftover");
    let mut recorder = recorder();
    record(&mut recorder, 0..5, 64, 64);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(5)).wait(WAIT).unwrap();
    std::fs::create_dir(folder.0.join("out.mp4.parts")).unwrap();
    assert_eq!(frames(&folder, "out.mp4", &clips), 5);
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

#[test]
fn keeps_nv12_samples_unchanged() {
    let folder = Folder::new("nv12");
    let (width, height) = (640_u32, 360_u32);
    let pixels = (width * height) as usize;
    let mut picture = vec![63; pixels];
    picture.extend([102, 240].repeat(pixels / 4));
    let format = VideoFormat {
        width,
        height,
        layout: PixelLayout::Nv12,
    };
    let silence = vec![0; (RATE / 10) as usize * 8];
    let mut recorder = recorder();
    for tick in 0..10 {
        let at = STEP * tick;
        recorder
            .push_video(at, format, picture.clone(), None)
            .unwrap();
        recorder.push_audio(at, &silence).unwrap();
    }
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    let output = folder.0.join("nv12.mp4");
    export(&settings(), &clips, &output).unwrap();

    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&output)
        .args(["-frames:v", "1", "-pix_fmt", "yuv420p"])
        .args(["-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    let quarter = pixels / 4;
    let middle = [
        decoded[pixels / 2 + 320],
        decoded[pixels + quarter / 2 + 160],
        decoded[pixels + quarter + quarter / 2 + 160],
    ];
    for (saved, source) in middle.into_iter().zip([63, 102, 240]) {
        assert!(saved.abs_diff(source) <= 1, "{middle:?}");
    }
}

fn audio_packets(file: &Path) -> Vec<u8> {
    Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-map", "0:a", "-c", "copy", "-f", "md5", "-"])
        .output()
        .unwrap()
        .stdout
}

fn coded_bytes(file: &Path) -> usize {
    Command::new("ffmpeg")
        .args(["-v", "error", "-apply_cropping", "0", "-i"])
        .arg(file)
        .args([
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ])
        .output()
        .unwrap()
        .stdout
        .len()
}

#[test]
fn a_crop_removes_the_cut_picture_from_the_stream_and_keeps_the_sound() {
    let folder = Folder::new("crop-physical");
    let mut recorder = recorder();
    record(&mut recorder, 0..12, 320, 180);
    recorder.seal().unwrap();
    record(&mut recorder, 12..24, 320, 180);
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    let whole = folder.0.join("whole.mp4");
    export(&settings(), &clips, &whole).unwrap();
    let cropped = folder.0.join("cropped.mp4");
    let crop = CropRatio {
        x: 0.0,
        y: 30.0 / 180.0,
        width: 300.0 / 320.0,
        height: 150.0 / 180.0,
    };
    export(&settings(), &cut(&clips, crop), &cropped).unwrap();
    let info = probe(&cropped, "stream=width,height,nb_read_frames");
    assert!(
        info.contains("width=300\nheight=150\nnb_read_frames=24"),
        "{info}"
    );
    assert_eq!(coded_bytes(&cropped), 304 * 160 * 3 / 2);
    assert_eq!(audio_packets(&cropped), audio_packets(&whole));
}

#[test]
fn refuses_to_take_pictures_from_what_is_not_a_movie_or_from_nothing() {
    let folder = Folder::new("pictures");
    let file = folder.0.join("broken.mp4");
    std::fs::write(&file, "not a movie").unwrap();
    let ffmpeg = settings().ffmpeg;
    let taken = picture_at(&ffmpeg, &file, Duration::ZERO, (64, 64));
    assert!(matches!(taken, Err(MediaError::Encoder(message)) if !message.is_empty()));
    let nothing = Cut {
        range: Duration::ZERO..Duration::from_secs(1),
        area: PixelRect {
            x: 0,
            y: 0,
            width: 0,
            height: 64,
        },
        size: (64, 64),
        rate: None,
    };
    let read = read_pictures(&ffmpeg, &file, &nothing);
    assert!(matches!(read, Err(MediaError::EmptyClip)));
    let whole = Cut {
        area: PixelRect {
            width: 64,
            ..nothing.area
        },
        ..nothing
    };
    let mut read = read_pictures(&ffmpeg, &file, &whole).unwrap();
    assert!(matches!(read.next(), Some(Err(MediaError::Encoder(_)))));
    assert!(read.next().is_none());
}

fn letterboxed(width: u32, height: u32, shown: PixelRect) -> Vec<u8> {
    let mut picture = vec![0; (width * height * 4) as usize];
    for y in shown.y..shown.y + shown.height {
        let row = ((y * width + shown.x) * 4) as usize;
        picture[row..row + (shown.width * 4) as usize].fill(255);
    }
    picture
}

fn watch(
    recorder: &mut Recorder,
    ticks: std::ops::Range<u32>,
    (width, height): (u32, u32),
    shown: PixelRect,
    crop: CropRatio,
) {
    let silence = vec![0; (RATE / 10) as usize * 8];
    let picture = letterboxed(width, height, shown);
    for tick in ticks {
        let at = STEP * tick;
        recorder
            .push_video(at, format(width, height), picture.clone(), Some(crop))
            .unwrap();
        recorder.push_audio(at, &silence).unwrap();
    }
}

fn area(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
    PixelRect {
        x,
        y,
        width,
        height,
    }
}

fn ratio(shown: PixelRect, (width, height): (u32, u32)) -> CropRatio {
    let part = |value: u32, of: u32| f64::from(value) / f64::from(of);
    CropRatio {
        x: part(shown.x, width),
        y: part(shown.y, height),
        width: part(shown.width, width),
        height: part(shown.height, height),
    }
}

fn darkest_of_every_picture(file: &Path) -> u8 {
    Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-pix_fmt", "gray", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout
        .into_iter()
        .min()
        .unwrap()
}

#[test]
fn each_part_is_cut_to_its_own_video_and_joined_at_the_last_size() {
    let folder = Folder::new("reframe");
    let mut recorder = recorder();
    let windowed = area(32, 40, 256, 144);
    watch(
        &mut recorder,
        0..15,
        (320, 200),
        windowed,
        ratio(windowed, (320, 200)),
    );
    let full = area(0, 20, 640, 360);
    watch(
        &mut recorder,
        15..35,
        (640, 400),
        full,
        ratio(full, (640, 400)),
    );
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    assert_eq!(clips.len(), 2);
    let output = folder.0.join("reframed.mp4");
    export(&settings(), &clips, &output).unwrap();
    let info = probe(&output, "stream=width,height");
    assert!(info.contains("width=640\nheight=360"), "{info}");
    let darkest = darkest_of_every_picture(&output);
    assert!(darkest > 200, "{darkest}");
}

#[test]
fn a_framing_reported_late_replaces_the_first_one_and_a_later_change_starts_a_new_part() {
    let mut recorder = recorder();
    let size = (320, 200);
    let stale = area(0, 0, 320, 180);
    let first = area(0, 10, 320, 180);
    let second = area(32, 28, 256, 144);
    watch(&mut recorder, 0..5, size, first, ratio(stale, size));
    watch(&mut recorder, 5..30, size, first, ratio(first, size));
    watch(&mut recorder, 30..40, size, second, ratio(second, size));
    recorder.seal().unwrap();
    let clips = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    let crops: Vec<_> = clips.iter().map(|clip| clip.info.crop).collect();
    assert_eq!(crops, [Some(ratio(first, size)), Some(ratio(second, size))]);
}

#[test]
fn a_video_that_starts_on_an_odd_pixel_is_cut_inside_its_own_picture() {
    let folder = Folder::new("odd");
    let mut recorder = recorder();
    let windowed = area(33, 41, 255, 143);
    watch(
        &mut recorder,
        0..15,
        (320, 200),
        windowed,
        ratio(windowed, (320, 200)),
    );
    recorder.seal().unwrap();
    let one = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    let full = area(1, 21, 637, 357);
    watch(
        &mut recorder,
        15..35,
        (640, 400),
        full,
        ratio(full, (640, 400)),
    );
    recorder.seal().unwrap();
    let both = recorder.tail(Duration::from_secs(60)).wait(WAIT).unwrap();
    for (name, clips, size) in [
        ("one.mp4", one, "width=254\nheight=142"),
        ("both.mp4", both, "width=636\nheight=356"),
    ] {
        let output = folder.0.join(name);
        export(&settings(), &clips, &output).unwrap();
        let info = probe(&output, "stream=width,height");
        assert!(info.contains(size), "{name}: {info}");
        let darkest = darkest_of_every_picture(&output);
        assert!(darkest > 200, "{name}: {darkest}");
    }
}
