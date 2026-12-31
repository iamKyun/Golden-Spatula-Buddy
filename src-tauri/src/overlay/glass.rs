//! The coach uses a blurred sample from the existing game read. The HUD
//! never captures a desktop, stores a full frame or runs a redraw timer.
use crate::capture::Pixels;
use std::sync::Arc;
use tiny_skia::Pixmap;

const COLS: usize = 57;
pub(crate) const WIDTH: f32 = 456.;
pub(crate) const HEIGHT: f32 = 120.;
pub(crate) const HANDLE_X: f32 = 39.;
const MID_X: f32 = WIDTH / 2.;
pub(super) const MID_Y: f32 = HEIGHT / 2.;
const PAD_Y: f32 = 8.;

pub(super) fn scale(width: i32, font: i32) -> f32 {
    (font as f32 / 25.)
        .min(width as f32 * 0.217 / WIDTH)
        .max(0.54)
}

// Only the coach uses this multiplier. The board and five shop slots keep
// their game coordinates even while the coach is being resized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Zoom(u8);

impl Default for Zoom {
    fn default() -> Self {
        Self(100)
    }
}

impl Zoom {
    pub(super) fn percent(value: u64) -> Self {
        Self(value.clamp(50, 150) as u8)
    }

    pub(super) fn scale(self, width: i32, font: i32) -> f32 {
        scale(width, font) * (self.0 as f32 / 100.)
    }
}

// Keep the shadow and transparent rounded corners out of the hover area.
fn distance(x: f32, y: f32, mid_y: f32) -> f32 {
    let radius = (mid_y - PAD_Y - 3.).min(25.);
    let dx = (x - MID_X).abs() - (MID_X - 6. - radius);
    let dy = (y - mid_y).abs() - (mid_y - PAD_Y - radius);
    dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - radius
}

pub(super) fn contains(x: i32, y: i32, u: f32, panel_height: f32) -> bool {
    distance(
        (x as f32 + 0.5) / u,
        (y as f32 + 0.5) / u,
        panel_height / 2.,
    ) <= 0.
}

// Persist fractions of the space the compact panel can travel. Both modes
// use this rectangle so expanding at an edge never displaces the handle.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Position {
    x: u16,
    y: u16,
}

fn travel(width: i32, height: i32, zoom: Zoom) -> (i32, i32, f32) {
    let font = (height / 63).clamp(13, 32);
    let u = zoom.scale(width, font);
    let w = (WIDTH * u).round() as i32;
    let h = (HEIGHT * u).round() as i32;
    ((width - w).max(0), (height - h).max(0), u)
}

impl Position {
    pub(super) fn from_handle(width: i32, height: i32, x: i32, y: i32, zoom: Zoom) -> Self {
        let (dx, dy, u) = travel(width, height, zoom);
        let fraction = |n: i32, range: i32| {
            (n.clamp(0, range) as f64 * u16::MAX as f64 / range.max(1) as f64).round() as u16
        };
        let w = width - dx;
        Self {
            x: fraction(x - (HANDLE_X * w as f32 / WIDTH).round() as i32, dx),
            y: fraction(y - (HEIGHT * u).round() as i32 / 2, dy),
        }
    }
}

fn geometry(width: i32, height: i32, position: Option<Position>, zoom: Zoom) -> (i32, i32, f32) {
    let (dx, dy, u) = travel(width, height, zoom);
    if let Some(p) = position {
        let offset =
            |n: u16, range: i32| (n as f64 * range as f64 / u16::MAX as f64).round() as i32;
        return (offset(p.x, dx), offset(p.y, dy), u);
    }
    // The shop layout is a per-frame observation. Its rail and wallet can
    // disappear in combat or behind a menu without moving the game window.
    let h = height - dy;
    (
        (width * 1648 / 2560).min(dx),
        (height * 29 / 1440).max(height * 52 / 1000 - h / 2).min(dy),
        u,
    )
}

