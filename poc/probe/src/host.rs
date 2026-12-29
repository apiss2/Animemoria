use std::io::{stdin, stdout};

use animemoria_core::{PixelRect, Size, VideoElement, video_content_rect, viewport_origin};
use animemoria_native_host::{read_message, write_message};
use anyhow::{Context as _, Result, anyhow};
use serde_json::{Value, json};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;
use winsafe as w;

const TITLE: &str = "animemoria-probe";
const VIEWPORT_CLASS: &str = "Chrome_RenderWidgetHostHWND";

struct Shot {
    size: Size,
    video: Option<PixelRect>,
}

struct Geometry {
    frame: w::RECT,
    client: PixelRect,
    viewport: Option<PixelRect>,
}

struct Grabber(std::sync::mpsc::Sender<Shot>);

impl GraphicsCaptureApiHandler for Grabber {
    type Flags = std::sync::mpsc::Sender<Shot>;
    type Error = anyhow::Error;

    fn new(context: Context<Self::Flags>) -> Result<Self> {
        Ok(Self(context.flags))
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        control: InternalCaptureControl,
    ) -> Result<()> {
        let size = Size {
            width: frame.width(),
            height: frame.height(),
        };
        let mut scratch = Vec::new();
        let buffer = frame.buffer()?;
        let pixels = buffer.as_nopadding_buffer(&mut scratch);
        let video = magenta_bounds(pixels, size.width as usize);
        self.0.send(Shot { size, video })?;
        control.stop();
        Ok(())
    }
}

fn magenta_bounds(bgra: &[u8], width: usize) -> Option<PixelRect> {
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (index, pixel) in bgra.as_chunks::<4>().0.iter().enumerate() {
        if pixel[0] < 240 || pixel[1] > 20 || pixel[2] < 240 {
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

fn capture() -> Result<Shot> {
    let (shots, shot) = std::sync::mpsc::channel();
    let settings = Settings::new(
        Window::from_contains_name(TITLE)?,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        shots,
    );
    Grabber::start(settings).map_err(|error| anyhow!("capture failed: {error}"))?;
    Ok(shot.recv()?)
}

fn within(window: &w::HWND, frame: w::RECT) -> Result<PixelRect> {
    let client = window.GetClientRect()?;
    let origin = window.ClientToScreen(w::POINT { x: 0, y: 0 })?;
    Ok(PixelRect {
        x: u32::try_from(origin.x - frame.left).unwrap_or(0),
        y: u32::try_from(origin.y - frame.top).unwrap_or(0),
        width: u32::try_from(client.right)?,
        height: u32::try_from(client.bottom)?,
    })
}

fn inspect(window: &w::HWND) -> Result<Geometry> {
    let w::DwmAttr::ExtendedFrameBounds(frame) =
        window.DwmGetWindowAttribute(w::co::DWMWA::EXTENDED_FRAME_BOUNDS)?
    else {
        return Err(anyhow!("unexpected window attribute"));
    };
    let mut viewport = None;
    window.EnumChildWindows(|child| {
        let drawing = child
            .GetClassName()
            .is_ok_and(|name| name == VIEWPORT_CLASS);
        if drawing && child.IsWindowVisible() {
            viewport = within(&child, frame).ok();
        }
        true
    });
    Ok(Geometry {
        frame,
        client: within(window, frame)?,
        viewport,
    })
}

fn geometry() -> Result<Geometry> {
    let mut found = None;
    w::EnumWindows(|window| {
        let titled = window
            .GetWindowText()
            .is_ok_and(|title| title.contains(TITLE));
        if titled && window.IsWindowVisible() {
            found = Some(inspect(&window));
        }
        true
    })?;
    found.context("probe window not found")?
}

fn number(message: &Value, name: &str) -> Result<f64> {
    message[name]
        .as_f64()
        .with_context(|| format!("missing number {name}"))
}

fn predict(message: &Value, frame: Size, origin: (u32, u32)) -> Result<PixelRect> {
    let element = VideoElement {
        left: number(message, "left")?,
        top: number(message, "top")?,
        width: number(message, "width")?,
        height: number(message, "height")?,
        device_pixel_ratio: number(message, "dpr")?,
        viewport_origin: origin,
        intrinsic: Size {
            width: number(message, "videoWidth")? as u32,
            height: number(message, "videoHeight")? as u32,
        },
    };
    Ok(video_content_rect(frame, element)?)
}

fn compare(predicted: Result<PixelRect>, truth: PixelRect) -> Value {
    match predicted {
        Ok(rect) => {
            let edges = |r: PixelRect| [r.x, r.y, r.x + r.width, r.y + r.height];
            let error = edges(rect)
                .into_iter()
                .zip(edges(truth))
                .map(|(a, b)| a.abs_diff(b))
                .max();
            json!({ "rect": edges(rect), "truth": edges(truth), "error": error })
        }
        Err(error) => json!({ "failure": error.to_string() }),
    }
}

fn measure(message: &Value) -> Result<Value> {
    let Geometry {
        frame,
        client,
        viewport,
    } = geometry()?;
    let shot = capture()?;
    let truth = shot.video.context("video colour not found in capture")?;
    let inner = (
        number(message, "innerWidth")?,
        number(message, "innerHeight")?,
    );
    let formula = viewport_origin(client, inner, number(message, "dpr")?)
        .map_err(anyhow::Error::from)
        .and_then(|origin| predict(message, shot.size, origin));
    let child = viewport
        .context("viewport child window not found")
        .and_then(|area| predict(message, shot.size, (area.x, area.y)));
    Ok(json!({
        "frame": [shot.size.width, shot.size.height],
        "bounds": [frame.right - frame.left, frame.bottom - frame.top],
        "formula": compare(formula, truth),
        "child": compare(child, truth),
    }))
}

pub fn run() -> Result<()> {
    w::SetProcessDPIAware()?;
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    while let Some(message) = read_message(&mut input)? {
        let reply =
            measure(&message).unwrap_or_else(|error| json!({ "failure": format!("{error:#}") }));
        write_message(&mut output, &reply)?;
    }
    Ok(())
}
