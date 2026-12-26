use super::{Pixels, Region};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Default, Clone, Debug, PartialEq, Serialize)]
pub struct Economy {
    pub gold: Option<u16>,
    pub hp: Option<u16>,
    pub level: Option<u16>,
    pub xp: Option<[u16; 2]>,
    pub timer: Option<u16>,
}

pub fn rgb(b: &Pixels, x: usize, y: usize) -> [u8; 3] {
    let a = y * b.stride + 4 * x;
    let p = &b.data[a..a + 3];
    if b.bgra {
        [p[2], p[1], p[0]]
    } else {
        [p[0], p[1], p[2]]
    }
}

// Segment the light foreground and compare just the occupied glyph rectangle.
// This avoids launching WinRT OCR for every tick of the stage timer.
fn run_digits(b: &Pixels, r: Region, min_h: usize, max_h: usize, cut: u8) -> Vec<(usize, u16)> {
    let (x, y, w, h) = r.bounds(b);
    let light = |u: usize, v: usize| {
        let [r, g, z] = rgb(b, x + u, y + v);
        r.min(g) > cut && z > cut.saturating_sub(54) && z.abs_diff(r) < 85
    };
    let mut cols = Vec::with_capacity(w);
    for u in 0..w {
        let mut lo = h;
        let mut hi = 0;
        let mut count = 0;
        for v in 0..h {
            if light(u, v) {
                lo = lo.min(v);
                hi = v + 1;
                count += 1;
            }
        }
        if r.0 == 247 && count == 1 && b.height >= 1080 {
            hi = 0;
        }
        cols.push((lo, hi));
    }
    let mut digits = Vec::new();
    let mut a = 0;
    while a < w {
        if cols[a].1 == 0 {
            a += 1;
            continue;
        }
        let start = a;
        let (mut top, mut end) = (h, 0);
        while a < w && cols[a].1 > 0 {
            top = top.min(cols[a].0);
            end = end.max(cols[a].1);
            a += 1;
        }
        let height = end - top;
        let width = a - start;
        if height * 1000 < min_h * b.height
            || height * 1000 > max_h * b.height
            || width * 4 < height
            || width * 100 > height * 96
        {
            continue;
        }
        let aspect = width * 100 / height;
        let mut patch = [0u8; 192];
        for (k, p) in patch.iter_mut().enumerate() {
            let sx = start + (2 * (k % 12) + 1) * width / 24;
            let sy = top + (2 * (k / 12) + 1) * height / 32;
            *p = if light(sx, sy) { 255 } else { 0 };
        }
        let mut dist = [u32::MAX; 10];
        for (i, cell) in include_bytes!("digits.bin").chunks_exact(193).enumerate() {
            let penalty = aspect.abs_diff(cell[0] as usize) as u32 * 102;
            let d = patch
                .iter()
                .zip(&cell[1..])
                .map(|(&a, &b)| a.abs_diff(b) as u32)
                .sum::<u32>()
                + penalty;
            dist[i % 10] = dist[i % 10].min(d);
        }
        let (digit, d) = dist.iter().enumerate().min_by_key(|k| k.1).unwrap();
        if *d < 14300 {
            digits.push((start, digit as u16));
        }
    }
    digits
}
fn parse(a: &[(usize, u16)], max: u16) -> Option<u16> {
    if a.is_empty() || a.len() > 3 || (a.len() > 1 && a[0].1 == 0) {
        return None;
    }
    let val = a.iter().fold(0, |v, p| v * 10 + p.1);
    (val <= max).then_some(val)
}
fn digit(b: &Pixels, r: Region, min: usize, max: usize, limit: u16) -> Option<u16> {
    [164, 143, 184]
        .into_iter()
        .find_map(|cut| parse(&run_digits(b, r, min, max, cut), limit))
}
pub fn timer(b: &Pixels) -> Option<u16> {
    digit(b, Region(626, 3, 666, 49), 13, 25, 99)
}
pub fn stage(b: &Pixels) -> Option<String> {
    let n = digit(b, Region(347, 4, 373, 46), 11, 22, 97)?;
    ((1..=9).contains(&(n / 10)) && (1..=7).contains(&(n % 10)))
        .then(|| format!("{}-{}", n / 10, n % 10))
}
pub fn wallet(b: &Pixels, eco: &mut Economy) {
    eco.level = digit(b, Region(138, 749, 169, 779), 12, 21, 11).filter(|n| *n > 0);
    eco.gold = digit(b, Region(487, 752, 524, 782), 11, 22, 999);
    eco.xp = None;
    if eco.level.is_some() {
        let row = run_digits(b, Region(189, 754, 231, 782), 9, 16, 134);
        // The slash is taller than both groups of numerals and is filtered by height.
        if row.len() >= 3 {
            let k = row.len() - 2;
            let a: Vec<_> = row[..k]
                .iter()
                .filter(|(x, _)| *x * 1000 < 23 * b.width)
                .copied()
                .collect();
            if let (Some(left), Some(right)) = (parse(&a, 150), parse(&row[k..], 150)) {
                if left <= right && right > 0 && right % 2 == 0 {
                    eco.xp = Some([left, right]);
                }
            }
        }
    }
}
pub fn health(b: &Pixels) -> Option<u16> {
    // Only the local player's portrait has the thick, yellow lower arc.
    // The height of this number is larger than that of any other player.
    let mut best = (0, 0);
    for i in 0..8 {
        let cy = 129 + 86 * i;
        let (x, y, w, h) = Region(929, cy + 9, 991, cy + 52).bounds(b);
        let mut yellow = 0;
        for v in (y..y + h).step_by(2) {
            for u in (x..x + w).step_by(2) {
                let [r, g, z] = rgb(b, u, v);
                if r > 166 && g > 145 && (g as u16) * 4 > r as u16 * 3 && z < 96 {
                    yellow += 1;
                }
            }
        }
        if yellow > best.0 {
            best = (yellow, cy);
        }
    }
    let cy = best.1;
    if best.0 < b.width * b.height / 38000 || cy == 0 {
        return None;
    }
    digit(b, Region(890, cy - 24, 936, cy + 27), 23, 32, 100)
}

