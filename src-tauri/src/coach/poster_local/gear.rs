//! Read only the badges inside one identified board cell. A separate item
//! recommendation elsewhere on the poster is not an equipped item.
use image::{imageops, RgbImage};
use serde_json::Value;
use std::path::Path;

const SIDE: usize = 8;
const N: usize = SIDE * SIDE * 3;
type Tile = [u8; N];

// Below this pitch the equipment row is only 8–16 pixels high. A JPEG can
// smear adjacent color samples enough to obscure otherwise distinct art.
const SMALL: f32 = 80.;

struct Item {
    id: String,
    icon: Tile,
    soft: Tile,
}

impl Item {
    fn new(id: String, icon: Tile) -> Self {
        // A single symmetric low-pass step, without shifting the center.
        let soft = std::array::from_fn(|k| {
            let x = k / 3 % SIDE;
            let y = k / 3 / SIDE;
            let sample = |x: usize, y: usize| u16::from(icon[(y * SIDE + x) * 3 + k % 3]);
            let value = 4 * sample(x, y)
                + sample(x.saturating_sub(1), y)
                + sample((x + 1).min(SIDE - 1), y)
                + sample(x, y.saturating_sub(1))
                + sample(x, (y + 1).min(SIDE - 1));
            ((value + 4) / 8) as u8
        });
        Self { id, icon, soft }
    }
}

pub(super) struct Gear(Vec<Item>);

impl Gear {
    pub fn load(db: &Value, dir: &Path) -> Self {
        let mut bank = Vec::new();
        let Some(set) = db["set"].as_u64().filter(|n| (1..=999).contains(n)) else {
            return Self(bank);
        };
        for item in crate::data::list(&db["items"]) {
            let Some(id) = item["id"].as_str().filter(|s| crate::data::valid_id(s)) else {
                continue;
            };
            let Ok(icon) = image::open(dir.join(format!("{set}-i{id}.png"))) else {
                continue;
            };
            let small = icon
                .resize_exact(SIDE as u32, SIDE as u32, imageops::FilterType::Triangle)
                .to_rgb8();
            if let Ok(tile) = small.into_raw().try_into() {
                bank.push(Item::new(id.to_owned(), tile));
            }
        }
        Self(bank)
    }

    pub fn read(&self, img: &RgbImage, x: f32, y: f32, dx: f32) -> (Vec<String>, u8) {
        if !(dx >= 40.0
            && dx <= img.width() as f32
            && x >= 0.
            && x < img.width() as f32
            && y >= 0.
            && y < img.height() as f32)
        {
            return (vec![], 0);
        }
        let stars = stars(img, x, y, dx);
        if self.0.len() < 2 {
            return (vec![], stars);
        }
        // A centered row may contain one, two or three items. Keep a single
        // layout, and compare identities per slot so duplicates are preserved.
        let read = |k: f32| self.identify(img, x + k * dx * 0.22, y + dx * 0.33, dx);
        let mut items = [-1., 0., 1.]
            .into_iter()
            .filter_map(read)
            .collect::<Vec<_>>();
        if items.is_empty() {
            items.extend([-0.5, 0.5].into_iter().filter_map(read));
        }
        (items, stars)
    }

    fn identify(&self, img: &RgbImage, x: f32, y: f32, dx: f32) -> Option<String> {
        let unit = N as u32;
        let clear = |best: u32, next: u32, spread: u32| {
            best <= 19 * unit && best * 3 < spread * 2 && next > best + 5 * unit
        };
        let (at, best, next) = self.closest(img, x, y, dx, false)?;
        let candidate = &self.0[at];
        // Flat strips of almost uniform color are not evidence for dark art.
        let spread = contrast(&candidate.icon);
        if clear(best, next, spread) {
            return Some(candidate.id.clone());
        }
        // Only retry a close result that already beats the other identities.
        // The blurred catalogue must independently agree on the same item,
        // improve its fit, and pass the original checks including contrast.
        if dx >= SMALL || best > 24 * unit || next < best + 2 * unit || best * 4 > spread * 3 {
            return None;
        }
        let (other, cost, runner) = self.closest(img, x, y, dx, true)?;
        (other == at && cost < best && clear(cost, runner, contrast(&candidate.soft)))
            .then(|| candidate.id.clone())
    }

    fn closest(
        &self,
        img: &RgbImage,
        x: f32,
        y: f32,
        dx: f32,
        soft: bool,
    ) -> Option<(usize, u32, u32)> {
        // Compare the best alignment of *each* ID before checking the runner-up.
        // Otherwise two nearly identical alignments can veto an exact match.
        let mut costs = vec![u32::MAX; self.0.len()];
        let vertical = if dx < SMALL { 3 } else { 2 };
        for size in [0.20, 0.215, 0.23] {
            for j in -vertical..=vertical {
                for i in -2..=2 {
                    let Some(pixels) = tile(
                        img,
                        x + i as f32 * dx * 0.013,
                        y + j as f32 * dx * 0.013,
                        size * dx,
                    ) else {
                        continue;
                    };
                    for (item, best) in self.0.iter().zip(&mut costs) {
                        let reference = if soft { &item.soft } else { &item.icon };
                        let cost = pixels
                            .iter()
                            .zip(reference)
                            .map(|(a, b)| u32::from(a.abs_diff(*b)))
                            .sum::<u32>();
                        *best = (*best).min(cost);
                    }
                }
            }
        }
        let (at, &best) = costs.iter().enumerate().min_by_key(|(_, v)| **v)?;
        costs[at] = u32::MAX;
        if best == u32::MAX {
            return None;
        }
        Some((at, best, *costs.iter().min()?))
    }
}

