//! Match an aligned strip of portraits only on an identified single-team panel.
//! Small RGB templates are loaded once and never used by the board/shop path.
use crate::{capture::Pixels, reader::readouts::rgb};
use serde_json::Value;
use std::path::Path;

type Rgb = [u8; 3];
const GRID: usize = 7;
const N: usize = GRID * GRID;
type Tile = [Rgb; N];
pub(super) struct Bank(Vec<(String, Tile)>);
struct Hit {
    x: usize,
    y: usize,
    side: usize,
    score: u32,
    id: usize,
}
fn dist(a: Rgb, b: Rgb) -> u32 {
    u32::from(a[0].abs_diff(b[0])) + u32::from(a[1].abs_diff(b[1])) + u32::from(a[2].abs_diff(b[2]))
}
fn sample(size: usize, i: usize) -> usize {
    (i * 2 + 3) * size / (2 * (GRID + 2))
}
impl Bank {
    pub(super) fn load(db: &Value, dir: &Path) -> Self {
        let mut icons = Vec::new();
        for hero in crate::data::list(&db["heroes"]) {
            let Some(id) = hero["id"].as_str().filter(|id| crate::data::valid_id(id)) else {
                continue;
            };
            let Ok(pic) = image::open(dir.join(format!("{}-h{id}.png", db["set"]))) else {
                continue;
            };
            let small = pic
                .resize_exact(9, 9, image::imageops::FilterType::Triangle)
                .to_rgb8();
            let tile = std::array::from_fn(|i| {
                small
                    .get_pixel((i % GRID + 1) as u32, (i / GRID + 1) as u32)
                    .0
            });
            icons.push((id.to_owned(), tile));
        }
        Self(icons)
    }
    pub(super) fn row(&self, b: &Pixels) -> Vec<String> {
        if self.0.len() < 4 {
            return vec![];
        }
        let w = b.width.min(864);
        let h = b.height * w / b.width;
        let mut pic = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                pic.push(rgb(
                    b,
                    (2 * x + 1) * b.width / (2 * w),
                    (2 * y + 1) * b.height / (2 * h),
                ));
            }
        }
        // Average nearby pixels to compare against the low-resolution templates.
        let mut smooth = pic.clone();
        for (i, dst) in smooth
            .iter_mut()
            .enumerate()
            .take(w * h - 2 * w - 2)
            .skip(2 * w + 2)
        {
            for c in 0..3 {
                let mut sum = 0_u16;
                for j in [i - 2 * w, i, i + 2 * w] {
                    sum +=
                        u16::from(pic[j - 2][c]) + u16::from(pic[j][c]) + u16::from(pic[j + 2][c]);
                }
                dst[c] = (sum / 9) as u8;
            }
        }
        let mut hits = Vec::new();
        // Look for high-contrast edges on both sides before trying any templates.
        for side in (16..=64).step_by(3) {
            let step = (side / 11).max(2);
            let offsets: [usize; N] =
                std::array::from_fn(|i| sample(side, i / GRID) * w + sample(side, i % GRID));
            for y in (h / 18..h.saturating_sub(side + h / 12)).step_by(step) {
                for x in (w / 32..w.saturating_sub(side + w / 32)).step_by(step) {
                    if x < 3 || x + side + 3 >= w {
                        continue;
                    }
                    let start = y * w + x;
                    let edge = |at| {
                        (1..=5)
                            .filter(|n| {
                                let i = start + at + side * n / 6 * w;
                                dist(pic[i - 3], pic[i + 2]) > 76
                            })
                            .count()
                            >= 3
                    };
                    if !edge(0) || !edge(side) {
                        continue;
                    }
                    let tile: Tile = std::array::from_fn(|i| smooth[start + offsets[i]]);
                    let mut best = (u32::MAX, 0);
                    let mut second = u32::MAX;
                    for (k, (_, icon)) in self.0.iter().enumerate() {
                        let mut score = 0;
                        for i in 0..N {
                            score += dist(tile[i], icon[i]);
                            if score >= second.min(5000) {
                                break;
                            }
                        }
                        if score < best.0 {
                            second = best.0;
                            best = (score, k);
                        } else if score < second {
                            second = score;
                        }
                    }
                    if best.0 < 3150 && best.0 * 100 < second * 72 {
                        hits.push(Hit {
                            x: x + side / 2,
                            y: y + side / 2,
                            score: best.0,
                            id: best.1,
                            side,
                        });
                    }
                }
            }
        }
        hits.sort_by_key(|k| k.score);
        let mut unique: Vec<Hit> = Vec::new();
        for hit in hits {
            if unique.iter().any(|k| {
                k.x.abs_diff(hit.x) < hit.side * 2 / 3 && k.y.abs_diff(hit.y) < hit.side * 2 / 3
            }) {
                continue;
            }
            unique.push(hit);
            if unique.len() > 64 {
                break;
            }
        }
        let mut row = Vec::new();
        for center in &unique {
            let mut group: Vec<_> = unique
                .iter()
                .filter(|k| {
                    k.y.abs_diff(center.y) <= center.side / 4
                        && k.side.abs_diff(center.side) <= center.side / 4
                })
                .collect();
            if group.len() < 4 {
                continue;
            }
            group.sort_by_key(|k| k.x);
            if !row.is_empty()
                && row
                    .iter()
                    .any(|r: &&Hit| r.y.abs_diff(center.y) > center.side / 2)
            {
                return vec![];
            }
            if group.len() > row.len() {
                row = group;
            }
        }
        let mut gaps: Vec<_> = row.windows(2).map(|p| p[1].x - p[0].x).collect();
        gaps.sort_unstable();
        if row.len() > 12
            || gaps
                .iter()
                .any(|gap| gap.abs_diff(gaps[gaps.len() / 2]) > gaps[gaps.len() / 2] / 3)
            || row
                .windows(2)
                .any(|p| p[1].x - p[0].x > p[0].side * 24 / 10)
        {
            return vec![];
        }
        let mut ids = Vec::new();
        for k in row {
            let id = &self.0[k.id].0;
            if ids.contains(id) {
                return vec![];
            }
            ids.push(id.clone());
        }
        ids
    }
}
