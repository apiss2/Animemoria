use std::fs;
use std::io::{stdin, stdout};
use std::path::Path;
use std::process::Command;

use animemoria_core::{PixelRect, Size, VideoElement, video_content_rect, viewport_origin};
use animemoria_native_host::{read_message, write_message};
use anyhow::{Context as _, Result, ensure};
use objc2_core_graphics::CGMainDisplayID;
use screencapturekit::prelude::*;
use serde_json::{Value, json};

const TITLE: &str = "animemoria-probe";

struct Shot {
    size: Size,
    video: Option<PixelRect>,
}

fn window_id() -> Result<u32> {
    SCShareableContent::get()?
        .windows()
        .into_iter()
        .filter(|window| window.title().is_some_and(|title| title.contains(TITLE)))
        .max_by(|a, b| {
            let area = |w: &SCWindow| w.frame().size.width * w.frame().size.height;
            area(a).total_cmp(&area(b))
        })
        .map(|window| window.window_id())
        .context("probe window not found")
}

fn run_tool(command: &mut Command) -> Result<Vec<u8>> {
    let output = command.output()?;
    ensure!(
        output.status.success(),
        "{:?} failed: {}",
        command.get_program(),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output.stdout)
}

fn png_size(png: &[u8]) -> Result<Size> {
    let field = |at: usize| -> Result<u32> {
        let bytes = png.get(at..at + 4).context("truncated PNG")?;
        Ok(u32::from_be_bytes(bytes.try_into()?))
    };
    Ok(Size {
        width: field(16)?,
        height: field(20)?,
    })
}

fn magenta_bounds(bgra: &[u8], width: usize) -> Option<PixelRect> {
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (index, pixel) in bgra.as_chunks::<4>().0.iter().enumerate() {
        if pixel[0] < 200 || pixel[1] > 100 || pixel[2] < 200 {
            continue;
        }
        let (x, y) = (index % width, index / width);
        let (left, top, right, bottom) = bounds.unwrap_or((x, y, x, y));
        bounds = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
    }
    bounds.map(|(left, top, right, bottom)| PixelRect {
        x: left as u32,
        y: top as u32,
        width: (right - left + 1) as u32,
        height: (bottom - top + 1) as u32,
    })
}

fn shoot(path: &Path) -> Result<Shot> {
    let id = window_id()?;
    run_tool(
        Command::new("/usr/sbin/screencapture")
            .args(["-x", "-o", &format!("-l{id}")])
            .arg(path),
    )?;
    let size = png_size(&fs::read(path)?)?;
    let pixels = run_tool(
        Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-f", "rawvideo", "-pix_fmt", "bgra", "-"]),
    )?;
    Ok(Shot {
        size,
        video: magenta_bounds(&pixels, size.width as usize),
    })
}

fn number(message: &Value, name: &str) -> Result<f64> {
    message[name]
        .as_f64()
        .with_context(|| format!("missing number {name}"))
}

fn predict(message: &Value, frame: Size) -> Result<(u32, u32, PixelRect)> {
    let ratio = number(message, "dpr")?;
    let inner = (
        number(message, "innerWidth")?,
        number(message, "innerHeight")?,
    );
    let whole = PixelRect {
        x: 0,
        y: 0,
        width: frame.width,
        height: frame.height,
    };
    let origin = viewport_origin(whole, inner, ratio)?;
    let element = VideoElement {
        left: number(message, "left")?,
        top: number(message, "top")?,
        width: number(message, "width")?,
        height: number(message, "height")?,
        device_pixel_ratio: ratio,
        viewport_origin: origin,
        intrinsic: Size {
            width: number(message, "videoWidth")? as u32,
            height: number(message, "videoHeight")? as u32,
        },
    };
    Ok((origin.0, origin.1, video_content_rect(frame, element)?))
}

fn measure(message: &Value, path: &Path) -> Result<Value> {
    let shot = shoot(path)?;
    let truth = shot.video.context("video colour not found in capture")?;
    let (left, top, rect) = predict(message, shot.size)?;
    let edges = |r: PixelRect| [r.x, r.y, r.x + r.width, r.y + r.height];
    let error = edges(rect)
        .into_iter()
        .zip(edges(truth))
        .map(|(a, b)| a.abs_diff(b))
        .max();
    Ok(json!({
        "frame": [shot.size.width, shot.size.height],
        "origin": [left, top],
        "formula": { "rect": edges(rect), "truth": edges(truth), "error": error },
    }))
}

pub fn run() -> Result<()> {
    CGMainDisplayID();
    let path = std::env::temp_dir().join(format!("animemoria-probe-{}.png", std::process::id()));
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    while let Some(message) = read_message(&mut input)? {
        let reply = measure(&message, &path)
            .unwrap_or_else(|error| json!({ "failure": format!("{error:#}") }));
        write_message(&mut output, &reply)?;
    }
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}