fn contrast(tile: &Tile) -> u32 {
    let mut mean = [0u32; 3];
    for (k, c) in tile.iter().enumerate() {
        mean[k % 3] += u32::from(*c);
    }
    let mean = mean.map(|n| n / (SIDE * SIDE) as u32);
    tile.iter()
        .enumerate()
        .map(|(k, &v)| u32::from(v).abs_diff(mean[k % 3]))
        .sum()
}

fn tile(img: &RgbImage, x: f32, y: f32, side: f32) -> Option<Tile> {
    // Four subpixel samples per bin keep the tiny low-resolution icons and
    // anti-aliased resized copies comparable to the local catalogue.
    let mut out = [0; N];
    let step = side / SIDE as f32;
    for (k, pixel) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let cx = x - side * 0.5 + (k % SIDE) as f32 * step - 0.5;
        let cy = y - side * 0.5 + (k / SIDE) as f32 * step - 0.5;
        let mut sum = [0u16; 3];
        for u in [0.25, 0.75] {
            for v in [0.25, 0.75] {
                let rgb = imageops::interpolate_bilinear(img, cx + u * step, cy + v * step)?;
                for (n, c) in sum.iter_mut().zip(rgb.0) {
                    *n += u16::from(c);
                }
            }
        }
        pixel.copy_from_slice(&sum.map(|n| ((n + 2) / 4) as u8));
    }
    Some(out)
}

// A charge, portrait highlight or unit name can also be bright. Match the
// actual five-point silhouette, including the dark notches between its tips.
fn star(img: &RgbImage, x: f32, y: f32, dx: f32) -> i32 {
    const WIDTHS: [u8; 13] = [0, 1, 1, 2, 3, 6, 5, 4, 3, 3, 3, 3, 0];
    let mut intersection = 0;
    let mut union = 0;
    let mut notch = 0;
    for (j, w) in WIDTHS.into_iter().enumerate() {
        for i in -7i32..=7 {
            let px = x + i as f32 * dx * 0.01 - 0.5;
            let py = y + (j as f32 - 6.) * dx * 0.01 - 0.5;
            let Some(rgb) = imageops::interpolate_bilinear(img, px, py) else {
                return 0;
            };
            let [r, g, b] = rgb.0;
            let light = r.min(g).min(b);
            // Chroma subsampling can tint white edges of small badges.
            // Keep the neutral-color and dark-notch requirements independent.
            let bright = if dx < SMALL {
                (u16::from(r) + u16::from(g) + u16::from(b)) / 3 > 170
            } else {
                light > 170
            };
            let white = bright && r.max(g).max(b) - light < 48;
            if j >= 11 {
                notch += i32::from(light)
                    * match i {
                        -3 | 3 => 1,
                        0 => -2,
                        _ => 0,
                    };
            }
            let expected = w > 0 && i.unsigned_abs() <= u32::from(w) && !(j == 11 && i.abs() < 2);
            intersection += i32::from(white && expected);
            union += i32::from(white || expected);
        }
    }
    // Circles can closely match the filled area, but have no lower notch.
    if notch < 60 {
        return 0;
    }
    100 * intersection / union
}

