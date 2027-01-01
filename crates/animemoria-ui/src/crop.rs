use animemoria_core::{PixelRect, Size};
use animemoria_media::CropRatio;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Free,
    Full,
    Wide,
    Standard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Move,
    Corner { right: bool, bottom: bool },
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy)]
struct Span {
    start: u32,
    length: u32,
    bound: u32,
}

impl Span {
    fn end(self) -> u32 {
        self.start + self.length
    }

    fn far_side(self, at: f64, reach: f64) -> Option<bool> {
        let (low, high) = (f64::from(self.start), f64::from(self.end()));
        let inward = reach.min(f64::from(self.length) / 3.0);
        if at >= low - reach && at <= low + inward {
            Some(false)
        } else if at >= high - inward && at <= high + reach {
            Some(true)
        } else {
            None
        }
    }

    fn covers(self, at: f64, reach: f64) -> bool {
        at >= f64::from(self.start) - reach && at <= f64::from(self.end()) + reach
    }

    fn pulled(self, far: bool, by: f64, ratio: Option<f64>, across: u32) -> Self {
        let anchor = if far { self.start } else { self.end() };
        let room = if far { self.bound - anchor } else { anchor };
        let limit = ratio.map_or(f64::from(room), |ratio| {
            f64::from(room).min(f64::from(across) * ratio)
        });
        let least = (f64::from(Crop::SMALLEST) * ratio.unwrap_or(1.0).max(1.0)).min(limit);
        let by = if far { by } else { -by };
        let length = (f64::from(self.length) + by).clamp(least, limit).round() as u32;
        Self {
            start: if far { anchor } else { anchor - length },
            length,
            ..self
        }
    }

