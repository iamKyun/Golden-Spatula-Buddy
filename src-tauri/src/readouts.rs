use super::{shop::rail::Rail, Pixels, Region};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Default, Clone, Debug, PartialEq, Serialize)]
pub struct Economy {
    pub gold: Option<u16>,
    pub hp: Option<u16>,
    pub level: Option<u16>,
    #[serde(rename = "levelHeld", skip_serializing_if = "std::ops::Not::not")]
    pub level_held: bool,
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

const DESKTOP_TIMER: Region = Region(592, 38, 613, 66);

// Segment the light foreground and compare just the occupied glyph rectangle.
// This avoids launching WinRT OCR for every tick of the stage timer.
fn run_digits(b: &Pixels, r: Region, min_h: usize, max_h: usize, cut: u8) -> Vec<(usize, u16)> {
    let (x, y, w, h) = r.bounds(b);
    let light = |u: usize, v: usize| {
        if r == DESKTOP_TIMER {
            // The italic digits touch across columns. Undo the slant before
            // segmenting them, and accept the warm final-seconds tint.
            let Some(u) = u.checked_sub(v / 4) else {
                return false;
            };
            let [r, g, z] = rgb(b, x + u, y + v);
            return r.min(g) > cut && z > cut.saturating_sub(67);
        }
        let [r, g, z] = rgb(b, x + u, y + v);
        r.min(g) > cut && z > cut.saturating_sub(54) && z.abs_diff(r) < 85
    };

    segment(
        w,
        h,
        min_h * b.height,
        max_h * b.height,
        r.0 == 247 && b.height >= 1080,
        light,
    )
}

fn segment(
    w: usize,
    h: usize,
    min_height: usize,
    max_height: usize,
    denoise: bool,
    light: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, u16)> {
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
        if denoise && count == 1 {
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
        if height * 1000 < min_height
            || height * 1000 > max_height
            || width * 4 < height
            || width * 100 > height * 96
        {
            continue;
        }
        if let Some(digit) = glyph(width, height, |u, v| light(start + u, top + v)) {
            digits.push((start, digit));
        }
    }
    digits
}

fn glyph(width: usize, height: usize, light: impl Fn(usize, usize) -> bool) -> Option<u16> {
    let aspect = width * 100 / height;
    let mut patch = [0u8; 192];
    for (k, p) in patch.iter_mut().enumerate() {
        let sx = (2 * (k % 12) + 1) * width / 24;
        let sy = (2 * (k / 12) + 1) * height / 32;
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
    (*d < 14300).then_some(digit as u16)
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
// The replay timeline replaces the shop. The two speed controls share a
// horizontal stroke, but only the right control has a vertical stroke.
pub(super) fn replay_controls(b: &Pixels) -> bool {
    speed_buttons(|x, y| b.gray(b.width * x / 1000, b.height * y / 1000))
}

fn speed_buttons(luma: impl Fn(usize, usize) -> u8) -> bool {
    [116, 190].into_iter().all(|x| {
        [x - 4, x, x + 4].into_iter().all(|u| luma(u, 950) > 155)
            && [944, 956].into_iter().all(|v| {
                luma(x + 4, v) < 100
                    && if x == 116 {
                        luma(x, v) < 100
                    } else {
                        luma(x, v) > 155
                    }
            })
    })
}

// The replay caption uses the same one-digit stage and round as the game.
// Keep both readings within the caption, clear of the speed and jump controls.
pub(super) fn replay_stage(b: &Pixels) -> Option<String> {
    let n = digit(b, Region(63, 27, 87, 54), 12, 22, 97)?;
    ((1..=9).contains(&(n / 10)) && (1..=7).contains(&(n % 10)))
        .then(|| format!("{}-{}", n / 10, n % 10))
}

pub(super) fn replay_counter(b: &Pixels, x: u16, y: u16) -> Option<u8> {
    if !(40..=90).contains(&x) || y > 774 {
        return None;
    }
    let r = Region(x - 2, y + 2, x + 8, y + 20);
    for cut in [145, 120, 108, 184] {
        if let [(_, n @ 1..=9)] = run_digits(b, r, 7, 15, cut).as_slice() {
            return Some(*n as u8);
        }
    }
    None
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
pub(super) fn strip_gold(b: &Pixels, pc: bool, rail: Option<Rail>) -> Option<u16> {
    if let Some(rail) = rail {
        return desktop_gold(b, rail, true);
    }
    if pc {
        digit(b, Region(508, 222, 570, 430), 36, 120, 999)
    } else {
        digit(b, Region(487, 81, 524, 193), 40, 83, 999)
    }
}
fn desktop_gold(b: &Pixels, rail: Rail, band: bool) -> Option<u16> {
    let r = Region(541, rail.line(-39, band), 564, rail.line(-11, band));
    let (min, max) = if band { (31, 95) } else { (8, 26) };
    // The full and cropped probes share the width. At small sizes the
    // anti-aliased strokes can disappear before their neighbours do.
    if b.width < 1920 {
        let cuts = [132, 142, 125, 145, 155];
        let mut seen = [None; 5];
        for (i, cut) in cuts.into_iter().enumerate() {
            let n = parse(&run_digits(b, r, min, max, cut), 999);
            if n.is_some() && seen[..i].contains(&n) {
                return n;
            }
            seen[i] = n;
        }
        return None;
    }
    digit(b, r, min, max, 999)
}

// Adjacent to the PC wallet. An orange flame is a win streak, a blue
// flame a loss streak. A missing or grey flame never implies a victory.
pub(crate) fn streak(b: &Pixels, rail: Rail) -> Option<i16> {
    if b.height < 720 {
        return None;
    }
    let (x, y, w, h) = Region(581, rail.line(-43, false), 606, rail.line(-20, false)).bounds(b);
    let mut clusters = [(0usize, 0usize, 0usize); 2];
    for j in y..y + h {
        for i in x..x + w {
            let [r, g, z] = rgb(b, i, j);
            let k = if r > 195 && (80..186).contains(&g) && z < 107 && r.saturating_sub(g) > 52 {
                0
            } else if z > 182 && g > 120 && r < 82 && z.saturating_sub(r) > 100 {
                1
            } else {
                continue;
            };
            let s = &mut clusters[k];
            s.0 += 1;
            s.1 += i;
            s.2 += j;
        }
    }
    let k = usize::from(clusters[1].0 > clusters[0].0);
    let (area, sx, sy) = clusters[k];
    let square = b.height * b.height;
    if area < square / 90000 || area > square / 6000 || clusters[1 - k].0 * 6 > area {
        return None;
    }
    let cx = (sx * 1000 / area / b.width) as u16;
    let cy = (sy * 1000 / area / b.height) as u16;
    if !(582..=602).contains(&cx) || !(25..=38).contains(&rail.edge.saturating_sub(cy)) {
        return None;
    }
    let zone = Region(cx + 4, cy - 10, cx + 21, cy + 10);
    let number = |cut| parse(&run_digits(b, zone, 7, 17, cut), 30).filter(|&n| n > 0);
    let n = number(154)?;
    (number(132) == Some(n) || number(178) == Some(n)).then_some(if k == 0 {
        n as i16
    } else {
        -(n as i16)
    })
}

// Adjacent cyan digits sometimes touch. Separate the two groups at the
// slash, then check the decoded ratio against the independent blue gauge.
fn desktop_xp(b: &Pixels, rail: Rail) -> Option<[u16; 2]> {
    // Thin diagonal strokes can touch a digit at one contrast and separate
    // at another. Retry only inside the label and require the same gauge.
    [125, 151, 174, 110]
        .into_iter()
        .find_map(|cut| xp_label(b, rail, cut, None))
        .or_else(|| small_xp(b, rail))
}
// Enlarge only the short XP label, not the board. A second reading must
// corroborate the first. The gauge is always checked on the original pixels.
fn small_xp(b: &Pixels, rail: Rail) -> Option<[u16; 2]> {
    if !(720..=1080).contains(&b.height) {
        return None;
    }
    let (x, y, w, h) = xp_area(rail).bounds(b);
    let tile = image::RgbaImage::from_fn(w as u32, h as u32, |u, v| {
        let [r, g, blue] = rgb(b, x + u as usize, y + v as usize);
        image::Rgba([r, g, blue, 255])
    });
    let large = image::imageops::resize(
        &tile,
        (w * 2) as u32,
        (h * 2) as u32,
        image::imageops::FilterType::Lanczos3,
    );
    let src = Pixels {
        data: large.as_raw(),
        width: w * 2,
        height: h * 2,
        stride: w * 8,
        bgra: false,
    };
    let mut found = None;
    let mut matches = 0;
    for cut in [105, 110, 125, 130, 135, 140, 145, 150] {
        let Some(value) = xp_label(b, rail, cut, Some(&src)) else {
            continue;
        };
        if found.is_some_and(|v| v != value) {
            return None;
        }
        found = Some(value);
        matches += 1;
    }
    found.filter(|_| matches >= 2)
}

fn xp_area(rail: Rail) -> Region {
    Region(253, rail.line(-39, false), 296, rail.line(-20, false))
}

fn xp_label(b: &Pixels, rail: Rail, cut: u8, enlarged: Option<&Pixels>) -> Option<[u16; 2]> {
    let (src, (x, y, w, h), screen) = match enlarged {
        Some(big) => (big, (0, 0, big.width, big.height), b.height * 2),
        None => (b, xp_area(rail).bounds(b), b.height),
    };
    let cyan = |u: usize, v: usize| {
        let [r, g, z] = rgb(src, x + u, y + v);
        if cut == 125 {
            g > 125 && z > 145 && z.saturating_sub(r) > 39
        } else {
            g > cut && z > cut && z.saturating_add(10) >= r
        }
    };
    let active = |u| (0..h).any(|v| cyan(u, v));
    let start = (0..w).find(|&u| active(u))?;
    let end = (start..w).rfind(|&u| active(u))? + 1;
    let has_ink = |v| (start..end).any(|u| cyan(u, v));
    let top = (0..h).find(|&v| has_ink(v))?;
    let bottom = (top..h).rfind(|&v| has_ink(v))? + 1;
    let height = bottom - top;
    if !(7 * screen..=13 * screen).contains(&(height * 1000)) {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<u16> {
        let width = to - from;
        // At this font size the advance of a digit is roughly 5/7 of its height.
        let count = (width * 7 + height * 2) / (height * 5);
        if !(1..=3).contains(&count) {
            return None;
        }
        let mut value = 0;
        for i in 0..count {
            let a = from + i * width / count;
            let z = from + (i + 1) * width / count;
            let filled = |v| (a..z).any(|u| cyan(u, v));
            let t = (top..bottom).find(|&v| filled(v))?;
            let d = (top..bottom).rfind(|&v| filled(v))? + 1;
            if (d - t) * 4 < height * 3 {
                return None;
            }
            let (a, z) = if enlarged.is_some() {
                let ink = |u: &usize| (t..d).any(|v| cyan(*u, v));
                ((a..z).find(ink)?, (a..z).rfind(ink)? + 1)
            } else {
                (a, z)
            };
            let n = glyph(z - a, d - t, |u, v| cyan(a + u, t + v))?;
            if i == 0 && count > 1 && n == 0 {
                return None;
            }
            value = value * 10 + n;
        }
        Some(value)
    };
    // Only the bottom stroke may touch the preceding digit when enlarged.
    let stop = if enlarged.is_some() {
        bottom - height / 5
    } else {
        bottom
    };
    let active = |u| (top..stop).any(|v| cyan(u, v));
    for a in start + 1..end {
        if !active(a) || active(a - 1) {
            continue;
        }
        let Some(z) = (a..end).find(|&u| !active(u)) else {
            break;
        };
        let mid = (a + z) / 2;
        let upper = top + height / 4;
        let lower = bottom - height / 4 - 1;
        if (z - a) * 3 > height * 2
            || !(mid..z).any(|u| cyan(u, upper))
            || !(a..mid).any(|u| cyan(u, lower))
            || cyan(a, upper)
            || cyan(z - 1, lower)
        {
            continue;
        }
        let left = (start..a).rfind(|&u| active(u))? + 1;
        let right = (z..end).find(|&u| active(u))?;
        let (Some(cur), Some(goal)) = (number(start, left), number(right, end)) else {
            continue;
        };
        // The empty gauge cannot confirm the target. Do not accept a
        // denominator with a gap wider than normal digit spacing.
        if cur == 0 && (720..=1080).contains(&b.height) {
            let mut gap = 0;
            if (right..end).any(|u| {
                gap = if active(u) { 0 } else { gap + 1 };
                gap * 4 >= height
            }) {
                continue;
            }
        }
        if checked_xp(b, rail, [cur, goal], enlarged.is_some()) {
            return Some([cur, goal]);
        }
    }
    None
}

// Both the cyan and contrast passes must agree with the visible XP bar.
// A hidden or covered bar is not evidence of zero experience.
fn checked_xp(b: &Pixels, rail: Rail, [cur, goal]: [u16; 2], retry: bool) -> bool {
    if !(4..=150).contains(&goal) || goal % 2 != 0 || cur >= goal {
        return false;
    }
    let (x, y, w, h) = Region(210, rail.line(-13, false), 296, rail.line(-8, false)).bounds(b);
    let (mut filled, mut blue, mut visible) = (0, 0, 0);
    for i in 0..w {
        let (mut ink, mut track) = (0, 0);
        for v in 0..h {
            let [r, g, z] = rgb(b, x + i, y + v);
            if z > 95 && z.saturating_sub(r) > 69 {
                ink += 1;
            } else if (48..=100).contains(&g) && r.abs_diff(z) <= 25 {
                track += 1;
            }
        }
        if ink * 2 > h {
            filled = i + 1;
            blue += 1;
        }
        visible += usize::from((ink + track) * 2 > h);
    }
    // An empty gauge cannot corroborate the denominator. For the retry,
    // require the observed endpoint to match to within one original pixel.
    let delta = (cur as usize * w).abs_diff(goal as usize * filled);
    w > 0
        && visible * 4 >= w * 3
        && blue * 4 >= filled * 3
        && (cur == 0) == (filled == 0)
        && delta * 100 <= 5 * goal as usize * w
        && (!retry || (filled > 0 && delta <= goal as usize))
        && (!(720..=1080).contains(&b.height)
            || xp_ticks(b, x, y + h / 2, w, filled, goal as usize, delta))
}

// Low-resolution digits can lose strokes. Check the four-XP dividers
// against the label, counting back from the right edge. Missing ticks
// can result from resampling. Never infer XP from a gauge alone.
fn xp_ticks(
    b: &Pixels,
    x: usize,
    y: usize,
    w: usize,
    filled: usize,
    goal: usize,
    delta: usize,
) -> bool {
    if delta * 2 > 3 * goal {
        return false;
    }
    let g = |u| rgb(b, x + u, y)[1];
    let (mut ticks, mut conflicts) = (0, 0);
    for u in filled + 3..w.saturating_sub(3) {
        let v = g(u);
        if v < g(u - 1) && v <= g(u + 1) && g(u - 3).min(g(u + 3)).saturating_sub(v) >= 8 {
            ticks += 1;
            let rem = (w - u) * goal % (4 * w);
            conflicts += usize::from(rem.min(4 * w - rem) * 2 > 3 * goal);
        }
    }
    if ticks < 3 {
        delta <= goal
    } else {
        conflicts < 2
    }
}

#[test]
#[ignore = "requires PC shop and replay fixtures with a visible XP bar"]
fn low_resolution_xp_needs_matching_gauge() {
    fn pixels(image: &image::RgbaImage) -> Pixels<'_> {
        Pixels {
            data: image.as_raw(),
            width: 1920,
            height: 1080,
            stride: 1920 * 4,
            bgra: false,
        }
    }
    for (sample, xp, dx) in [
        ("pc-reference-2", [28, 68], 70),
        ("pc_replay/s27", [0, 20], 66),
        ("pc_replay/s35", [4, 60], 61),
        ("pc_replay/s36", [6, 60], 68),
    ] {
        let original = image::open(format!("../.work/{sample}.png"))
            .unwrap()
            .to_rgba8();
        let mut image =
            image::imageops::resize(&original, 1920, 1080, image::imageops::FilterType::Triangle);
        let b = pixels(&image);
        let rail = super::shop::rail::locate(&b).unwrap();
        assert_eq!(desktop_xp(&b, rail), Some(xp), "{sample}");
        let (x, y, _, h) = xp_area(rail).bounds(&b);
        for v in y..y + h {
            for u in x + dx..x + dx + 3 {
                image.put_pixel(u as u32, v as u32, image::Rgba([30, 34, 43, 255]));
            }
        }
        assert!(desktop_xp(&pixels(&image), rail).is_none(), "{sample}");
    }
}

#[test]
#[ignore = "requires the S19 PC lineup fixture with a visible level 6 wallet"]
fn pc_xp_label() {
    let img = image::open("../.work/pick-pc-0.png").unwrap().to_rgba8();
    let b = Pixels {
        data: img.as_raw(),
        width: img.width() as usize,
        height: img.height() as usize,
        stride: img.width() as usize * 4,
        bgra: false,
    };
    // The collection page covers the shop. This fixture checks the visible
    // label alone at its known position, never its availability for live play.
    assert_eq!((b.width, b.height), (2560, 1440));
    let rail = Rail {
        top: 1222,
        edge: 849,
        centers: [0; 5],
    };
    let mut wallet = Economy::default();
    desktop_wallet(&b, rail, &mut wallet);
    assert_eq!((wallet.level, wallet.xp), (Some(6), Some([20, 36])));
    assert!(!checked_xp(&b, rail, [2, 36], false));
}

// The PC standings show the local player's HP on a single line. Other
// players have two shorter lines (HP and name). Never pick the first rank.
pub(super) fn desktop_health(b: &Pixels) -> Option<u16> {
    let (x, y, w, h) = Region(923, 143, 955, 750).bounds(b);
    let light = |u: usize, v: usize| {
        let [r, g, z] = rgb(b, x + u, y + v);
        r.min(g) > 188 && z > 128 && z.abs_diff(r) < 80
    };
    let row = |v| (0..w).filter(|&u| light(u, v)).nth(1).is_some();
    let mut found = None;
    let mut v = 0;
    while v < h {
        if !row(v) {
            v += 1;
            continue;
        }
        let a = v;
        while v < h && row(v) {
            v += 1;
        }
        let line = v - a;
        if !(15 * b.height..=21 * b.height).contains(&(1000 * line)) {
            continue;
        }
        // Require space both above and below the number, and two matching
        // edges. A missing or fused digit must not turn 48 into 4.
        let space = line / 2;
        if a < space || v + space > h || (a - space..a).chain(v..v + space).any(row) {
            continue;
        }
        let ink = |u: usize, t: usize| u.checked_sub(t / 4).is_some_and(|col| light(col, a + t));
        let digits = segment(w, line, 14 * b.height, 21 * b.height, false, ink);
        let first = digits.first()?.0;
        let last = digits.last()?.0;
        if last + line * 3 / 2 < w
            || first < line / 4
            || (0..first).any(|u| (0..line).filter(|&t| ink(u, t)).count() > line / 4)
        {
            return None;
        }
        if digits
            .windows(2)
            .any(|pair| (pair[1].0 - pair[0].0) * 5 > line * 6)
        {
            return None;
        }
        let hp = parse(&digits, 100)?;
        if found.replace(hp).is_some() {
            return None;
        }
    }
    found
}

pub(super) fn desktop_wallet(b: &Pixels, rail: Rail, e: &mut Economy) {
    e.gold = desktop_gold(b, rail, false);
    e.xp = desktop_xp(b, rail);
    let level = |x, z| Region(x, rail.line(-41, false), z, rail.line(-14, false));
    let shift = if rail.edge > 858 { 2 } else { 0 };
    // The level suffix touches the last digit, particularly at level 10.
    let a = digit(b, level(210 + shift, 217 + shift), 8, 21, 9)
        .filter(|n| *n > 0)
        .or_else(|| {
            let wide = level(208 + shift, 218 + shift);
            let fallback = |cut| parse(&run_digits(b, wide, 8, 21, cut), 9).filter(|n| *n > 0);
            let n = fallback(154)?;
            (fallback(122) == Some(n) || fallback(192) == Some(n)).then_some(n)
        });
    let z = digit(b, level(216 + shift, 222 + shift), 8, 21, 9);
    e.level = a.map(|n| if n == 1 && z == Some(0) { 10 } else { n });
}

pub(super) fn desktop_timer(b: &Pixels) -> Option<u16> {
    // The narrow end cap also contains an illuminated ring. Exclude it.
    let mut best = None;
    for cut in [160, 200, 205, 135] {
        let row = run_digits(b, DESKTOP_TIMER, 9, 24, cut);
        if let Some(n) = parse(&row, 99) {
            if n >= 10 {
                return Some(n);
            }
            best.get_or_insert(n);
        }
    }
    best
}

pub(super) fn desktop_stage(b: &Pixels) -> Option<String> {
    let left = [125, 164, 200]
        .into_iter()
        .find_map(|cut| parse(&run_digits(b, Region(402, 35, 411, 68), 9, 21, cut), 9))
        .or_else(|| digit(b, Region(403, 40, 410, 67), 9, 21, 9))?;
    let right = digit(b, Region(411, 35, 422, 68), 9, 21, 7)
        .or_else(|| digit(b, Region(412, 40, 419, 67), 9, 21, 7))?;
    // In the bold desktop font a 5 touches the hyphen. Check for
    // its flat top and open left stem before treating it as a 6.
    let right = if right == 6 && crate::viewport::wide(b.width, b.height) {
        let sample = |x, y| b.gray((b.width * x + 1280) / 2560, (b.height * y + 720) / 1440);
        if (66..=68).all(|y| sample(1057, y) > 159) && (77..=78).all(|y| sample(1057, y) < 105) {
            5
        } else {
            6
        }
    } else {
        right
    };
    (left > 0 && right > 0).then(|| format!("{left}-{right}"))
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
        level_held: false,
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

pub(super) fn blue_banner(b: &Pixels) -> bool {
    let count = (0..5)
        .flat_map(|i| (0..9).map(move |j| (i, j)))
        .filter(|(i, j)| {
            let [r, g, z] = rgb(
                b,
                b.width * (458 + 11 * j) / 1000,
                b.height * (115 + 7 * i) / 1000,
            );
            z > 128 && z.saturating_sub(r) > 65 && g.saturating_sub(r) > 24 && z > g
        })
        .count();
    count >= 24
}

#[test]
fn replay_needs_both_speed_controls() {
    for (width, height) in [(1280, 720), (1920, 1080), (2560, 1440)] {
        let mut data = vec![22u8; width * height * 4];
        let detects = |data: &[u8]| {
            let frame = Pixels {
                width,
                height,
                data,
                stride: width * 4,
                bgra: false,
            };
            let band = crate::viewport::Viewport::from((width, height)).shop_pixels(&frame);
            let hit = replay_controls(&frame);
            assert_eq!(replay_in_strip(&band, height), hit);
            hit
        };
        assert!(!detects(&data));
        let bar = |data: &mut [u8], x0: usize, y0: usize, x1: usize, y1: usize| {
            for y in height * y0 / 1000..height * y1 / 1000 {
                for x in width * x0 / 1000..width * x1 / 1000 {
                    let pos = 4 * (x + y * width);
                    data[pos..pos + 3].fill(213);
                }
            }
        };
        bar(&mut data, 110, 948, 123, 953);
        bar(&mut data, 184, 948, 197, 953);
        assert!(!detects(&data));
        bar(&mut data, 189, 940, 192, 961);
        assert!(detects(&data));
        bar(&mut data, 115, 940, 118, 961);
        assert!(!detects(&data));
    }
}

// PC replay, 16:9. When the timeline collapses, only a round play glyph
// inside a dark square remains. Check both the disc and the cut-out.
pub(super) fn replay_icon(b: &Pixels) -> bool {
    play_button(|x, y| b.gray((b.width * x + 1280) / 2560, (b.height * y + 720) / 1440))
}

// Both controls are inside the existing bottom 27% probe. A positive hit
// suspends live hints until a new full read classifies the scene.
pub(crate) fn replay_in_strip(b: &Pixels, full_height: usize) -> bool {
    let top = full_height * 730 / 1000;
    full_height >= 270
        && b.width >= 480
        && b.height == full_height - top
        && (speed_buttons(|x, y| b.gray(b.width * x / 1000, full_height * y / 1000 - top))
            || play_button(|x, y| {
                b.gray(
                    (b.width * x + 1280) / 2560,
                    (full_height * y + 720) / 1440 - top,
                )
            }))
}

fn play_button(at: impl Fn(usize, usize) -> u8) -> bool {
    if at(82, 1144) > 105 || at(71, 1144) < 148 || at(93, 1144) < 148 {
        return false;
    }
    let light = [
        (74, 1136),
        (84, 1134),
        (89, 1137),
        (73, 1150),
        (82, 1154),
        (92, 1148),
        (59, 1144),
        (103, 1144),
        (82, 1121),
        (82, 1166),
    ];
    let dark = [
        (51, 1144),
        (113, 1144),
        (82, 1111),
        (82, 1174),
        (78, 1142),
        (79, 1146),
        (64, 1144),
        (99, 1144),
    ];
    light.into_iter().filter(|&(x, y)| at(x, y) > 142).count() >= 8
        && dark.into_iter().filter(|&(x, y)| at(x, y) < 106).count() >= 7
}
