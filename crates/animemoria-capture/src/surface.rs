use std::collections::HashSet;

use animemoria_core::PixelRect;

use crate::WindowInfo;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Content {
    pub width: f64,
    pub height: f64,
    pub content_scale: f64,
    pub scale_factor: f64,
}

impl Content {
    fn native(self) -> Option<(u32, u32)> {
        let width = even_pixels(self.width / self.content_scale * self.scale_factor)?;
        let height = even_pixels(self.height / self.content_scale * self.scale_factor)?;
        Some((width, height))
    }
}

fn even_pixels(length: f64) -> Option<u32> {
    let rounded = length.round();
    (rounded >= 2.0 && rounded <= f64::from(u16::MAX)).then_some(rounded as u32 & !1)
}

pub fn resize_target(surface: (u32, u32), content: Content) -> Option<(u32, u32)> {
    const TOLERANCE: u32 = 2;
    let (width, height) = content.native()?;
    let differs = width.abs_diff(surface.0) > TOLERANCE || height.abs_diff(surface.1) > TOLERANCE;
    differs.then_some((width, height))
}

pub fn full_rect(width: f64, height: f64, scale: f64) -> Option<PixelRect> {
    Some(PixelRect {
        x: 0,
        y: 0,
        width: even_pixels(width * scale)?,
        height: even_pixels(height * scale)?,
    })
}

pub fn capturable(layer: i32, width: f64, height: f64) -> bool {
    const SIDE_MIN: f64 = 120.0;
    layer == 0 && width >= SIDE_MIN && height >= SIDE_MIN
}

pub fn mark(windows: &mut [WindowInfo], front_to_back: &[u32], audible: &HashSet<u32>) {
    let active = front_to_back
        .iter()
        .map(|&id| u64::from(id))
        .find(|&id| windows.iter().any(|window| window.id == id));
    for window in windows {
        window.active = active == Some(window.id);
        window.audible = audible.contains(&window.process_id);
    }
}
