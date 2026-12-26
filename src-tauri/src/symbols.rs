use crate::capture::Pixels;
use serde_json::Value;
use std::path::Path;

const SIDE: usize = 12;
const N: usize = SIDE * SIDE;

struct Logo {
    name: String,
    mask: Vec<usize>,
    mean: f32,
    norm: f32,
}
pub struct Bank(Vec<Logo>);
#[derive(Debug)]
struct Hit<'a> {
    name: &'a str,
    x: usize,
    y: usize,
    score: f32,
}
impl Bank {
    pub fn load(db: &Value, dir: &Path) -> Self {
        let mut logos = Vec::new();
        for t in db["traits"].as_array().into_iter().flatten() {
            let Some(id) = t["id"].as_str() else { continue };
            if !id.bytes().all(|x| x.is_ascii_digit()) {
                continue;
            }
            let path = dir.join(format!("{}-t{}.png", db["set"], id));
            let Ok(icon) = image::open(path) else {
                continue;
            };
            let small = icon.thumbnail_exact(12, 12).to_rgba8();
            let mask: Vec<_> = small
                .pixels()
                .enumerate()
                .filter_map(|(i, p)| {
                    (((p[0] as u32 + 2 * p[1] as u32 + p[2] as u32) * p[3] as u32) >= 116 * 4 * 255)
                        .then_some(i)
                })
                .collect();
            if !(10..=126).contains(&mask.len()) {
                continue;
            }
            let mean = mask.len() as f32 / N as f32;
            let norm = (mask.len() as f32 * (1. - mean)).sqrt();
            logos.push(Logo {
                name: t["name"].as_str().unwrap_or("").to_owned(),
                mask,
                mean,
                norm,
            });
        }
        Self(logos)
    }
    pub fn matches(&self, b: &Pixels) -> Vec<(String, u16)> {
        let w = 98;
        let h = (1312. * b.height as f64 / b.width as f64 * 0.70) as usize;
        if h < 80 || self.0.is_empty() {
            return vec![];
        }
        let mut pixels = vec![0; w * h];
        let x_scale = (w * b.width / 1312) as f32 / w as f32;
        let y_scale = (b.height * 70 / 100) as f32 / h as f32;
        for y in 0..h {
            let py = (b.height * 84 / 1000) as f32 + (y as f32 + 0.5) * y_scale - 0.5;
            let a = py as usize;
            let fy = py.fract();
            for x in 0..w {
                let px = ((x as f32 + 0.5) * x_scale - 0.5).max(0.);
                let ix = px as usize;
                let fx = px.fract();
                let interp =
                    |yy| b.gray(ix, yy) as f32 * (1. - fx) + b.gray(ix + 1, yy) as f32 * fx;
                pixels[y * w + x] = (interp(a) * (1. - fy) + interp(a + 1) * fy) as u8;
            }
        }
        let mut hits = Vec::new();
        let mut sample = [0i32; N];
        for size in [13, 15, 17, 19, 21, 23, 25, 27, 30, 33] {
            let offsets: [usize; N] = std::array::from_fn(|i| {
                ((i % SIDE * 2 + 1) * size / (SIDE * 2))
                    + w * ((i / SIDE * 2 + 1) * size / (SIDE * 2))
            });
            for y in (1..h - size).step_by(2) {
                for x in (6..w - size).step_by(2) {
                    let start = y * w + x;
                    let (mut lo, mut hi) = (255, 0);
                    for j in (0..N).step_by(13) {
                        let v = pixels[start + offsets[j]];
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                    if hi - lo < 76 {
                        continue;
                    }
                    let (mut sum, mut sq) = (0, 0);
                    for j in 0..N {
                        let v = pixels[start + offsets[j]] as i32;
                        sample[j] = v;
                        sum += v;
                        sq += v * v;
                    }
                    let ss = sq as f32 - (sum as f32).powi(2) / N as f32;
                    if ss < (N * 850) as f32 {
                        continue;
                    }
                    let norm = ss.sqrt();
                    let (mut best, mut second, mut name) = (0f32, 0f32, "");
                    for icon in &self.0 {
                        let dot: i32 = icon.mask.iter().map(|&j| sample[j]).sum();
                        let score = (dot as f32 - icon.mean * sum as f32) / (norm * icon.norm);
                        if score > best {
                            second = best;
                            best = score;
                            name = &icon.name;
                        } else if score > second {
                            second = score;
                        }
                    }
                    if best > 0.745 && best - second > 0.085 {
                        hits.push(Hit {
                            name,
                            x: x + size / 2,
                            y: y + size / 2,
                            score: best,
                        });
                    }
                }
            }
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut distinct: Vec<Hit> = Vec::new();
        for p in hits {
            if !distinct
                .iter()
                .any(|k| p.y.abs_diff(k.y) < 21 || p.name == k.name)
            {
                distinct.push(p);
            }
        }
        distinct.sort_by_key(|p| p.y);
        distinct
            .iter()
            .filter(|p| {
                p.score > 0.865
                    || distinct
                        .iter()
                        .any(|k| k.y != p.y && k.x.abs_diff(p.x) <= 5)
            })
            .take(12)
            .map(|p| (p.name.to_owned(), (84 + 700 * p.y / h) as u16))
            .collect()
    }
}
