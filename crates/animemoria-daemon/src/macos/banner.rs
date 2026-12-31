use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2_app_kit::{
    NSColor, NSEvent, NSEventType, NSFont, NSLineBreakMode, NSPanel, NSScreen, NSTextField,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::osd::panel;

pub struct Notice {
    pub title: String,
    pub body: String,
    pub capture: Option<i64>,
}

pub struct Banner {
    marker: MainThreadMarker,
    panel: Retained<NSPanel>,
    title: Retained<NSTextField>,
    body: Retained<NSTextField>,
    until: Option<Instant>,
    capture: Option<i64>,
}

impl Banner {
    const WIDTH: f64 = 360.0;
    const HEIGHT: f64 = 64.0;
    const MARGIN: f64 = 16.0;
    const LINE_HEIGHT: f64 = 20.0;
    const SHOWN: Duration = Duration::from_secs(5);

    pub fn new(marker: MainThreadMarker) -> Self {
        let panel = panel(marker, NSSize::new(Self::WIDTH, Self::HEIGHT));
        let title = line(
            marker,
            Self::HEIGHT / 2.0,
            &NSFont::boldSystemFontOfSize(14.0),
        );
        let body = line(
            marker,
            Self::HEIGHT / 2.0 - Self::LINE_HEIGHT,
            &NSFont::systemFontOfSize(12.0),
        );
        if let Some(content) = panel.contentView() {
            content.addSubview(&title);
            content.addSubview(&body);
        }
        Self {
            marker,
            panel,
            title,
            body,
            until: None,
            capture: None,
        }
    }

    pub fn show(&mut self, notice: Notice) {
        self.title
            .setStringValue(&NSString::from_str(&notice.title));
        self.body.setStringValue(&NSString::from_str(&notice.body));
        self.capture = notice.capture;
        self.place();
        self.panel.orderFrontRegardless();
        self.until = Some(Instant::now() + Self::SHOWN);
    }

    pub fn shown(&self) -> bool {
        self.until.is_some()
    }

    pub fn expire(&mut self) {
        if self.until.is_some_and(|until| Instant::now() >= until) {
            self.dismiss();
        }
    }

    pub fn click(&mut self, event: &NSEvent) -> Option<i64> {
        let on_banner = event.r#type() == NSEventType::LeftMouseUp
            && event.windowNumber() == self.panel.windowNumber();
        if !on_banner || !self.shown() {
            return None;
        }
        self.dismiss();
        self.capture.take()
    }

    fn dismiss(&mut self) {
        self.panel.orderOut(None);
        self.until = None;
    }

    fn place(&self) {
        let Some(screen) = NSScreen::mainScreen(self.marker) else {
            return;
        };
        let area = screen.visibleFrame();
        let origin = NSPoint::new(
            area.origin.x + area.size.width - Self::WIDTH - Self::MARGIN,
            area.origin.y + area.size.height - Self::HEIGHT - Self::MARGIN,
        );
        self.panel.setFrameOrigin(origin);
    }
}

fn line(marker: MainThreadMarker, y: f64, font: &NSFont) -> Retained<NSTextField> {
    const PADDING: f64 = 14.0;
    let label = NSTextField::labelWithString(&NSString::new(), marker);
    label.setFrame(NSRect::new(
        NSPoint::new(PADDING, y),
        NSSize::new(Banner::WIDTH - 2.0 * PADDING, Banner::LINE_HEIGHT),
    ));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    label.setFont(Some(font));
    label.setTextColor(Some(&NSColor::whiteColor()));
    label
}
