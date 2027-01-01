//! Locate the five slots in a PC shop without capturing another frame.
//! Only the narrow ink-colored rail and regularly spaced gutters count.
use super::super::readouts::rgb;
use crate::capture::Pixels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rail {
    pub top: i32,
    pub edge: u16,           // normalized for the full and cropped readers
    pub centers: [usize; 5], // thousandths of the actual client width
}

impl Rail {
    pub(super) fn grid(self) -> (usize, usize) {
        let pitch = (self.centers[4] - self.centers[0] + 2) / 4;
        (self.centers[2] - pitch * 5 / 2, pitch)
    }

    pub(crate) fn line(self, delta: i32, band: bool) -> u16 {
        let y = self.edge as i32 + delta;
        if band {
            ((y - 730) * 1000 / 270).clamp(0, 1000) as u16
        } else {
            y.clamp(0, 1000) as u16
        }
    }

    pub(super) fn name_band(self, band: bool) -> (u16, u16) {
        let card = 1000 - self.edge as i32;
        (
            self.line(card * 747 / 1000, band),
            self.line(card * 890 / 1000, band),
        )
    }

    // Only the PC empty-card placeholder has both this dark surround and a
    // faint helmet with two cut-outs. A covered name or a solid panel fails.
    pub(super) fn vacant(self, b: &Pixels, slot: usize, band: bool) -> bool {
        let center = self.centers[slot];
        let top = b.height * self.line(0, band) as usize / 1000;
        if b.width < 640 || b.height - top < 58 || !(60..=940).contains(&center) {
            return false;
        }
        let point = |dx: i32, percent| {
            let x = b.width * (center as i32 + dx) as usize / 1000;
            let y = top + (b.height - top) * percent / 100;
            (x, y)
        };
        for dx in [-39, -25, 25, 39] {
            for y in [12, 29, 48, 65, 83] {
                let (u, v) = point(dx, y);
                if !ink(b, u, v) || !(15..=31).contains(&b.gray(u, v)) {
                    return false;
                }
            }
        }
        let sample = |dx, y| {
            let (u, v) = point(dx, y);
            b.gray(u, v)
        };
        let dark = [sample(-6, 47), sample(6, 47), sample(0, 78)];
        let light = [
            sample(-7, 35),
            sample(0, 35),
            sample(7, 35),
            sample(-11, 55),
            sample(11, 55),
        ];
        dark.into_iter().all(|v| (15..=30).contains(&v))
            && light.into_iter().all(|v| (31..=53).contains(&v))
            && light.into_iter().min().unwrap() >= dark.into_iter().max().unwrap() + 8
    }
}

fn ink(b: &Pixels, x: usize, y: usize) -> bool {
    let [r, g, blue] = rgb(b, x, y);
    (10..=47).contains(&r)
        && (14..=49).contains(&g)
        && (21..=60).contains(&blue)
        && (1..=31).contains(&blue.saturating_sub(r))
}

// A bought-out card can merge both gutters into one dark rectangle after
// resampling. Only accept an actual edge of a full, card-width run.
fn empty_edge(w: usize, expected: usize, dark: impl Fn(usize) -> bool) -> Option<usize> {
    let radius = w * 28 / 1000;
    let a = expected - radius;
    let z = expected + radius;
    let (left, right, near) = match (dark(a), dark(z)) {
        (true, false) => {
            let left = (a - w / 8..a).rev().find(|&u| !dark(u))? + 1;
            let right = (a..z).find(|&u| !dark(u))?;
            (left, right, right)
        }
        (false, true) => {
            let left = (a..z).rev().find(|&u| !dark(u))? + 1;
            let right = (z..z + w / 8).find(|&u| !dark(u))?;
            (left, right, left)
        }
        _ => return None,
    };
    (w * 94..=w * 121)
        .contains(&((right - left) * 1000))
        .then_some(near)
}

