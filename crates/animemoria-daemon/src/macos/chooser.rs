use std::cell::Cell;
use std::path::PathBuf;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSModalResponse, NSModalResponseOK, NSOpenPanel};
use objc2_foundation::{MainThreadMarker, NSArray, NSString};
use objc2_uniform_type_identifiers::UTType;

const EDITABLE: [&str; 8] = ["png", "jpg", "jpeg", "mp4", "mkv", "webm", "mov", "gif"];

pub struct Chooser {
    marker: MainThreadMarker,
    open: Option<Retained<NSOpenPanel>>,
}

impl Chooser {
    pub fn new(marker: MainThreadMarker) -> Self {
        Self { marker, open: None }
    }

    pub fn show(&mut self, chosen: Box<dyn FnOnce(PathBuf) + Send>) {
        NSApplication::sharedApplication(self.marker).activate();
        if let Some(panel) = self.open.as_ref().filter(|panel| panel.isVisible()) {
            return panel.makeKeyAndOrderFront(None);
        }
        let panel = panel(self.marker);
        present(&panel, chosen);
        self.open = Some(panel);
    }
}

fn panel(marker: MainThreadMarker) -> Retained<NSOpenPanel> {
    let panel = NSOpenPanel::openPanel(marker);
    let types: Vec<Retained<UTType>> = EDITABLE
        .iter()
        .filter_map(|extension| UTType::typeWithFilenameExtension(&NSString::from_str(extension)))
        .collect();
    panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
    panel
}

fn present(panel: &Retained<NSOpenPanel>, chosen: Box<dyn FnOnce(PathBuf) + Send>) {
    let waiting = Cell::new(Some(chosen));
    let shown = panel.clone();
    let done = RcBlock::new(move |response: NSModalResponse| {
        if response == NSModalResponseOK
            && let Some(path) = picked(&shown)
            && let Some(chosen) = waiting.take()
        {
            chosen(path);
        }
    });
    panel.beginWithCompletionHandler(&done);
}

fn picked(panel: &NSOpenPanel) -> Option<PathBuf> {
    let path = panel.URL()?.path()?;
    Some(PathBuf::from(path.to_string()))
}
