use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::time::Duration;

use core_graphics::window::{
    create_window_list, kCGNullWindowID, kCGWindowListExcludeDesktopElements,
    kCGWindowListOptionOnScreenOnly,
};
use objc2_core_graphics::CGMainDisplayID;
use objc2_quartz_core::CACurrentMediaTime;
use screencapturekit::prelude::*;

use super::session::exists;
use super::{find, platform, shareable};
use crate::{
    CaptureError, Desktop, Process, RecentPids, WindowGeometry, WindowInfo, application_processes,
    audio_output_pids, frontmost, full_rect, owners_of,
};

const BROWSERS: [&str; 3] = [
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "org.mozilla.firefox",
];
const AUDIBLE_LIFETIME: Duration = Duration::from_millis(2500);

pub struct MacDesktop {
    audible: RefCell<RecentPids>,
}

impl MacDesktop {
    pub fn new() -> Result<Self, CaptureError> {
        CGMainDisplayID();
        Ok(Self {
            audible: RefCell::new(RecentPids::new(AUDIBLE_LIFETIME)),
        })
    }
}

impl Desktop for MacDesktop {
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let mut found: Vec<WindowInfo> =
            shareable()?.windows().iter().filter_map(describe).collect();
        let ids: Vec<u32> = found.iter().map(|window| window.id as u32).collect();
        let active = frontmost(&front_to_back()?, &ids).map(u64::from);
        let audible = self
            .audible
            .borrow_mut()
            .at(self.now()?, audible_processes)?;
        for window in &mut found {
            window.active = active == Some(window.id);
            window.audible = audible.contains(&window.process_id);
        }
        Ok(found)
    }

    fn geometry(&self, window: u64) -> Result<WindowGeometry, CaptureError> {
        let target = find(window)?;
        let frame = target.frame();
        let filter = SCContentFilter::create().with_window(&target).build();
        let scale = f64::from(filter.point_pixel_scale());
        let client = full_rect(frame.size.width, frame.size.height, scale)
            .ok_or_else(|| platform("window has no area"))?;
        Ok(WindowGeometry {
            client,
            viewport: None,
        })
    }

    fn now(&self) -> Result<Duration, CaptureError> {
        Duration::try_from_secs_f64(CACurrentMediaTime()).map_err(platform)
    }
}

fn audible_processes() -> Result<HashSet<u32>, CaptureError> {
    let playing = audio_output_pids(&output("pmset", &["-g", "assertions"])?);
    Ok(owners_of(&lineage(&playing)?, &playing))
}

fn lineage(pids: &[u32]) -> Result<HashMap<u32, Process>, CaptureError> {
    let mut known = HashMap::new();
    let mut wanted = pids.to_vec();
    while !wanted.is_empty() {
        let list: Vec<String> = wanted.iter().map(u32::to_string).collect();
        let arguments = ["-o", "pid=,ppid=,comm=", "-p", &list.join(",")];
        let found = application_processes(&output("ps", &arguments)?);
        wanted = found
            .values()
            .map(|process| process.parent)
            .filter(|parent| *parent > 1 && !known.contains_key(parent))
            .collect();
        known.extend(found);
    }
    Ok(known)
}

fn output(program: &str, arguments: &[&str]) -> Result<String, CaptureError> {
    let finished = Command::new(program)
        .args(arguments)
        .output()
        .map_err(platform)?;
    Ok(String::from_utf8_lossy(&finished.stdout).into_owned())
}

fn describe(window: &SCWindow) -> Option<WindowInfo> {
    let normal = window.window_layer() == 0;
    let title = window.title().filter(|title| normal && !title.is_empty())?;
    if !window.is_on_screen() && !exists(u64::from(window.window_id())) {
        return None;
    }
    Some(WindowInfo {
        id: u64::from(window.window_id()),
        title,
        process_id: process_of(window)?,
        browser: browser(window),
        active: false,
        audible: false,
    })
}

fn browser(window: &SCWindow) -> bool {
    window
        .owning_application()
        .is_some_and(|app| BROWSERS.contains(&app.bundle_identifier().as_str()))
}

fn process_of(window: &SCWindow) -> Option<u32> {
    u32::try_from(window.owning_application()?.process_id()).ok()
}

fn front_to_back() -> Result<Vec<u32>, CaptureError> {
    let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let listed = create_window_list(options, kCGNullWindowID)
        .ok_or_else(|| platform("window order is unavailable"))?;
    Ok(listed
        .get_all_values()
        .into_iter()
        .map(|value| value as usize as u32)
        .collect())
}
