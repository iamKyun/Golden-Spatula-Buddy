//! PC health-bar crests at reduced resolution. Coordinates refer to the
//! 2560×1440 HUD. Positive x is to the left of the first green column.
use super::{rgb, Pixels};

#[derive(Clone, Copy)]
struct Crest<'a> {
    pixels: &'a Pixels<'a>,
    x: i32,
    y: i32,
}

impl Crest<'_> {
    #[inline]
    fn sample(self, x: i32, y: i32) -> [u8; 3] {
        let scale = |n: i32| (n * self.pixels.width as i32 + 1280).div_euclid(2560);
        rgb(
            self.pixels,
            (self.x - scale(x)) as usize,
            (self.y + scale(y)) as usize,
        )
    }

    fn light(self, x: i32, y: i32) -> i32 {
        let [r, g, b] = self.sample(x, y).map(i32::from);
        (r + g + b) / 3
    }

    fn warmth(self, x: i32, y: i32) -> i32 {
        let [r, _, b] = self.sample(x, y);
        i32::from(r) - i32::from(b)
    }

    fn intensity(self, points: &[(i32, i32)]) -> i32 {
        points.iter().map(|&(x, y)| self.light(x, y)).sum::<i32>() / points.len() as i32
    }

    fn tint(self, points: &[(i32, i32)]) -> i32 {
        points
            .iter()
            .map(|&(x, y)| self.warmth(x, y))
            .sum::<i32>()
            .div_euclid(points.len() as i32)
    }

    fn outline(self, crest: &[(i32, i32)], shadow: &[(i32, i32)]) -> bool {
        let ink = self.intensity(crest);
        let dark = self.intensity(shadow);
        ink >= 110 && dark < 68 && ink - dark > 65
    }

    // Orange combat text can cover the lower half of a silver diamond,
    // including the metal strip. Check the original anchor before looking
    // for a neighbouring shape. A colour change alone never grants a star.
    fn obscured_bronze(self) -> bool {
        let upper = &[(5, 0), (5, -1), (10, 0), (11, 0), (13, -1)];
        let lower = &[(5, 5), (7, 6), (9, 6), (12, 6)];
        self.tint(upper) < -5 && self.intensity(upper) > 96 && self.tint(lower) > 45
    }

    // The dark notch and both corners distinguish a small bronze arrow
    // from the inner half of a larger gold chevron.
    fn bronze(self) -> bool {
        let tip = &[(12, 4), (11, 3), (12, 5), (9, 0), (9, 8)];
        let cut = &[(16, 4), (13, 0), (13, 7), (6, -3), (5, 10), (7, 4), (7, 3)];
        self.light(7, 4) < 62
            && self.light(16, 4) < 76
            && self.light(12, 4) > 100
            && self.outline(tip, cut)
            && self.tint(tip) > 27
            && self.light(13, 0) < 82
            && self.light(13, 7) < 82
            && self.light(5, 10) < 85
            && self.light(6, -3) < 71
            && self.warmth(5, 4) > 10
            && self.light(12, 5) > 79
            && self.light(11, 3) > 83
    }

    // At 720p the divider can be just one blended pixel wide. Read the
    // entire arrow, the central notch and both dark sides independently.
    fn small_arrow(self) -> bool {
        let tip = &[(12, 4), (12, 3), (11, 5), (10, 2), (10, 6)];
        let metal = &[(5, 2), (5, 4), (5, 6)];
        let notch = self.intensity(&[(7, 3), (7, 5)]);
        let edge = self.intensity(&[(16, 3), (16, 5), (13, 0), (13, 7)]);
        let ink = self.intensity(tip);
        notch < 73
            && edge < 74
            && ink >= 95
            && ink - notch > 36
            && ink - edge > 42
            && self.tint(tip) > 25
            && self.intensity(metal) > 72.max(notch + 19)
            && self.tint(metal) > 9
            && self.intensity(&[(6, -3), (8, -3), (6, 11), (8, 11)]) < 65
    }

    // A weak double chevron is enough to veto bronze, never to grant gold.
    fn possible_double(self) -> bool {
        let outer = &[(18, -3), (20, -1), (22, 1), (24, 3), (24, 4)];
        let inner = &[(10, -3), (12, -1), (14, 1), (16, 3), (16, 4)];
        let left = self.intensity(outer);
        let right = self.intensity(inner);
        left.min(right) > 85
            && self.tint(outer) > 25
            && self.tint(inner) > 24
            && left - self.intensity(&[(22, -3), (24, -1), (26, 1), (28, 3), (28, 4)]) > 20
            && left.min(right) - self.intensity(&[(14, -3), (16, -1), (18, 1), (20, 3), (20, 4)])
                > 17
    }

    fn silver(self) -> bool {
        let diamond = &[(22, 4), (10, 4), (16, -2), (16, 10), (20, 1), (13, 1)];
        let core = &[(17, 4), (16, 4), (15, 4), (16, 3), (16, 5)];
        self.light(16, 4) < 52
            && self.light(16, 3) < 67
            && self.light(16, 5) < 67
            && self.outline(diamond, core)
            && self.tint(diamond) < -10
            && self.light(16, -2) > 88
            && self.light(22, 4) > 78
            && self.light(10, 4) > 78
            && self.light(13, 1) > 98
            && self.light(20, 1) > 93
            && self.light(25, 4) < 90
            && self.warmth(22, 4) < 7
            && self.warmth(10, 4) < 7
            && self.light(3, 10) < 96
    }

    // Look for a blue rim around the dark diamond. If the strip lost
    // saturation, require stronger evidence on the rim itself.
    fn diamond(self, strong_strip: bool) -> bool {
        let rim = &[
            (21, 3),
            (21, 5),
            (15, 0),
            (17, 0),
            (15, 8),
            (17, 8),
            (10, 3),
            (10, 5),
        ];
        let bright = self.intensity(rim);
        let center = self.intensity(&[(16, 3), (16, 4), (16, 5), (17, 4), (15, 4)]);
        if strong_strip {
            // Scaling can blend the green bar into a bronze arrow. Even
            // a strong blue strip still needs a hollow, cool-coloured rim.
            return center < 48
                && bright > 92
                && bright - center > 54
                && self.tint(rim) < 0
                && self.light(21, 4) > 60
                && self.light(10, 4) > 60;
        }
        bright > 103
            && self.tint(rim) < -10
            && center < 49
            && bright - center > 68
            && self.light(21, 4) > 83
            && self.light(10, 4) > 71
            && self.light(25, 4) < 93
    }

    fn gold(self) -> bool {
        let outer = &[(24, 4), (21, 0), (18, -3)];
        let inner = &[(16, 4), (13, 0), (10, -3)];
        self.outline(outer, &[(28, 4), (25, 0), (22, -3)])
            && self.outline(inner, &[(20, 4), (17, 0), (14, -3)])
            && self.tint(outer) > 50
            && self.tint(inner) > 50
            && self.intensity(&[(8, -4), (4, -4), (1, -4)]) >= 98
            && self.intensity(&[(8, 13), (4, 13), (1, 13)]) >= 56
    }
}

