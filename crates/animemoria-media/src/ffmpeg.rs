use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::{self, JoinHandle};

use crate::{MediaError, PixelLayout};

const ERROR_TAIL_BYTES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoder {
    Nvenc,
    Amf,
    Qsv,
    MediaFoundation,
    VideoToolbox,
    X264,
}

impl VideoEncoder {
    pub const WINDOWS: &[Self] = &[
        Self::Nvenc,
        Self::Amf,
        Self::Qsv,
        Self::MediaFoundation,
        Self::X264,
    ];
    pub const MACOS: &[Self] = &[Self::VideoToolbox, Self::X264];

    pub fn name(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Amf => "h264_amf",
            Self::Qsv => "h264_qsv",
            Self::MediaFoundation => "h264_mf",
            Self::VideoToolbox => "h264_videotoolbox",
            Self::X264 => "libx264",
        }
    }

    fn options(self) -> &'static [&'static str] {
        match self {
            Self::Nvenc => &["-forced-idr", "1", "-delay", "0"],
            Self::Qsv => &["-forced_idr", "1", "-async_depth", "1"],
            Self::X264 => &[
                "-preset",
                "veryfast",
                "-tune",
                "zerolatency",
                "-forced-idr",
                "1",
            ],
            Self::VideoToolbox => &["-realtime", "1"],
            Self::Amf | Self::MediaFoundation => &[],
        }
    }

    fn file_options(self) -> &'static [&'static str] {
        match self {
            Self::Nvenc => &["-preset", "p1", "-forced-idr", "1"],
            Self::Qsv => &["-preset", "veryfast", "-forced_idr", "1"],
            Self::X264 => &["-preset", "veryfast", "-forced-idr", "1"],
            Self::Amf => &["-quality", "speed"],
            Self::VideoToolbox | Self::MediaFoundation => &[],
        }
    }

    pub(crate) fn output_args(self, bitrate_mbps: u32) -> Vec<String> {
        let mut args = self.video_args(bitrate_mbps, self.options());
        args.extend(["-c:a", "aac", "-b:a", "192k"].map(String::from));
        args
    }

    pub(crate) fn file_args(self, bitrate_mbps: u32) -> Vec<String> {
        self.video_args(bitrate_mbps, self.file_options())
    }

    fn video_args(self, bitrate_mbps: u32, options: &[&str]) -> Vec<String> {
        const BT709_TAGS: &str = "h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0";
        let bitrate = format!("{bitrate_mbps}M");
        let fixed = [
            "-c:v",
            self.name(),
            "-b:v",
            &bitrate,
            "-bf",
            "0",
            "-g",
            "600",
            "-force_key_frames",
            "expr:gte(t,n_forced*0.5)",
            "-color_range",
            "tv",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-bsf:v",
            BT709_TAGS,
        ];
        fixed
            .iter()
            .chain(options)
            .map(ToString::to_string)
            .collect()
    }
}

pub(crate) fn bt709_filter(layout: PixelLayout) -> &'static str {
    match layout {
        PixelLayout::Bgra => {
            "crop=trunc(iw/2)*2:trunc(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv,format=nv12"
        }
        PixelLayout::Nv12 => {
            "crop=trunc(iw/2)*2:trunc(ih/2)*2,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv"
        }
    }
}

pub fn first_usable(
    candidates: &[VideoEncoder],
    mut usable: impl FnMut(VideoEncoder) -> bool,
) -> Option<VideoEncoder> {
    candidates.iter().copied().find(|&c| usable(c))
}

pub fn detect_encoder(
    ffmpeg: &Path,
    candidates: &[VideoEncoder],
) -> Result<VideoEncoder, MediaError> {
    command(ffmpeg).arg("-version").output()?;
    first_usable(candidates, |encoder| {
        command(ffmpeg)
            .args(["-f", "lavfi", "-i", "color=size=640x360:rate=30"])
            .args(["-frames:v", "5", "-pix_fmt", "nv12"])
            .args(["-c:v", encoder.name(), "-f", "null", "-"])
            .output()
            .is_ok_and(|output| output.status.success())
    })
    .ok_or(MediaError::NoEncoder)
}

pub fn command(ffmpeg: &Path) -> Command {
    #[cfg(windows)]
    const NO_CONSOLE_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, NO_CONSOLE_WINDOW);
    command
        .args(["-v", "error", "-nostdin"])
        .stdin(Stdio::null());
    command
}

pub(crate) fn run<I: AsRef<OsStr>>(ffmpeg: &Path, args: &[I]) -> Result<(), MediaError> {
    let output = command(ffmpeg).args(args).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(MediaError::Encoder(tail(&output.stderr)))
}

pub(crate) fn collect_errors(child: &mut Child) -> Option<JoinHandle<String>> {
    let mut stderr = child.stderr.take()?;
    Some(thread::spawn(move || {
        let mut kept = Vec::new();
        let mut chunk = [0; 4096];
        while let Ok(length @ 1..) = stderr.read(&mut chunk) {
            kept.extend_from_slice(&chunk[..length]);
            kept.drain(..kept.len().saturating_sub(ERROR_TAIL_BYTES));
        }
        tail(&kept)
    }))
}

fn tail(bytes: &[u8]) -> String {
    let from = bytes.len().saturating_sub(ERROR_TAIL_BYTES);
    String::from_utf8_lossy(&bytes[from..]).trim().to_owned()
}