// Both the painted glass and its blurred background use the same footprint.
// Keep the two action rows in place and unfold towards the available space.
pub(super) fn placement(
    width: i32,
    height: i32,
    position: Option<Position>,
    panel_height: f32,
    zoom: Zoom,
) -> (i32, i32, f32, bool) {
    let (left, top, u) = geometry(width, height, position, zoom);
    let full = (panel_height * u).round() as i32;
    let above = panel_height > HEIGHT && top + full > height;
    let y = if above {
        top + (HEIGHT * u).round() as i32 - full
    } else {
        top
    };
    (left, y.clamp(0, (height - full).max(0)), u, above)
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Frost {
    pub(super) height: f32,
    pub(super) zoom: Zoom,
    pixels: Arc<image::RgbImage>,
    pub(super) position: Option<Position>,
}

impl Frost {
    #[cfg(any(test, feature = "smoke"))]
    pub(super) fn from_image(img: &image::RgbaImage) -> Self {
        let width = img.width() as usize;
        Self::sample(
            &Pixels {
                width,
                height: img.height() as usize,
                data: img.as_raw(),
                stride: width * 4,
                bgra: false,
            },
            None,
            HEIGHT,
            Zoom::default(),
        )
    }
    pub(super) fn sample(
        src: &Pixels,
        position: Option<Position>,
        height: f32,
        zoom: Zoom,
    ) -> Self {
        let (left, top, u, _) =
            placement(src.width as i32, src.height as i32, position, height, zoom);
        let rows = (height / 8.).round() as u32;
        let color = image::RgbImage::from_fn(COLS as u32, rows, |i, j| {
            let mut rgb = [0u16; 3];
            for dy in [0.25, 0.75] {
                let y = (top as f32 + (j as f32 + dy) * height * u / rows as f32) as usize;
                for dx in [0.25, 0.75] {
                    let x = (left as f32 + (i as f32 + dx) * WIDTH * u / COLS as f32) as usize;
                    let offset = y.min(src.height - 1) * src.stride + 4 * x.min(src.width - 1);
                    let p = &src.data[offset..offset + 3];
                    for k in 0..3 {
                        rgb[k] += p[if src.bgra { 2 - k } else { k }] as u16;
                    }
                }
            }
            image::Rgb(rgb.map(|n| (n / 4) as u8))
        });
        Self {
            pixels: Arc::new(image::imageops::blur(&color, 1.4)),
            position,
            height,
            zoom,
        }
    }

    // Bend the view inwards along the rim; the centre stays undistorted.
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let x = (x * COLS as f32 / WIDTH - 0.5).clamp(0., (COLS - 1) as f32);
        let rows = self.pixels.height() as f32;
        let y = (y * rows / self.height - 0.5).clamp(0., rows - 1.);
        let color = image::imageops::interpolate_bilinear(&*self.pixels, x, y)
            .unwrap_or(image::Rgb([47; 3]));
        let gray = color.0.iter().map(|n| *n as f32).sum::<f32>() / 3.;
        color.0.map(|n| (gray * 0.45 + n as f32 * 0.55).min(202.))
    }
}

