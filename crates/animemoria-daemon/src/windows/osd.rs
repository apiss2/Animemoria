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
    const WIDTH: i32 = 360;
    const HEIGHT: i32 = 60;
    const MARGIN: i32 = 20;
    const OPACITY: u8 = 220;
    const FONT_HEIGHT: i32 = 24;
    const BACKGROUND: (u8, u8, u8) = (24, 24, 32);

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
    let left = w::GetSystemMetrics(co::SM::CXSCREEN) - Osd::WIDTH - Osd::MARGIN;
    window.SetWindowPos(
        w::HwndPlace::Place(co::HWND_PLACE::TOPMOST),
        w::POINT {
            x: left,
            y: Osd::MARGIN,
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
    clear(painting, area)?;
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

fn clear(painting: &w::HDC, area: w::RECT) -> w::SysResult<()> {
    let (red, green, blue) = Osd::BACKGROUND;
    let brush = w::HBRUSH::CreateSolidBrush(w::COLORREF::from_rgb(red, green, blue))?;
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
    const SIDE: i32 = 28;
    const GAP: i32 = 12;
    let width = painting.GetTextExtentPoint32(text)?.cx;
    let left = ((area.right - SIDE - GAP - width) / 2).max(GAP);
    let corner = w::POINT {
        x: left,
        y: (area.bottom - SIDE) / 2,
    };
    spinner(painting, corner, SIDE, spun)?;
    area.left = left + SIDE + GAP;
    write(painting, text, &mut area, co::DT::LEFT)
}

fn spinner(painting: &w::HDC, corner: w::POINT, side: i32, spun: Duration) -> w::SysResult<()> {
    const SAMPLES: i32 = 4;
    let large = side * SAMPLES;
    let buffer = painting.CreateCompatibleDC()?;
    let bitmap = painting.CreateCompatibleBitmap(large, large)?;
    let _selected = buffer.SelectObject(&*bitmap)?;
    ring(&buffer, large, spun)?;
    shrink(painting, corner, side, &buffer, large)
}

fn shrink(
    painting: &w::HDC,
    corner: w::POINT,
    side: i32,
    large: &w::HDC,
    large_side: i32,
) -> w::SysResult<()> {
    painting.SetStretchBltMode(co::STRETCH_MODE::HALFTONE)?;
    painting.StretchBlt(
        corner,
        w::SIZE { cx: side, cy: side },
        large,
        w::POINT { x: 0, y: 0 },
        w::SIZE {
            cx: large_side,
            cy: large_side,
        },
        co::ROP::SRCCOPY,
    )
}

fn ring(painting: &w::HDC, side: i32, spun: Duration) -> w::SysResult<()> {
    let whole = w::RECT {
        left: 0,
        top: 0,
        right: side,
        bottom: side,
    };
    clear(painting, whole)?;
    dots(painting, side, spun)
}

fn dots(painting: &w::HDC, side: i32, spun: Duration) -> w::SysResult<()> {
    const DOTS: u32 = 8;
    const TURN: f64 = 1.0;
    let pen = w::HPEN::GetStockObject(co::STOCK_PEN::NULL)?;
    let _pen = painting.SelectObject(&pen)?;
    let (centre, radius) = (f64::from(side) / 2.0, side / 9);
    let orbit = centre - f64::from(radius) - 1.0;
    let turned = spun.as_secs_f64() / TURN * TAU;
    for index in 0..DOTS {
        let behind = f64::from(index) / f64::from(DOTS);
        let angle = turned - behind * TAU;
        let at = (
            (centre + orbit * angle.sin()).round() as i32,
            (centre - orbit * angle.cos()).round() as i32,
        );
        dot(painting, at, radius, (255.0 - behind * 200.0) as u8)?;
    }
    Ok(())
}

fn dot(painting: &w::HDC, (x, y): (i32, i32), radius: i32, shade: u8) -> w::SysResult<()> {
    let brush = w::HBRUSH::CreateSolidBrush(w::COLORREF::from_rgb(shade, shade, shade))?;
    let _selected = painting.SelectObject(&*brush)?;
    painting.Ellipse(w::RECT {
        left: x - radius,
        top: y - radius,
        right: x + radius,
        bottom: y + radius,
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