const N: usize = 10;
type Icon = [[u8; 3]; N * N];
pub struct Items(Vec<(String, Icon)>);
impl Items {
    pub fn load(db: &Value, dir: &Path) -> Self {
        let mut logos = Vec::new();
        for it in crate::data::list(&db["items"]) {
            let Some(id) = it["id"].as_str().filter(|x| crate::data::valid_id(x)) else {
                continue;
            };
            let file = dir.join(format!("{}-i{}.png", db["set"], id));
            let Ok(art) = image::open(file) else { continue };
            let small = art
                .resize_exact(N as u32, N as u32, image::imageops::FilterType::Triangle)
                .to_rgb8();
            let mut icon = [[0; 3]; N * N];
            for (p, c) in icon.iter_mut().zip(small.pixels()) {
                *p = c.0;
            }
            logos.push((id.to_string(), icon));
        }
        Self(logos)
    }
    pub fn read(&self, b: &Pixels) -> Vec<String> {
        let mut out = vec![];
        for slot in 0..9 {
            let mut best = (u32::MAX, "");
            let mut next = u32::MAX;
            for dy in [-2, 0, 2] {
                let cx = (b.width as f64 * 0.0295) as i32;
                let cy =
                    (b.height as f64 * (0.141 + 0.0714 * slot as f64 + dy as f64 / 1000.)) as i32;
                let side = (b.height as f64 * 0.057) as i32;
                let mut cells = [[0; 3]; N * N];
                for (i, c) in cells.iter_mut().enumerate() {
                    let x = cx - side / 2 + ((i % N * 2 + 1) as i32 * side) / (N as i32 * 2);
                    let y = cy - side / 2 + ((i / N * 2 + 1) as i32 * side) / (N as i32 * 2);
                    *c = rgb(b, x.max(0) as usize, y.max(0) as usize);
                }
                let mut lo = 255;
                let mut hi = 0;
                for p in &cells {
                    lo = lo.min(p[1]);
                    hi = hi.max(p[1]);
                }
                if hi - lo < 42 {
                    continue;
                }
                for (id, tmpl) in &self.0 {
                    let mut total = 0u32;
                    for (i, (a, c)) in cells.iter().zip(tmpl).enumerate() {
                        // An inventory count may cover the upper left corner.
                        if i / N < 4 && i % N < 4 {
                            continue;
                        }
                        total += a[0].abs_diff(c[0]) as u32
                            + a[1].abs_diff(c[1]) as u32
                            + a[2].abs_diff(c[2]) as u32;
                        if total > next {
                            break;
                        }
                    }
                    if total < best.0 {
                        if best.1 != id {
                            next = best.0;
                        }
                        best = (total, id);
                    } else if id != best.1 {
                        next = next.min(total);
                    }
                }
            }
            if best.0 < 7300 && best.0 * 10 < next.saturating_mul(9) {
                out.push(best.1.to_string());
            }
        }
        out
    }
}

