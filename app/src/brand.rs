#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Idle,
    Recording,
    Paused,
}

const INDIGO: [f32; 3] = [79.0, 70.0, 229.0];
const RED: [f32; 3] = [229.0, 72.0, 77.0];
const AMBER: [f32; 3] = [224.0, 146.0, 20.0];

fn rounded_rect(x: f32, y: f32, inset: f32, radius: f32) -> bool {
    let (lo, hi) = (inset, 1.0 - inset);
    if x < lo || x > hi || y < lo || y > hi {
        return false;
    }
    let cx = x.clamp(lo + radius, hi - radius);
    let cy = y.clamp(lo + radius, hi - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

fn glyph(mark: Mark, x: f32, y: f32) -> bool {
    let d = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
    match mark {
        Mark::Idle => (0.17..=0.29).contains(&d),
        Mark::Recording => d <= 0.21,
        Mark::Paused => {
            (0.3..=0.43).contains(&x) && (0.28..=0.72).contains(&y)
                || (0.57..=0.7).contains(&x) && (0.28..=0.72).contains(&y)
        }
    }
}

pub fn rgba(mark: Mark, size: u32) -> Vec<u8> {
    let bg = match mark {
        Mark::Idle => INDIGO,
        Mark::Recording => RED,
        Mark::Paused => AMBER,
    };
    const N: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let inset = if size <= 32 { 0.0 } else { 0.03 };
    for py in 0..size {
        for px in 0..size {
            let (mut tile, mut ink) = (0u32, 0u32);
            for sy in 0..N {
                for sx in 0..N {
                    let x = (px as f32 + (sx as f32 + 0.5) / N as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / N as f32) / size as f32;
                    if rounded_rect(x, y, inset, 0.23) {
                        tile += 1;
                        if glyph(mark, x, y) {
                            ink += 1;
                        }
                    }
                }
            }
            let alpha = tile as f32 / (N * N) as f32;
            let white = if tile == 0 {
                0.0
            } else {
                ink as f32 / tile as f32
            };
            for c in bg {
                out.push((c + (255.0 - c) * white).round() as u8);
            }
            out.push((alpha * 255.0).round() as u8);
        }
    }
    out
}

/// Black at rest and paused, for a template image that macOS tints to suit a light or dark menu bar.
pub fn menu_bar_rgba(mark: Mark, size: u32) -> Vec<u8> {
    const N: u32 = 4;
    let ink = match mark {
        Mark::Recording => [255, 59, 48],
        Mark::Idle | Mark::Paused => [0, 0, 0],
    };
    let hit = |x: f32, y: f32| {
        let d = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
        match mark {
            Mark::Idle => (0.29..=0.39).contains(&d) || d <= 0.15,
            Mark::Recording => d <= 0.27,
            Mark::Paused => {
                (0.3..=0.43).contains(&x) && (0.25..=0.75).contains(&y)
                    || (0.57..=0.7).contains(&x) && (0.25..=0.75).contains(&y)
            }
        }
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let mut on = 0u32;
            for sy in 0..N {
                for sx in 0..N {
                    let x = (px as f32 + (sx as f32 + 0.5) / N as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / N as f32) / size as f32;
                    on += u32::from(hit(x, y));
                }
            }
            out.extend_from_slice(&ink);
            out.push((on as f32 / (N * N) as f32 * 255.0).round() as u8);
        }
    }
    out
}

pub fn png(mark: Mark, size: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    if let Some(img) = image::RgbaImage::from_raw(size, size, rgba(mark, size)) {
        let _ = img.write_to(&mut bytes, image::ImageFormat::Png);
    }
    bytes.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_opaque_inside_and_clear_at_the_corners() {
        for mark in [Mark::Idle, Mark::Recording, Mark::Paused] {
            let px = rgba(mark, 32);
            assert_eq!(px.len(), 32 * 32 * 4);
            assert_eq!(px[3], 0, "corner is transparent");
            let centre = ((16 * 32 + 16) * 4) as usize;
            assert_eq!(px[centre + 3], 255);
        }
        let rec = rgba(Mark::Recording, 32);
        let centre = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(
            &rec[centre..centre + 3],
            &[255, 255, 255],
            "record dot is white"
        );
        assert!(!png(Mark::Idle, 64).is_empty());
        let glyph = menu_bar_rgba(Mark::Idle, 36);
        assert_eq!(glyph[3], 0, "menu-bar glyph has no tile");
        assert_eq!(
            glyph[((18 * 36 + 18) * 4 + 3) as usize],
            255,
            "record dot at the centre"
        );
    }
}
