use animemoria_capture::WindowGeometry;
use animemoria_core::{
    AspectMode, AspectSetting, NormRect, PixelRect, Size, VideoElement, crop, detect_content,
    video_content_rect, viewport_origin,
};
use animemoria_ipc::VideoBox;
use animemoria_media::{CropRatio, PixelLayout, RawFrame};

pub fn region(
    frame: &RawFrame,
    geometry: Option<WindowGeometry>,
    element: Option<&VideoBox>,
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
    let video = element
        .zip(geometry)
        .and_then(|(element, geometry)| placed(size, geometry, element))
        .or_else(|| content(frame, shown))
        .unwrap_or(shown);
    crop(size, video, mode(aspect)).unwrap_or(whole)
}

fn placed(size: Size, geometry: WindowGeometry, element: &VideoBox) -> Option<PixelRect> {
    let ratio = element.device_pixel_ratio;
    let origin = match geometry.viewport {
        Some(viewport) => (viewport.x, viewport.y),
        None => {
            let inner = (element.inner_width, element.inner_height);
            viewport_origin(geometry.client, inner, ratio).ok()?
        }
    };
    let video = VideoElement {
        left: element.left,
        top: element.top,
        width: element.width,
        height: element.height,
        device_pixel_ratio: ratio,
        viewport_origin: origin,
        intrinsic: Size {
            width: element.video_width,
            height: element.video_height,
        },
    };
    video_content_rect(size, video).ok()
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