pub fn pc_stage(b: &Pixels) -> Option<String> {
    let n = digit(b, Region(301, 25, 418, 90), 11, 29, 97)?;
    ((1..=9).contains(&(n / 10)) && (1..=7).contains(&(n % 10)))
        .then(|| format!("{}-{}", n / 10, n % 10))
}
pub fn pc_timer(b: &Pixels) -> Option<u16> {
    digit(b, Region(573, 33, 645, 83), 11, 28, 99)
}
// Map absolute wallet coordinates into the cropped WGC strip. Height bounds
// in run_digits are expressed in thousandths of the *current* buffer height.
pub(super) fn strip_gold(b: &Pixels, pc: bool) -> Option<u16> {
    if pc {
        digit(b, Region(508, 222, 570, 430), 36, 120, 999)
    } else {
        digit(b, Region(487, 81, 524, 193), 40, 83, 999)
    }
}
pub fn pc_wallet(b: &Pixels) -> Economy {
    let level = digit(b, Region(198, 791, 246, 841), 10, 30, 11).filter(|n| *n > 0);
    let gold = digit(b, Region(508, 790, 570, 846), 10, 32, 999);
    let mut xp = None;
    for cut in [155, 136, 180] {
        let mut row = run_digits(b, Region(247, 789, 313, 845), 9, 25, cut);
        // A slash can touch the final digit at small scales. Retry above this
        // threshold instead of returning a partial two-digit value.
        if row.len() == 3 && row[0].0 * 1000 < b.width * 15 && cut != 180 {
            continue;
        }
        if row.len() == 5 {
            row.remove(2);
        }
        if let Some(k) = row
            .windows(2)
            .enumerate()
            .max_by_key(|(_, w)| w[1].0 - w[0].0)
            .map(|(i, _)| i + 1)
        {
            let mid = if row.len() == 4 { 2 } else { k };
            if let (Some(left), Some(right)) = (parse(&row[..mid], 150), parse(&row[mid..], 150)) {
                if left <= right && right >= 4 && right % 2 == 0 {
                    xp = Some([left, right]);
                    break;
                }
            }
        }
    }
    Economy {
        level,
        gold,
        xp,
        hp: None,
        timer: None,
    }
}

// On a scaled HUD the dash may touch the second digit. Read each side
// separately and require a short bright dash between the digits.
pub(super) fn compact_stage(b: &Pixels) -> Option<String> {
    let (x, y, w, h) = Region(440, 52, 443, 55).bounds(b);
    if w == 0
        || h == 0
        || (y..y + h).all(|v| (x..x + w).filter(|&u| b.gray(u, v) > 148).count() * 2 < w)
    {
        return None;
    }
    let a = digit(b, Region(431, 38, 443, 65), 10, 21, 9)?;
    let z = digit(b, Region(444, 38, 456, 65), 10, 21, 7)?;
    (a > 0 && z > 0).then(|| format!("{a}-{z}"))
}

// A dim counter is printed on a second line just below the trait name.
// Discard short stray marks and accept only a single digit before the slash.
pub(super) fn compact_counter(b: &Pixels, x: u16, y: u16) -> Option<u8> {
    if !(77..=90).contains(&x) || y > 750 {
        return None;
    }
    let r = Region(x - 2, y + 4, x + 9, y + 21);
    for cut in [119, 106, 94, 88] {
        let val = run_digits(b, r, 7, 15, cut);
        if let [(_, n @ 1..=9)] = val.as_slice() {
            return Some(*n as u8);
        }
    }
    None
}

// At video resolutions the bevel to the left of the level digit can be
// misread as a seven. Only replace a reading when the XP pair is visible.
pub(super) fn compact_wallet(b: &Pixels, e: &mut Economy) {
    let xp = Region(271, 797, 302, 836);
    let row = run_digits(b, xp, 7, 24, 135);
    let Some((left, right)) = row.split_first() else {
        return;
    };
    if right.is_empty() || right[0].0 - left.0 < b.width * 5 / 1000 {
        return;
    }
    let Some(goal) = parse(right, 150) else {
        return;
    };
    if goal < 4 || goal % 2 != 0 || left.1 > goal {
        return;
    }
    let lv = Region(207, 803, 220, 832);
    let a = parse(&run_digits(b, lv, 10, 25, 184), 9);
    let z = parse(&run_digits(b, lv, 10, 25, 192), 9);
    if let Some(n) = a.filter(|n| *n > 0 && a == z) {
        e.level = Some(n);
        e.xp = Some([left.1, goal]);
    }
}
