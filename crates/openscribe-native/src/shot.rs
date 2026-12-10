use xcap::Monitor;
use xcap::image::codecs::jpeg::JpegEncoder;
use xcap::image::imageops::{self, FilterType};
use xcap::image::{DynamicImage, RgbaImage};

use crate::{Bounds, Shot};

const MAX_WIDTH: u32 = 2560;
const JPEG_QUALITY: u8 = 85;

struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

pub(crate) fn capture(x: f64, y: f64, target: Option<Bounds>) -> Option<Shot> {
    let monitor = Monitor::from_point(x.floor() as i32, y.floor() as i32).ok()?;
    let area = Area {
        x: f64::from(monitor.x().ok()?),
        y: f64::from(monitor.y().ok()?),
        w: f64::from(monitor.width().ok()?),
        h: f64::from(monitor.height().ok()?),
    };
    if area.w <= 0.0 || area.h <= 0.0 {
        return None;
    }
    let image = monitor.capture_image().ok()?;
    let jpeg = encode(shrink(image))?;
    let monitor = Bounds {
        x: area.x,
        y: area.y,
        w: area.w,
        h: area.h,
    };
    Some(Shot {
        jpeg,
        click: Some(point_fraction(&area, x, y)),
        target: target.and_then(|b| bounds_fraction(&area, b)),
        monitor,
        masks: Vec::new(),
    })
}

fn shrink(image: RgbaImage) -> RgbaImage {
    if image.width() <= MAX_WIDTH {
        return image;
    }
    let height =
        (u64::from(image.height()) * u64::from(MAX_WIDTH) / u64::from(image.width())).max(1) as u32;
    imageops::resize(&image, MAX_WIDTH, height, FilterType::Triangle)
}

fn encode(image: RgbaImage) -> Option<Vec<u8>> {
    let rgb = DynamicImage::ImageRgba8(image).into_rgb8();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
        .encode_image(&rgb)
        .ok()?;
    Some(jpeg)
}

fn unit(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn point_fraction(area: &Area, x: f64, y: f64) -> (f32, f32) {
    (
        unit((x - area.x) / area.w) as f32,
        unit((y - area.y) / area.h) as f32,
    )
}

fn bounds_fraction(area: &Area, b: Bounds) -> Option<[f32; 4]> {
    let left = unit((b.x - area.x) / area.w);
    let top = unit((b.y - area.y) / area.h);
    let right = unit((b.x + b.w - area.x) / area.w);
    let bottom = unit((b.y + b.h - area.y) / area.h);
    (right > left && bottom > top).then_some([
        left as f32,
        top as f32,
        (right - left) as f32,
        (bottom - top) as f32,
    ])
}