pub(crate) fn locate(b: &Pixels) -> Option<Rail> {
    let (w, h) = (b.width, b.height);
    if w < 640 || h < 360 {
        return None;
    }
    // Look for a continuous strip of empty background ending at the card frames.
    let mut run = 0;
    let mut top = None;
    for y in h * 81 / 100..h * 89 / 100 {
        let dark = (0..32)
            .filter(|n| ink(b, w * (321 + 15 * n) / 1000, y))
            .count();
        if dark >= 27 {
            run += 1;
        } else if dark < 20 {
            if ((h / 240).max(2)..=h / 40).contains(&run) {
                top = Some(y);
                break;
            }
            run = 0;
        }
    }
    let top = top?;
    // Validate all four separators. Reject panels and incomplete rows instead
    // of estimating a pitch from one or two cards.
    let mut gaps = [0i32; 4];
    let hits = |u| (1..=12).filter(|j| ink(b, u, top + j * h / 123)).count();
    for (slot, x) in gaps.iter_mut().enumerate() {
        let expected = w * (396 + 106 * slot) / 1000;
        let radius = w * 28 / 1000;
        let gutter = |threshold| {
            let mut start = None;
            let mut best = (0, 0);
            for u in expected - radius..=expected + radius {
                if hits(u) >= threshold {
                    start.get_or_insert(u);
                } else if let Some(a) = start.take() {
                    if u - a > best.1 && u - a <= w / 105 {
                        best = (a, u - a);
                    }
                }
            }
            (best.1 >= (w / 1600).max(1)).then_some(best.0 + best.1 / 2)
        };
        // At 720p a one-pixel gutter can mix with a bright gold card frame.
        *x = gutter(9)
            .or_else(|| empty_edge(w, expected, |u| hits(u) >= 9))
            .or_else(|| if h < 900 { gutter(8) } else { None })? as i32;
    }
    let pitch = (gaps[3] - gaps[0]) as f32 / 3.;
    if !(0.094..=0.121).contains(&(pitch / w as f32))
        || gaps
            .windows(2)
            .any(|g| ((g[1] - g[0]) as f32 - pitch).abs() > 0.035 * pitch)
    {
        return None;
    }
    let mid = gaps.iter().sum::<i32>() as f32 * 0.25;
    let centers = std::array::from_fn(|i| {
        ((mid + (i as f32 - 2.) * pitch) * 1000. / w as f32).round() as usize
    });
    Some(Rail {
        top: top as i32,
        edge: ((top * 1000 + h / 2) / h) as u16,
        centers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_card_requires_two_visible_edges_one_pitch_apart() {
        assert_eq!(
            empty_edge(1280, 642, |x| (524..661).contains(&x)),
            Some(661)
        );
        assert_eq!(
            empty_edge(1280, 506, |x| (524..661).contains(&x)),
            Some(524)
        );
        for range in [524..540, 524..728, 480..580, 480..760] {
            assert_eq!(empty_edge(1280, 506, |x| range.contains(&x)), None);
        }
    }

    #[test]
    fn pc_gaps_require_the_whole_row_and_ignore_background() {
        // Test the PC layout independently of the OCR fixtures, also with WGC
        // channel order and row padding. The blue rail stops at the portrait.
        for (w, h, edge, pitch, offset, bgra) in [
            (1280, 720, 611, 137, 525, false),
            (1366, 768, 652, 146, 560, true),
            (1600, 900, 764, 171, 657, false),
            (2560, 1440, 1244, 271, 1014, true),
            (2560, 1440, 1237, 277, 1053, false),
            (1694, 953, 824, 180, 673, true),
            (1920, 1080, 929, 205, 766, false),
            (3840, 2160, 1833, 410, 1579, true),
        ] {
            let stride = w * 4 + 32;
            let mut bytes = vec![160; stride * h];
            let detect = |bytes: &[u8]| {
                locate(&Pixels {
                    data: bytes,
                    width: w,
                    height: h,
                    stride,
                    bgra,
                })
            };
            assert_eq!(detect(&bytes), None);
            let paint = |bytes: &mut [u8], y: usize, left: usize, right: usize| {
                for x in left..right {
                    let p = y * stride + x * 4;
                    let rgb = if bgra { [36, 29, 24] } else { [24, 29, 36] };
                    bytes[p..p + 3].copy_from_slice(&rgb);
                }
            };
            for y in edge - h / 80..edge {
                paint(&mut bytes, y, w / 4, w * 9 / 10);
            }
            for i in 0..4 {
                assert_eq!(detect(&bytes), None);
                let x = offset + i * pitch;
                for y in edge..h {
                    paint(&mut bytes, y, x - 3, x + 3);
                }
            }
            let rail = detect(&bytes).unwrap();
            assert_eq!(rail.top, edge as i32);
            for (i, u) in rail.centers.into_iter().enumerate() {
                assert!((u * w / 1000).abs_diff(offset + i * pitch - pitch / 2) <= 2);
            }
            // A covered or shifted gutter can't be inferred from its neighbours alone.
            for y in edge..h {
                let x = offset + pitch;
                bytes[y * stride + (x - 4) * 4..y * stride + (x + 4) * 4].fill(160);
                paint(&mut bytes, y, x + 15, x + 20);
            }
            assert_eq!(detect(&bytes), None);
        }
    }
}
