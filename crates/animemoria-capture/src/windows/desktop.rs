use std::time::Duration;

use animemoria_core::PixelRect;
use winsafe as w;

use super::platform;
use super::sessions::audible_processes;
use crate::{CaptureError, Desktop, WindowGeometry, WindowInfo, counter_to_time};

pub struct WindowsDesktop;

impl WindowsDesktop {
    pub fn new() -> Result<Self, CaptureError> {
        w::SetProcessDPIAware().map_err(platform)?;
        Ok(Self)
    }
}

impl Desktop for WindowsDesktop {
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let foreground = w::HWND::GetForegroundWindow().map(|window| id(&window));
        let audible = audible_processes()?;
        let mut found = Vec::new();
        w::EnumWindows(|window| {
            found.extend(describe(&window, foreground).map(|info| WindowInfo {
                audible: audible.contains(&info.process_id),
                ..info
            }));
            true
        })
        .map_err(platform)?;
        Ok(found)
    }

    fn geometry(&self, window: u64) -> Result<WindowGeometry, CaptureError> {
        let mut found = None;
        w::EnumWindows(|candidate| {
            if id(&candidate) == window {
                found = Some(inspect(&candidate));
            }
            true
        })
        .map_err(platform)?;
        found.ok_or(CaptureError::WindowNotFound)?
    }

    fn now(&self) -> Result<Duration, CaptureError> {
        let counter = w::QueryPerformanceCounter().map_err(platform)?;
        let frequency = w::QueryPerformanceFrequency().map_err(platform)?;
        counter_to_time(counter, frequency).ok_or_else(|| platform("clock is out of range"))
    }
}

fn id(window: &w::HWND) -> u64 {
    window.ptr() as u64
}

fn describe(window: &w::HWND, foreground: Option<u64>) -> Option<WindowInfo> {
    if !window.IsWindowVisible() || cloaked(window) {
        return None;
    }
    let title = window.GetWindowText().ok().filter(|t| !t.is_empty())?;
    let (_, process_id) = window.GetWindowThreadProcessId();
    Some(WindowInfo {
        id: id(window),
        title,
        process_id,
        browser: browser(window),
        active: foreground == Some(id(window)),
        audible: false,
    })
}

fn browser(window: &w::HWND) -> bool {
    const BROWSER_CLASSES: [&str; 2] = ["Chrome_WidgetWin_1", "MozillaWindowClass"];
    window
        .GetClassName()
        .is_ok_and(|name| BROWSER_CLASSES.contains(&name.as_str()))
}

fn cloaked(window: &w::HWND) -> bool {
    matches!(
        window.DwmGetWindowAttribute(w::co::DWMWA::CLOAKED),
        Ok(w::DwmAttr::Cloaked(reason)) if reason.raw() != 0
    )
}

fn inspect(window: &w::HWND) -> Result<WindowGeometry, CaptureError> {
    let attribute = window
        .DwmGetWindowAttribute(w::co::DWMWA::EXTENDED_FRAME_BOUNDS)
        .map_err(platform)?;
    let w::DwmAttr::ExtendedFrameBounds(frame) = attribute else {
        return Err(platform("window has no frame bounds"));
    };
    let mut viewport: Option<PixelRect> = None;
    window.EnumChildWindows(|child| {
        viewport = larger(viewport, drawing_area(&child, frame));
        true
    });
    Ok(WindowGeometry {
        client: within(window, frame)?,
        viewport,
    })
}

fn drawing_area(child: &w::HWND, frame: w::RECT) -> Option<PixelRect> {
    const VIEWPORT_CLASS: &str = "Chrome_RenderWidgetHostHWND";
    let drawing = child
        .GetClassName()
        .is_ok_and(|name| name == VIEWPORT_CLASS);
    (drawing && child.IsWindowVisible())
        .then(|| within(child, frame).ok())
        .flatten()
}

fn larger(current: Option<PixelRect>, other: Option<PixelRect>) -> Option<PixelRect> {
    let area = |r: &PixelRect| u64::from(r.width) * u64::from(r.height);
    current.into_iter().chain(other).max_by_key(area)
}

fn within(window: &w::HWND, frame: w::RECT) -> Result<PixelRect, CaptureError> {
    let client = window.GetClientRect().map_err(platform)?;
    let origin = window
        .ClientToScreen(w::POINT { x: 0, y: 0 })
        .map_err(platform)?;
    let length = |value: i32| u32::try_from(value).unwrap_or(0);
    Ok(PixelRect {
        x: length(origin.x - frame.left),
        y: length(origin.y - frame.top),
        width: length(client.right),
        height: length(client.bottom),
    })
}