fn stars(img: &RgbImage, x: f32, y: f32, dx: f32) -> u8 {
    if dx < 60.0 {
        return 0;
    }
    for n in (1..=3).rev() {
        // A one-pixel shift is material for a pair of 7-pixel stars. Refine
        // the shared center only; neither star may borrow the other's score.
        let fine = n == 2 && dx < SMALL;
        let (wide, high, step) = if fine { (4, 8, 0.005) } else { (2, 2, 0.01) };
        for j in -high..=high {
            for i in -wide..=wide {
                let cx = x + i as f32 * dx * step;
                let cy = y + (j as f32 * step - 0.195) * dx;
                let score = |offset: f32| star(img, cx + offset * dx * 0.15, cy, dx);
                // An incomplete three-star row must not turn into one star.
                if n == 1 && score(0.) >= 78 && score(-1.) < 40 && score(1.) < 40 {
                    return 1;
                }
                if n > 1 && (0..n).all(|k| score(k as f32 - (n - 1) as f32 * 0.5) >= 65) {
                    return n;
                }
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn icon(a: u8) -> Tile {
        std::array::from_fn(|k| {
            let (x, y) = (k / 3 % SIDE, k / 3 / SIDE);
            [if x < 4 { a } else { 230 }, if y < 4 { 230 } else { a }, 64][k % 3]
        })
    }

    #[test]
    fn keep_equipped_duplicates_and_ignore_outside_recommendations() {
        let item = icon(24);
        let gear = Gear(vec![
            Item::new("a".into(), item),
            Item::new("b".into(), [64; N]),
        ]);
        let mut img = RgbImage::new(300, 350);
        let draw = |img: &mut RgbImage, cx: i64, cy: i64| {
            let source = RgbImage::from_raw(8, 8, item.to_vec()).unwrap();
            let patch = imageops::resize(&source, 40, 40, imageops::FilterType::Nearest);
            imageops::replace(img, &patch, cx - 20, cy - 20);
        };
        let read = |img: &RgbImage| gear.read(img, 150., 100., 200.);
        draw(&mut img, 150, 280);
        assert_eq!(read(&img), (vec![], 0));
        for n in 1..=3 {
            let mut board = img.clone();
            for i in 0..n {
                draw(&mut board, 150 + (2 * i - n + 1) * 22, 166);
            }
            assert_eq!(read(&board), (vec!["a".to_owned(); n as usize], 0));
            let ambiguous = Gear(vec![
                Item::new("a".into(), item),
                Item::new("b".into(), item),
            ]);
            assert!(ambiguous.read(&board, 150., 100., 200.).0.is_empty());
        }
        assert_eq!(gear.read(&img, 0., 0., f32::NAN), (vec![], 0));
        assert_eq!(gear.read(&img, 150., 345., 200.), (vec![], 0));
    }

    #[test]
    fn small_item_retry_rejects_blurred_lookalikes() {
        let art = std::array::from_fn(|k| {
            let (x, y) = (k / 3 % SIDE, k / 3 / SIDE);
            let bright = [x >= 4, y >= 4, x + y >= 8][k % 3];
            let detail = if (x + y) % 2 == 0 { 25 } else { 0 };
            (if bright { 175 } else { 20 }) + detail
        });
        let target = Item::new("a".into(), art);
        let patch = RgbImage::from_raw(8, 8, target.soft.to_vec()).unwrap();
        let mut board = RgbImage::new(80, 80);
        imageops::replace(&mut board, &patch, 36, 49);
        let mut gear = Gear(vec![target, Item::new("b".into(), icon(60))]);
        let (_, cost, _) = gear.closest(&board, 40., 53.2, 40., false).unwrap();
        assert!(cost > 19 * N as u32);
        assert_eq!(gear.read(&board, 40., 40., 40.).0, ["a"]);
        // Two different originals that become indistinguishable when small.
        gear.0[1].soft = gear.0[0].soft;
        assert!(gear.read(&board, 40., 40., 40.).0.is_empty());
        let flat = RgbImage::from_pixel(80, 80, Rgb([48; 3]));
        assert_eq!(gear.read(&flat, 40., 40., 40.), (vec![], 0));
    }

    #[test]
    fn a_pair_of_bright_spots_is_not_a_star_badge() {
        let gear = Gear(vec![]);
        let shapes = [
            "......#......",
            ".....###.....",
            ".....###.....",
            "....#####....",
            "#############",
            ".###########.",
            "..#########..",
            "...#######...",
            "...#######...",
            "...###.###...",
            "..##.....##..",
        ];
        for count in 1..=3 {
            let mut board = RgbImage::new(200, 160);
            for k in 0..count {
                let x = 100 + 15 * (2 * k - count + 1);
                for (j, row) in shapes.iter().enumerate() {
                    for (i, c) in row.bytes().enumerate() {
                        if c == b'#' {
                            for a in 0..2 {
                                for b in 0..2 {
                                    board.put_pixel(
                                        (x - 13) as u32 + 2 * i as u32 + a,
                                        50 + 2 * j as u32 + b,
                                        Rgb([235; 3]),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            assert_eq!(gear.read(&board, 100., 100., 200.).1, count as u8);
            if count == 2 {
                // Two pixels of vertical grid error after downscaling.
                let mut small = imageops::resize(&board, 74, 59, imageops::FilterType::Triangle);
                assert_eq!(stars(&small, 37., 35., 74.), 2);
                // A partial pair is neither a complete pair nor one centered star.
                for (x, _, pixel) in small.enumerate_pixels_mut() {
                    if x < 37 {
                        *pixel = Rgb([0; 3]);
                    }
                }
                assert_eq!(stars(&small, 37., 35., 74.), 0);
            }
        }
        let circles = RgbImage::from_fn(200, 160, |x, y| {
            let d = (x as i32 - 100).abs() - 15;
            Rgb([if d * d + (y as i32 - 61).pow(2) < 100 {
                235
            } else {
                0
            }; 3])
        });
        assert_eq!(gear.read(&circles, 100., 100., 200.).1, 0);
        let small = imageops::resize(&circles, 74, 59, imageops::FilterType::Triangle);
        assert_eq!(stars(&small, 37., 35., 74.), 0);
    }
}
