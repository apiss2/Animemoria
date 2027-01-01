use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use animemoria_daemon::{Card, Cue, Overlay};
use winsafe::co;
use winsafe::prelude::*;
use winsafe::{self as w, gui};

pub struct Osd {
    window: gui::WindowMain,
    overlay: Rc<RefCell<Overlay>>,
    shown: Option<(String, bool)>,
}

impl Osd {
    const WIDTH: i32 = 640;
    const HEIGHT: i32 = 72;
    const TOP: i32 = 48;
    const OPACITY: u8 = 220;
    const FONT_HEIGHT: i32 = 30;

    pub fn new(window: &gui::WindowMain) -> Self {
        let overlay = Rc::new(RefCell::new(Overlay::default()));
        let (painted, shown) = (window.clone(), overlay.clone());
        window.on().wm_paint(move || {
            paint(painted.hwnd(), shown.borrow().card(Instant::now()))?;
            Ok(())
        });
        Self {
            window: window.clone(),
            overlay,
            shown: None,
        }
    }

    pub fn cue(&mut self, cue: Cue) {
        self.overlay.borrow_mut().cue(cue, Instant::now());
        self.tick();
    }

    pub fn tick(&mut self) {
        let card = self.overlay.borrow().card(Instant::now()).map(|card| {
            let spinning = card.spun.is_some();
            (card.text.to_owned(), spinning)
        });
        let shown = if card != self.shown {
            self.present(card.is_some())
        } else if card.as_ref().is_some_and(|(_, spinning)| *spinning) {
            self.window.hwnd().InvalidateRect(None, false)
        } else {
            return;
        };
        if let Err(error) = shown {
            tracing::warn!(%error, "overlay cannot be shown");
        }
        self.shown = card;
    }

    fn present(&self, visible: bool) -> w::SysResult<()> {
        if visible {
            return place(self.window.hwnd());
        }
        self.window.hwnd().ShowWindow(co::SW::HIDE);
        Ok(())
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
    window.InvalidateRect(None, false)
}

fn paint(window: &w::HWND, card: Option<Card>) -> w::SysResult<()> {
    let painting = window.BeginPaint()?;
    let area = window.GetClientRect()?;
    buffered(&painting, area, card)
}

fn buffered(painting: &w::HDC, area: w::RECT, card: Option<Card>) -> w::SysResult<()> {
    let buffer = painting.CreateCompatibleDC()?;
    let bitmap = painting.CreateCompatibleBitmap(area.right, area.bottom)?;
    let _selected = buffer.SelectObject(&*bitmap)?;
    compose(&buffer, area, card)?;
    copy(painting, &buffer, area)
}

fn compose(painting: &w::HDC, area: w::RECT, card: Option<Card>) -> w::SysResult<()> {
    fill(painting, area, w::COLORREF::from_rgb(24, 24, 32))?;
    match card {
        Some(card) => draw(painting, card, area),
        None => Ok(()),
    }
}

fn copy(painting: &w::HDC, buffer: &w::HDC, area: w::RECT) -> w::SysResult<()> {
    let origin = w::POINT { x: 0, y: 0 };
    let size = w::SIZE {
        cx: area.right,
        cy: area.bottom,
    };
    painting.BitBlt(origin, size, buffer, origin, co::ROP::SRCCOPY)
}

fn fill(painting: &w::HDC, area: w::RECT, color: w::COLORREF) -> w::SysResult<()> {
    let brush = w::HBRUSH::CreateSolidBrush(color)?;
    painting.FillRect(area, &brush)
}

fn draw(painting: &w::HDC, card: Card, mut area: w::RECT) -> w::SysResult<()> {
    let font = font()?;
    let _selected = painting.SelectObject(&*font)?;
    match card.spun {
        Some(spun) => waiting(painting, card.text, area, spun),
        None => write(painting, card.text, &mut area, co::DT::CENTER),
    }
}

fn waiting(painting: &w::HDC, text: &str, mut area: w::RECT, spun: Duration) -> w::SysResult<()> {
    const SPINNER: i32 = 32;
    const GAP: i32 = 16;
    let width = painting.GetTextExtentPoint32(text)?.cx;
    let left = ((area.right - SPINNER - GAP - width) / 2).max(GAP);
    spinner(painting, (left + SPINNER / 2, area.bottom / 2), spun)?;
    area.left = left + SPINNER + GAP;
    write(painting, text, &mut area, co::DT::LEFT)
}

fn spinner(painting: &w::HDC, (x, y): (i32, i32), spun: Duration) -> w::SysResult<()> {
    const DOTS: u32 = 8;
    const RING: f64 = 12.0;
    const TURN: f64 = 1.0;
    let pen = w::HPEN::GetStockObject(co::STOCK_PEN::NULL)?;
    let _pen = painting.SelectObject(&pen)?;
    let turned = spun.as_secs_f64() / TURN * TAU;
    for index in 0..DOTS {
        let behind = f64::from(index) / f64::from(DOTS);
        let angle = turned - behind * TAU;
        let centre = (
            x + (RING * angle.sin()).round() as i32,
            y - (RING * angle.cos()).round() as i32,
        );
        dot(painting, centre, (255.0 - behind * 200.0) as u8)?;
    }
    Ok(())
}

fn dot(painting: &w::HDC, (x, y): (i32, i32), shade: u8) -> w::SysResult<()> {
    const RADIUS: i32 = 4;
    let brush = w::HBRUSH::CreateSolidBrush(w::COLORREF::from_rgb(shade, shade, shade))?;
    let _selected = painting.SelectObject(&*brush)?;
    painting.Ellipse(w::RECT {
        left: x - RADIUS,
        top: y - RADIUS,
        right: x + RADIUS,
        bottom: y + RADIUS,
    })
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

fn write(painting: &w::HDC, text: &str, area: &mut w::RECT, align: co::DT) -> w::SysResult<()> {
    painting.SetBkMode(co::BKMODE::TRANSPARENT)?;
    painting.SetTextColor(w::COLORREF::from_rgb(255, 255, 255))?;
    let format = align | co::DT::VCENTER | co::DT::SINGLELINE | co::DT::END_ELLIPSIS;
    painting.DrawText(text, area, format)?;
    Ok(())
}
