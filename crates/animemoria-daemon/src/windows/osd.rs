use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winsafe::co;
use winsafe::prelude::*;
use winsafe::{self as w, gui};

pub struct Osd {
    window: gui::WindowMain,
    text: Rc<RefCell<String>>,
    until: Option<Instant>,
}

impl Osd {
    const WIDTH: i32 = 640;
    const HEIGHT: i32 = 72;
    const TOP: i32 = 48;
    const OPACITY: u8 = 220;
    const FONT_HEIGHT: i32 = 30;
    const SHOWN: Duration = Duration::from_millis(1500);

    pub fn new(window: &gui::WindowMain) -> Self {
        let text = Rc::new(RefCell::new(String::new()));
        let (painted, shown) = (window.clone(), text.clone());
        window.on().wm_paint(move || {
            paint(painted.hwnd(), &shown.borrow())?;
            Ok(())
        });
        Self {
            window: window.clone(),
            text,
            until: None,
        }
    }

    pub fn show(&mut self, text: String) {
        *self.text.borrow_mut() = text;
        if let Err(error) = place(self.window.hwnd()) {
            tracing::warn!(%error, "overlay cannot be shown");
            return;
        }
        self.until = Some(Instant::now() + Osd::SHOWN);
    }

    pub fn expire(&mut self) {
        if self.until.is_some_and(|until| Instant::now() >= until) {
            self.window.hwnd().ShowWindow(co::SW::HIDE);
            self.until = None;
        }
    }
}

fn place(window: &w::HWND) -> w::SysResult<()> {
    window.SetLayeredWindowAttributes(
        w::COLORREF::from_rgb(0, 0, 0),
        Osd::OPACITY,
        co::LWA::ALPHA,
    )?;
    let left = (w::GetSystemMetrics(co::SM::CXSCREEN) - Osd::WIDTH) / 2;
    window.SetWindowPos(
        w::HwndPlace::Place(co::HWND_PLACE::TOPMOST),
        w::POINT {
            x: left,
            y: Osd::TOP,
        },
        w::SIZE {
            cx: Osd::WIDTH,
            cy: Osd::HEIGHT,
        },
        co::SWP::NOACTIVATE,
    )?;
    window.ShowWindow(co::SW::SHOWNOACTIVATE);
    window.InvalidateRect(None, true)
}

fn paint(window: &w::HWND, text: &str) -> w::SysResult<()> {
    let painting = window.BeginPaint()?;
    let area = window.GetClientRect()?;
    fill(&painting, area)?;
    label(&painting, text, area)
}

fn fill(painting: &w::HDC, area: w::RECT) -> w::SysResult<()> {
    let background = w::HBRUSH::CreateSolidBrush(w::COLORREF::from_rgb(24, 24, 32))?;
    painting.FillRect(area, &background)
}

fn label(painting: &w::HDC, text: &str, mut area: w::RECT) -> w::SysResult<()> {
    let font = font()?;
    let _selected = painting.SelectObject(&*font)?;
    write(painting, text, &mut area)
}

fn font() -> w::SysResult<w::guard::DeleteObjectGuard<w::HFONT>> {
    w::HFONT::CreateFont(
        w::SIZE {
            cx: 0,
            cy: Osd::FONT_HEIGHT,
        },
        0,
        0,
        co::FW::SEMIBOLD,
        false,
        false,
        false,
        co::CHARSET::DEFAULT,
        co::OUT_PRECIS::DEFAULT,
        co::CLIP::DEFAULT_PRECIS,
        co::QUALITY::CLEARTYPE,
        co::PITCH::DEFAULT,
        "Yu Gothic UI",
    )
}

fn write(painting: &w::HDC, text: &str, area: &mut w::RECT) -> w::SysResult<()> {
    painting.SetBkMode(co::BKMODE::TRANSPARENT)?;
    painting.SetTextColor(w::COLORREF::from_rgb(255, 255, 255))?;
    let format = co::DT::CENTER | co::DT::VCENTER | co::DT::SINGLELINE | co::DT::END_ELLIPSIS;
    painting.DrawText(text, area, format)?;
    Ok(())
}
