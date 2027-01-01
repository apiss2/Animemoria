use std::time::{Duration, Instant};

use animemoria_daemon::{Card, Cue, Overlay};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFont, NSPanel, NSScreen, NSStatusWindowLevel, NSTextAlignment,
    NSTextField, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

pub struct Osd {
    marker: MainThreadMarker,
    panel: Retained<NSPanel>,
    label: Retained<NSTextField>,
    overlay: Overlay,
    shown: String,
}

impl Osd {
    const WIDTH: f64 = 420.0;
    const HEIGHT: f64 = 48.0;

    pub fn new(marker: MainThreadMarker) -> Self {
        let panel = panel(marker, NSSize::new(Self::WIDTH, Self::HEIGHT));
        panel.setIgnoresMouseEvents(true);
        let label = label(marker);
        if let Some(content) = panel.contentView() {
            content.addSubview(&label);
        }
        Self {
            marker,
            panel,
            label,
            overlay: Overlay::default(),
            shown: String::new(),
        }
    }

    pub fn cue(&mut self, cue: Cue) {
        self.overlay.cue(cue, Instant::now());
        self.tick();
    }

    pub fn tick(&mut self) {
        let text = self
            .overlay
            .card(Instant::now())
            .map_or_else(String::new, line);
        if text == self.shown {
            return;
        }
        if text.is_empty() {
            self.panel.orderOut(None);
        } else {
            self.label.setStringValue(&NSString::from_str(&text));
            self.place();
            self.panel.orderFrontRegardless();
        }
        self.shown = text;
    }

    fn place(&self) {
        const TOP: f64 = 32.0;
        let Some(screen) = NSScreen::mainScreen(self.marker) else {
            return;
        };
        let area = screen.visibleFrame();
        let origin = NSPoint::new(
            area.origin.x + (area.size.width - Self::WIDTH) / 2.0,
            area.origin.y + area.size.height - TOP - Self::HEIGHT,
        );
        self.panel.setFrameOrigin(origin);
    }
}

fn line(card: Card) -> String {
    const FRAMES: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    const FRAME: Duration = Duration::from_millis(80);
    match card.spun {
        Some(spun) => {
            let frame = (spun.as_millis() / FRAME.as_millis()) as usize % FRAMES.len();
            format!("{}  {}", FRAMES[frame], card.text)
        }
        None => card.text.to_owned(),
    }
}

pub(super) fn panel(marker: MainThreadMarker, size: NSSize) -> Retained<NSPanel> {
    let area = NSRect::new(NSPoint::new(0.0, 0.0), size);
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(marker),
        area,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setLevel(NSStatusWindowLevel);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
        0.09, 0.09, 0.13, 0.86,
    )));
    panel.setHidesOnDeactivate(false);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    panel
}

fn label(marker: MainThreadMarker) -> Retained<NSTextField> {
    const FONT_SIZE: f64 = 18.0;
    const LINE_HEIGHT: f64 = 24.0;
    let label = NSTextField::labelWithString(&NSString::new(), marker);
    label.setFrame(NSRect::new(
        NSPoint::new(12.0, (Osd::HEIGHT - LINE_HEIGHT) / 2.0),
        NSSize::new(Osd::WIDTH - 24.0, LINE_HEIGHT),
    ));
    label.setAlignment(NSTextAlignment::Center);
    label.setFont(Some(&NSFont::systemFontOfSize(FONT_SIZE)));
    label.setTextColor(Some(&NSColor::whiteColor()));
    label
}