pub(super) fn plate(u: f32, frost: Option<&Frost>, height: f32, focused: bool) -> Option<Pixmap> {
    let mid_y = height / 2.;
    let (w, h) = ((WIDTH * u).round() as u32, (height * u).round() as u32);
    let mut pix = Pixmap::new(w, h)?;
    for (i, px) in pix.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i as u32 % w) as f32 / u + 0.5 / u;
        let y = (i as u32 / w) as f32 / u + 0.5 / u;
        let depth = -distance(x, y, mid_y);
        let coverage = (depth * u + 0.5).clamp(0., 1.);
        let shadow = (1. - distance(x, y - 3., mid_y).max(0.) / 8.)
            .max(0.)
            .powi(2)
            * 0.48;
        if coverage == 0. {
            px[3] = (shadow * 255.) as u8;
            continue;
        }
        let rim = (1.55 - depth * u).clamp(0., 1.);
        let bend = (1. - depth / 9.).clamp(0., 1.).powi(2);
        let shoulder = ((x - MID_X).abs() / (MID_X - 3.)).powi(6);
        let glint = (0.5 + (x - MID_X) * (y - mid_y) / (MID_X * mid_y * 1.4)).clamp(0., 1.);
        let reflection = (rim * (0.36 + 0.31 * glint + 0.21 * shoulder)
            + bend * (0.045 + shoulder * 0.27))
            .min(0.95);
        let scene = frost.map_or([47.; 3], |f| {
            f.at(
                x - (x - MID_X) * bend * shoulder * 0.1,
                y - (y - mid_y) * bend * 0.52,
            )
        });
        let shine = (1. - (y - PAD_Y) / (height - 2. * PAD_Y)).clamp(0., 1.);
        // Only the bevel and left margin transmit the game. Behind every
        // line of text the surface stays opaque even on a white battle flash.
        let margin = ((49. - x) / 16.).clamp(0., 1.);
        let edge = (1. - depth / 10.).clamp(0., 1.);
        let mist = edge.max(margin * 0.6);
        let a = coverage * if focused { 1. } else { 1. - 0.35 * mist };
        let light = 5. * shine + 1.5 * (1. - shine).powi(5);
        for k in 0..3 {
            let base = [33., 26., 21.][k] + light + scene[2 - k] * (0.055 + 0.27 * mist);
            px[k] = ((base * (1. - reflection) + 243. * reflection) * a).round() as u8;
        }
        px[3] = ((a + shadow * (1. - coverage)) * 255.).round() as u8;
    }
    Some(pix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rim_and_handle_show_the_game_even_during_a_flash() {
        for height in [HEIGHT, 370.] {
            for value in [0, 255] {
                let sample = Frost {
                    pixels: Arc::new(image::RgbImage::from_pixel(
                        COLS as u32,
                        (height / 8.).round() as u32,
                        image::Rgb([value; 3]),
                    )),
                    position: None,
                    height,
                    zoom: Zoom::default(),
                };
                for focus in [false, true] {
                    let frame = plate(1., Some(&sample), height, focus).unwrap();
                    let rail = frame.pixel(22, 60).unwrap().alpha();
                    assert!(if focus {
                        rail == 255
                    } else {
                        (1..255).contains(&rail)
                    });
                    for y in (22..frame.height() - 21).step_by(7) {
                        for x in (53..430).step_by(11) {
                            let p = frame.pixel(x, y).unwrap();
                            assert_eq!(p.alpha(), 255, "{x} {y}");
                            assert!(p.red().max(p.green()).max(p.blue()) <= 60);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn sample_is_local_to_the_hud_and_blurs_game_pixels() {
        let mut img = image::RgbaImage::from_pixel(1280, 720, image::Rgba([15, 15, 15, 255]));
        let dark = Frost::from_image(&img);
        let (left, top, u) = geometry(1280, 720, None, Zoom::default());
        for y in 0..720 {
            for x in 0..left as u32 {
                img.put_pixel(x, y, image::Rgba([247, 90, 25, 255]));
            }
        }
        assert_eq!(dark, Frost::from_image(&img));
        for y in top..top + (HEIGHT * u).ceil() as i32 {
            for x in left..left + (WIDTH * u / 2.).ceil() as i32 {
                img.put_pixel(x as u32, y as u32, image::Rgba([255, 186, 118, 255]));
            }
        }
        let sample = Frost::from_image(&img);
        let middle = sample.at(WIDTH / 2., HEIGHT / 2.);
        assert!(middle[0] > middle[2] && middle[0] > 50. && middle[0] < 200.);
        let frame = plate(u, Some(&sample), HEIGHT, false).unwrap();
        let black = plate(u, Some(&dark), HEIGHT, false).unwrap();
        let at = |p: &Pixmap, x: f32, y: f32| p.pixel((x * u) as u32, (y * u) as u32).unwrap();
        assert_eq!(at(&frame, 0., 0.).alpha(), 0);
        assert!(at(&frame, 90., 55.).red() > at(&black, 90., 55.).red());
        assert_eq!(at(&frame, 350., 55.), at(&black, 350., 55.));
        // Windows capture has BGRA order. Test preview images are RGBA.
        for px in img.pixels_mut() {
            px.0.swap(0, 2);
        }
        let native = Frost::sample(
            &Pixels {
                data: img.as_raw(),
                width: 1280,
                height: 720,
                stride: 1280 * 4,
                bgra: true,
            },
            None,
            HEIGHT,
            Zoom::default(),
        );
        assert_eq!(sample, native);
    }
}