fn agreed(votes: [usize; 3]) -> Option<u8> {
    let total = votes.iter().sum::<usize>();
    if total < 2 {
        return None;
    }
    votes.iter().position(|&n| n == total).map(|i| i as u8 + 1)
}

// Only after normal verification abstained and the complete bar passed
// the tighter no-strip checks. Never reinterpret conflicting strip votes.
pub(super) fn faint_bronze(b: &Pixels, x: usize, y: usize, votes: [usize; 3]) -> bool {
    if !matches!((b.width, b.height), (1280, 720) | (1920, 1080)) || votes[1] + votes[2] != 0 {
        return false;
    }
    let at = |dx: i32, dy: i32| Crest {
        pixels: b,
        x: x as i32 + dx,
        y: y as i32 + dy,
    };
    !at(0, 0).obscured_bronze()
        && (-2..=2).any(|dy| (-1..=1).any(|dx| at(dx, dy).small_arrow()))
        && !(-2..=2).any(|dy| (-2..=2).any(|dx| at(dx, dy).possible_double()))
}

// Called only after the desktop bar passes the width, fill and border checks.
// Never move a bar to fit a crest. In particular, a yellow strip alone can't
// establish a three-star unit at these two resolutions.
pub(super) fn verified(b: &Pixels, x: usize, y: usize, votes: [usize; 3], strip: Option<u8>) -> u8 {
    if !matches!((b.width, b.height), (1280, 720) | (1920, 1080)) {
        return strip.unwrap_or(0);
    }
    let supported = strip.or_else(|| agreed(votes));
    // A weak strip can support only the small blue diamond. A bronze
    // or gold vote in the original sample rules that fallback out.
    let expected = match supported {
        Some(star) => star,
        None if votes[0] == 0 && votes[2] == 0 => 2,
        None => return 0,
    };
    let anchor = Crest {
        pixels: b,
        x: x as i32,
        y: y as i32,
    };
    if expected == 1 && anchor.obscured_bronze() {
        return 0;
    }
    let metal = &[(5, 2), (5, 4), (5, 6)];
    let mut matched = false;
    for dy in [0, -1, 1, -2, 2] {
        for dx in [0, -1, 1] {
            let at = Crest {
                pixels: b,
                x: x as i32 + dx,
                y: y as i32 + dy,
            };
            let brightness = at.intensity(metal);
            let tint = at.tint(metal);
            // Require a blue edge AND a hollow diamond close to the anchor.
            // Keep checking neighbouring offsets for conflicting shapes.
            if supported.is_none()
                && dy.abs() <= 1
                && brightness > 92
                && tint < -7
                && at.diamond(false)
            {
                matched = true;
            }
            let shapes = [
                brightness > 90 && tint > 12 && at.bronze(),
                supported.is_some() && brightness > 110 && tint < -10 && at.silver(),
                at.gold(),
            ];
            for (i, hit) in shapes.into_iter().enumerate() {
                if hit {
                    if i as u8 + 1 != expected {
                        return 0;
                    }
                    matched = true;
                }
            }
        }
    }
    if matched {
        return expected;
    }
    // Even a strong blue strip needs the hollow diamond. The leading
    // green column can be inset by two pixels on either axis.
    match strip {
        Some(1) => 1,
        Some(2) => {
            let confirmed = (-2..=2).any(|dy| {
                (-2..=2).any(|dx| {
                    Crest {
                        pixels: b,
                        x: x as i32 + dx,
                        y: y as i32 + dy,
                    }
                    .diamond(true)
                })
            });
            if confirmed {
                2
            } else {
                0
            }
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Draw just the HUD strokes. No replay image or model required.
    fn check(width: usize, shape: u8, votes: [usize; 3], strip: Option<u8>, offset: i32) -> u8 {
        let mut frame = vec![0u8; width * 40 * 4];
        let scale = |v: i32| (v * width as i32 + 1280).div_euclid(2560);
        let mut paint = |points: &[(i32, i32)], value: [u8; 3]| {
            for &(dx, dy) in points {
                let col = (120 - scale(dx)) as usize;
                let row = (16 + scale(dy) + offset) as usize;
                let at = 4 * (row * width + col);
                frame[at..at + 3].copy_from_slice(&value);
            }
        };
        let metal = [(5, 2), (5, 4), (5, 6)];
        match shape {
            1 => {
                let copper = [190, 140, 90];
                paint(&metal, copper);
                paint(&[(12, 4), (11, 3), (12, 5), (9, 0), (9, 8)], copper);
            }
            2 => {
                let silver = [151, 207, 229];
                paint(&metal, silver);
                paint(
                    &[(22, 4), (10, 4), (16, -2), (16, 10), (20, 1), (13, 1)],
                    silver,
                );
            }
            3 => {
                let gold = [238, 185, 70];
                paint(&metal, gold);
                for top in [true, false] {
                    let y = if top { -4 } else { 13 };
                    paint(&[(8, y), (4, y), (1, y)], gold);
                }
                paint(
                    &[(24, 4), (21, 0), (18, -3), (16, 4), (13, 0), (10, -3)],
                    gold,
                );
            }
            4..=8 => {
                let blue = [140, 180, 193];
                let rim = match shape {
                    5 => [160; 3],
                    6 => [203, 140, 110],
                    _ => blue,
                };
                if shape != 7 {
                    paint(&metal, blue);
                }
                paint(
                    &[
                        (21, 3),
                        (21, 4),
                        (21, 5),
                        (15, 0),
                        (17, 0),
                        (15, 8),
                        (17, 8),
                        (10, 3),
                        (10, 4),
                        (10, 5),
                    ],
                    rim,
                );
                if shape == 8 {
                    paint(&[(16, 3), (16, 4), (16, 5), (17, 4), (15, 4)], blue);
                }
            }
            9 => {
                paint(&metal, [218, 112, 62]);
                paint(
                    &[(5, 0), (5, -1), (10, 0), (11, 0), (13, -1)],
                    [147, 177, 196],
                );
                paint(&[(5, 5), (7, 6), (9, 6), (12, 6)], [224, 120, 63]);
            }
            10..=14 => {
                let bronze = [172, 142, 110];
                let tip = &[(12, 4), (12, 3), (11, 5), (10, 2), (10, 6)];
                paint(tip, if shape == 11 { [135; 3] } else { bronze });
                if shape != 12 {
                    paint(&metal, bronze);
                }
                if shape == 13 {
                    paint(&[(7, 3), (7, 5)], bronze);
                }
                if shape == 14 {
                    for x in [18, 10] {
                        paint(
                            &[(x, -3), (x + 2, -1), (x + 4, 1), (x + 6, 3), (x + 6, 4)],
                            [210, 170, 84],
                        );
                    }
                }
            }
            _ => paint(&metal, [238, 185, 70]),
        }
        let src = Pixels {
            data: &frame,
            width,
            height: width * 9 / 16,
            stride: 4 * width,
            bgra: false,
        };
        if shape >= 10 {
            return u8::from(faint_bronze(&src, 120, 16, votes));
        }
        verified(&src, 120, 16, votes, strip)
    }

    #[test]
    fn faint_bronze_needs_a_warm_notched_arrow_without_a_second_chevron() {
        for width in [1280, 1920] {
            assert_eq!(check(width, 10, [0; 3], None, 0), 1);
            assert_eq!(check(width, 10, [1, 0, 0], None, 1), 1);
            assert_eq!(check(width, 10, [0, 1, 0], None, 0), 0);
            assert_eq!(check(width, 10, [1, 0, 1], None, 0), 0);
            assert_eq!(check(width, 10, [0; 3], None, 7), 0);
            for shape in 11..=14 {
                assert_eq!(check(width, shape, [0; 3], None, 0), 0, "{width} {shape}");
            }
        }
        for width in [1600, 2560, 3840] {
            assert_eq!(check(width, 10, [0; 3], None, 0), 0);
        }
    }

    #[test]
    fn orange_damage_cannot_demote_an_obscured_silver_diamond() {
        for width in [1280, 1920] {
            assert_eq!(check(width, 9, [4, 0, 1], Some(1), 0), 0);
            assert_eq!(check(width, 9, [4, 0, 0], Some(1), 0), 0);
            assert_eq!(check(width, 1, [4, 0, 1], Some(1), 0), 1);
        }
    }

    #[test]
    fn blue_diamond_needs_both_strokes_and_no_conflicting_metal() {
        for width in [1280, 1920] {
            assert_eq!(check(width, 4, [0; 3], None, 0), 2);
            assert_eq!(check(width, 4, [0, 1, 0], None, -1), 2);
            assert_eq!(check(width, 4, [0; 3], None, 6), 0);
            assert_eq!(check(width, 4, [1, 1, 0], None, 0), 0);
            assert_eq!(check(width, 4, [0, 0, 1], None, 0), 0);
            for shape in 5..=8 {
                assert_eq!(check(width, shape, [0; 3], None, 0), 0);
            }
        }
        for width in [1600, 2560, 3840] {
            assert_eq!(check(width, 4, [0, 1, 0], None, 0), 0);
        }
    }

    #[test]
    fn green_bar_bleed_cannot_promote_a_bronze_arrow() {
        for width in [1280, 1920] {
            let from_bar = |shape| check(width, shape, [0, 4, 0], Some(2), 0);
            for shape in [0, 1, 5, 6, 8] {
                assert_eq!(from_bar(shape), 0);
            }
            assert_eq!(from_bar(4), 2);
            assert_eq!(check(width, 4, [0, 4, 0], Some(2), 9), 0);
        }
        assert_eq!(check(2560, 0, [0, 6, 0], Some(2), 0), 2);
    }

    #[test]
    fn reduced_pc_stars_check_shape_and_colour_together() {
        for width in [1280, 1920] {
            assert_eq!(check(width, 0, [0, 0, 4], Some(3), 0), 0);
            assert_eq!(check(width, 1, [0, 0, 4], Some(3), 0), 0);
            assert_eq!(check(width, 3, [4, 0, 0], Some(1), 0), 0);
            assert_eq!(check(width, 2, [0, 1, 0], None, 0), 0);
            assert_eq!(check(width, 2, [0; 3], None, 0), 0);
            assert_eq!(check(width, 2, [1, 2, 0], None, 0), 0);
            for star in 1..=3 {
                let mut votes = [0; 3];
                votes[star as usize - 1] = 2;
                assert_eq!(check(width, star, votes, None, 1), star);
                assert_eq!(check(width, star, votes, Some(star), -1), star);
                assert_eq!(check(width, star, votes, None, 10), 0);
            }
        }
        // No resampling on the 2K reference or unmeasured sizes.
        for width in [1600, 2560, 3840] {
            assert_eq!(check(width, 0, [0, 0, 5], Some(3), 0), 3);
            assert_eq!(check(width, 1, [2, 0, 0], None, 0), 0);
        }
    }
}
