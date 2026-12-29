use animemoria_capture::WindowGeometry;
use animemoria_core::{AspectMode, AspectSetting, NormRect, PixelRect, Size, crop, detect_content};
use animemoria_media::{CropRatio, PixelLayout, RawFrame};

pub fn region(
    frame: &RawFrame,
    geometry: Option<WindowGeometry>,
    aspect: AspectSetting,
) -> PixelRect {
    let size = Size {
        width: frame.width,
        height: frame.height,
    };
    let whole = PixelRect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    let shown = geometry
        .map(|g| g.viewport.unwrap_or(g.client))
        .and_then(|rect| clip(rect, size))
        .unwrap_or(whole);
    let video = content(frame, shown).unwrap_or(shown);
    crop(size, video, mode(aspect)).unwrap_or(whole)
}

pub fn crop_ratio(region: PixelRect, width: u32, height: u32) -> Option<CropRatio> {
    let whole = region.x == 0
        && region.y == 0
        && region.width >= width & !1
        && region.height >= height & !1;
    let part = |value: u32, of: u32| f64::from(value) / f64::from(of);
    (!whole).then(|| CropRatio {
        x: part(region.x, width),
        y: part(region.y, height),
        width: part(region.width, width),
        height: part(region.height, height),
    })
}

fn mode(aspect: AspectSetting) -> AspectMode {
    match aspect {
        AspectSetting::Auto => AspectMode::Auto,
        AspectSetting::Wide => AspectMode::Wide,
        AspectSetting::Standard => AspectMode::Standard,
        AspectSetting::Free => {
            NormRect::new(0.0, 0.0, 1.0, 1.0).map_or(AspectMode::Auto, AspectMode::Free)
        }
        AspectSetting::Uncropped => AspectMode::Uncropped,
    }
}

fn clip(rect: PixelRect, size: Size) -> Option<PixelRect> {
    let width = rect.width.min(size.width.saturating_sub(rect.x));
    let height = rect.height.min(size.height.saturating_sub(rect.y));
    (width > 0 && height > 0).then_some(PixelRect {
        width,
        height,
        ..rect
    })
}

fn content(frame: &RawFrame, shown: PixelRect) -> Option<PixelRect> {
    if frame.layout != PixelLayout::Nv12 {
        return None;
    }
    let stride = frame.width as usize;
    let mut luma = Vec::with_capacity(shown.width as usize * shown.height as usize);
    for row in shown.y..shown.y + shown.height {
        let start = row as usize * stride + shown.x as usize;
        luma.extend_from_slice(frame.pixels.get(start..start + shown.width as usize)?);
    }
    let size = Size {
        width: shown.width,
        height: shown.height,
    };
    let found = detect_content(&luma, size).ok()??;
    let area = |r: PixelRect| u64::from(r.width) * u64::from(r.height);
    (area(found) * 2 >= area(shown)).then_some(PixelRect {
        x: shown.x + found.x,
        y: shown.y + found.y,
        ..found
    })
}