    fn centred(self, length: u32) -> Self {
        let length = length.min(self.bound);
        let centre = f64::from(self.start) + f64::from(self.length) / 2.0;
        let start = (centre - f64::from(length) / 2.0).round();
        Self {
            start: start.clamp(0.0, f64::from(self.bound - length)) as u32,
            length,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    bounds: Size,
    rect: PixelRect,
    ratio: Option<(u32, u32)>,
}

impl Crop {
    const SMALLEST: u32 = 16;

    pub fn new(bounds: Size, rect: PixelRect) -> Self {
        let width = rect.width.clamp(1, bounds.width.max(1));
        let height = rect.height.clamp(1, bounds.height.max(1));
        Self {
            bounds,
            rect: PixelRect {
                x: rect.x.min(bounds.width.saturating_sub(width)),
                y: rect.y.min(bounds.height.saturating_sub(height)),
                width,
                height,
            },
            ratio: None,
        }
    }

    pub fn full(bounds: Size) -> Self {
        let whole = PixelRect {
            x: 0,
            y: 0,
            width: bounds.width,
            height: bounds.height,
        };
        Self::new(bounds, whole)
    }

    pub fn rect(&self) -> PixelRect {
        self.rect
    }

    pub fn bounds(&self) -> Size {
        self.bounds
    }

    pub fn locked(&self) -> bool {
        self.ratio.is_some()
    }

    pub fn shape(&mut self, shape: Shape) {
        match shape {
            Shape::Free => self.ratio = None,
            Shape::Full => *self = Self::full(self.bounds),
            Shape::Wide => self.fill((16, 9)),
            Shape::Standard => self.fill((4, 3)),
        }
    }

    pub fn lock(&mut self, locked: bool) {
        self.ratio = locked.then_some((self.rect.width, self.rect.height));
    }

    fn across(&self) -> Span {
        Span {
            start: self.rect.x,
            length: self.rect.width,
            bound: self.bounds.width,
        }
    }

    fn down(&self) -> Span {
        Span {
            start: self.rect.y,
            length: self.rect.height,
            bound: self.bounds.height,
        }
    }

    fn with(&self, across: Span, down: Span) -> Self {
        Self {
            rect: PixelRect {
                x: across.start,
                y: down.start,
                width: across.length,
                height: down.length,
            },
            ..*self
        }
    }

    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        self.across().covers(x, 0.0) && self.down().covers(y, 0.0)
    }

    pub fn grip(&self, (x, y): (f64, f64), reach: f64) -> Grip {
        let (across, down) = (self.across(), self.down());
        match (across.far_side(x, reach), down.far_side(y, reach)) {
            (Some(right), Some(bottom)) => Grip::Corner { right, bottom },
            (Some(false), None) if down.covers(y, reach) => Grip::Left,
            (Some(true), None) if down.covers(y, reach) => Grip::Right,
            (None, Some(false)) if across.covers(x, reach) => Grip::Top,
            (None, Some(true)) if across.covers(x, reach) => Grip::Bottom,
            _ => Grip::Move,
        }
    }

    pub fn dragged(&self, grip: Grip, (dx, dy): (f64, f64)) -> Self {
        let rect = self.rect;
        match grip {
            Grip::Move => {
                let shift = |at: u32, by: f64, room: u32| {
                    (f64::from(at) + by).round().clamp(0.0, f64::from(room)) as u32
                };
                let moved = PixelRect {
                    x: shift(rect.x, dx, self.bounds.width - rect.width),
                    y: shift(rect.y, dy, self.bounds.height - rect.height),
                    ..rect
                };
                Self {
                    rect: moved,
                    ..*self
                }
            }
            Grip::Corner { right, bottom } => self.resized(right, bottom, (dx, dy)),
            Grip::Left => self.widened(false, dx),
            Grip::Right => self.widened(true, dx),
            Grip::Top => self.heightened(false, dy),
            Grip::Bottom => self.heightened(true, dy),
        }
    }

    fn resized(&self, right: bool, bottom: bool, (dx, dy): (f64, f64)) -> Self {
        let rect = self.rect;
        let anchor_x = if right { rect.x } else { rect.x + rect.width };
        let anchor_y = if bottom { rect.y } else { rect.y + rect.height };
        let room_x = if right {
            self.bounds.width - anchor_x
        } else {
            anchor_x
        };
        let room_y = if bottom {
            self.bounds.height - anchor_y
        } else {
            anchor_y
        };
        let grown = |length: u32, by: f64, outward: bool, room: u32| {
            let by = if outward { by } else { -by };
            (f64::from(length) + by).clamp(f64::from(Crop::SMALLEST.min(room)), f64::from(room))
        };
        let mut width = grown(rect.width, dx, right, room_x);
        let mut height = grown(rect.height, dy, bottom, room_y);
        if let Some((across, down)) = self.ratio {
            let ratio = f64::from(across) / f64::from(down);
            width = width.min(f64::from(room_y) * ratio);
            height = width / ratio;
        }
        let (width, height) = (width.round() as u32, height.round() as u32);
        Self {
            rect: PixelRect {
                x: if right { anchor_x } else { anchor_x - width },
                y: if bottom { anchor_y } else { anchor_y - height },
                width,
                height,
            },
            ..*self
        }
    }

    fn aspect(&self) -> Option<f64> {
        self.ratio
            .map(|(across, down)| f64::from(across) / f64::from(down))
    }

    fn widened(&self, right: bool, by: f64) -> Self {
        let ratio = self.aspect();
        let across = self.across().pulled(right, by, ratio, self.bounds.height);
        let down = ratio.map_or_else(
            || self.down(),
            |ratio| {
                let height = (f64::from(across.length) / ratio).round() as u32;
                self.down().centred(height)
            },
        );
        self.with(across, down)
    }

    fn heightened(&self, bottom: bool, by: f64) -> Self {
        let ratio = self.aspect().map(f64::recip);
        let down = self.down().pulled(bottom, by, ratio, self.bounds.width);
        let across = ratio.map_or_else(
            || self.across(),
            |ratio| {
                let width = (f64::from(down.length) / ratio).round() as u32;
                self.across().centred(width)
            },
        );
        self.with(across, down)
    }

    fn fill(&mut self, (across, down): (u32, u32)) {
        let Size { width, height } = self.bounds;
        let fitted = (u64::from(height) * u64::from(across) / u64::from(down)) as u32;
        let size = if fitted <= width {
            (fitted, height)
        } else {
            let fitted = u64::from(width) * u64::from(down) / u64::from(across);
            (width, fitted as u32)
        };
        self.rect = PixelRect {
            x: (width - size.0) / 2,
            y: (height - size.1) / 2,
            width: size.0,
            height: size.1,
        };
        self.ratio = Some((across, down));
    }

    pub fn ratios(&self) -> CropRatio {
        let (width, height) = (f64::from(self.bounds.width), f64::from(self.bounds.height));
        CropRatio {
            x: f64::from(self.rect.x) / width,
            y: f64::from(self.rect.y) / height,
            width: (f64::from(self.rect.width) / width).min(1.0),
            height: (f64::from(self.rect.height) / height).min(1.0),
        }
    }

    pub fn whole(&self) -> bool {
        self.rect.width == self.bounds.width && self.rect.height == self.bounds.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub left: f64,
    pub top: f64,
    pub scale: f64,
}

impl Fit {
    pub const MARGIN: f64 = 16.0;

    pub fn new(source: Size, (width, height): (f64, f64), margin: f64) -> Self {
        let (across, down) = (f64::from(source.width), f64::from(source.height));
        let room = |length: f64| (length - 2.0 * margin).max(0.0);
        let scale = (room(width) / across)
            .min(room(height) / down)
            .max(f64::MIN_POSITIVE);
        Self {
            left: (width - across * scale) / 2.0,
            top: (height - down * scale) / 2.0,
            scale,
        }
    }

    pub fn source(&self, (x, y): (f64, f64)) -> (f64, f64) {
        ((x - self.left) / self.scale, (y - self.top) / self.scale)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropDrag {
    grip: Grip,
    from: Crop,
    fit: Fit,
    origin: (f64, f64),
}

impl CropDrag {
    const REACH: f64 = 20.0;

    pub fn begin(crop: Crop, area: (f64, f64), at: (f64, f64), scale: f64) -> Self {
        let fit = Fit::new(crop.bounds(), area, Fit::MARGIN * scale);
        let origin = fit.source(at);
        Self {
            grip: crop.grip(origin, Self::REACH * scale / fit.scale),
            from: crop,
            fit,
            origin,
        }
    }

    pub fn hover(crop: Crop, area: (f64, f64), at: (f64, f64), scale: f64) -> Option<Grip> {
        let drag = Self::begin(crop, area, at, scale);
        (drag.grip != Grip::Move || crop.contains(drag.origin)).then_some(drag.grip)
    }

    pub fn to(&self, at: (f64, f64)) -> Crop {
        let (x, y) = self.fit.source(at);
        let moved = (x - self.origin.0, y - self.origin.1);
        self.from.dragged(self.grip, moved)
    }
}
