use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::process::{ChildStderr, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use animemoria_media::{CropRatio, command};

use crate::frames::{Frame, dedupe};
use crate::{GifError, GifRequest, LONGEST};

pub(crate) struct Animation {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
}

struct Shown {
    at: Duration,
    length: Duration,
    width: u32,
    height: u32,
}

pub(crate) fn read(request: &GifRequest) -> Result<Animation, GifError> {
    let mut filters = Vec::new();
    if let Some(crop) = request.crop.map(CropRatio::filter).transpose()? {
        filters.push(crop);
    }
    if let Some(width) = request.width {
        filters.push(format!("scale='min({width},iw)':-2:flags=lanczos"));
    }
    filters.push("format=rgba,showinfo".to_owned());
    let mut child = command(&request.ffmpeg)
        .args(["-v", "info", "-nostats", "-ss"])
        .arg(format!("{:.6}", request.start.as_secs_f64()))
        .arg("-t")
        .arg(format!("{:.6}", request.length.min(LONGEST).as_secs_f64()))
        .arg("-i")
        .arg(&request.input)
        .args(["-map", "0:v:0", "-vf", &filters.join(",")])
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (mut pictures, Some(log)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(GifError::Decode("no output".to_owned()));
    };
    let (shown, errors) = watch(log);
    let animation = pictures
        .as_mut()
        .map(|pictures| collect(pictures, &shown, request.quality.frames_per_second()));
    drop(pictures);
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    match animation {
        Some(Ok(animation)) if status.success() => Ok(animation),
        Some(Err(GifError::Empty)) if status.success() => Err(GifError::Empty),
        _ => Err(GifError::Decode(errors)),
    }
}

fn watch(log: ChildStderr) -> (Receiver<Shown>, thread::JoinHandle<String>) {
    let (sender, receiver) = channel();
    let errors = thread::spawn(move || {
        let mut last = String::new();
        for line in BufReader::new(log).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            match shown(&line) {
                Some(frame) => {
                    sender.send(frame).ok();
                }
                None if !line.trim().is_empty() => line.trim().clone_into(&mut last),
                None => {}
            }
        }
        last
    });
    (receiver, errors)
}

fn shown(line: &str) -> Option<Shown> {
    if !line.contains("Parsed_showinfo") {
        return None;
    }
    let value = |key: &str| line.split(key).nth(1)?.split_whitespace().next();
    let time = |key: &str| Duration::try_from_secs_f64(value(key)?.parse().ok()?).ok();
    let (width, height) = value(" s:")?.split_once('x')?;
    Some(Shown {
        at: time(" pts_time:").unwrap_or_default(),
        length: time(" duration_time:")?,
        width: width.parse().ok()?,
        height: height.parse().ok()?,
    })
}

fn collect(
    pictures: &mut impl Read,
    shown: &Receiver<Shown>,
    fps: u32,
) -> Result<Animation, GifError> {
    let step = Duration::from_secs(1) / fps.max(1);
    let mut due = Duration::ZERO;
    let mut frames: Vec<Frame> = Vec::new();
    let mut size = (0, 0);
    let (mut start, mut end) = (None, Duration::ZERO);
    let mut spans: Vec<Duration> = Vec::new();
    for next in shown {
        let mut rgba = vec![0; next.width as usize * next.height as usize * 4];
        match pictures.read_exact(&mut rgba) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }
        size = (next.width, next.height);
        start.get_or_insert(next.at);
        end = next.at + next.length;
        if next.at + step / 4 < due {
            continue;
        }
        while due <= next.at + step / 4 {
            due += step;
        }
        let before = frames.len();
        let frame = Frame {
            rgba,
            shown: Duration::ZERO,
        };
        dedupe(&mut frames, frame);
        if frames.len() > before {
            spans.push(next.at);
        }
    }
    let Some(start) = start else {
        return Err(GifError::Empty);
    };
    spans.push(end.max(start));
    for (frame, span) in frames.iter_mut().zip(spans.windows(2)) {
        frame.shown = span[1].saturating_sub(span[0]);
    }
    Ok(Animation {
        width: size.0,
        height: size.1,
        frames,
    })
}
