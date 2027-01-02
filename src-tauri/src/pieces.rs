use super::{readouts::rgb, Pixels};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;

#[path = "pieces/pc_stars.rs"]
mod pc_stars;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Piece {
    pub x: u16,
    pub y: u16,
    pub slot: Option<usize>,
    pub star: u8,
    // A transient preview for verification, never written to disk.
    pub preview: String,
    pub feature: Vec<u8>,
    pub name: Option<String>,
    pub confidence: u8,
    #[serde(skip)]
    pub recovered: bool,
    // Preserve the difference between a verified metal strip and a
    // reduced-size crest. Used only to tighten the local naming threshold.
    #[serde(skip)]
    pub contour_only: bool,
    // Two independently verified bars occupy this bench slot. Neither
    // portrait is safe to read, propagate, or offer for calibration.
    #[serde(skip)]
    pub overlap: bool,
}
impl Piece {
    pub fn direct_bar(&self) -> bool {
        !self.recovered && !self.overlap
    }

    fn mark_overlap(&mut self) {
        self.overlap = true;
        self.star = 0;
        self.contour_only = false;
        self.name = None;
        self.confidence = 0;
        self.preview.clear();
        self.feature.clear();
    }
}
fn green([r, g, b]: [u8; 3]) -> bool {
    g > 175 && g.saturating_sub(r) > 40 && g.saturating_sub(b) > 50
}
fn crop(b: &Pixels, cx: usize, cy: usize, bench: bool) -> (String, Vec<u8>) {
    let mut buf = [0u8; 40 * 48 * 3];
    let side = b.width * 56 / 1000;
    let height = if bench {
        b.height * 116 / 1000
    } else {
        b.height * 121 / 1000
    };
    let top = cy + b.height * 10 / 1000;
    for iy in 0..48 {
        for ix in 0..40 {
            let x = (cx - side / 2 + side * (ix * 2 + 1) / 80).min(b.width - 1);
            let y = (top + height * (iy * 2 + 1) / 96).min(b.height - 1);
            let start = (iy * 40 + ix) * 3;
            buf[start..start + 3].copy_from_slice(&rgb(b, x, y));
        }
    }
    // Local color and texture moments at 6x8 positions. Ignore the outside
    // tiles and the upper strip which may contain equipment and the star badge.
    let mut feature = Vec::with_capacity(192);
    for row in 0..8 {
        for col in 0..6 {
            let mut sums = [0u32; 4];
            for dy in 0..5 {
                for dx in 0..5 {
                    let i = ((5 + 5 * row + dy) * 40 + 5 + 5 * col + dx) * 3;
                    for k in 0..3 {
                        sums[k] += buf[i + k] as u32;
                    }
                    sums[3] += buf[i + 1].abs_diff(buf[i + 4]) as u32
                        + buf[i + 1].abs_diff(buf[i + 121]) as u32;
                }
            }
            feature.extend(sums.iter().map(|s| (s / 25).min(255) as u8));
        }
    }
    (STANDARD.encode(buf), feature)
}
// The PC client draws a narrow metal strip between the chevron and the
// health bar. Sampling the whole chevron also picks up the arena behind it.
fn strip_votes(b: &Pixels, x: usize, y: usize) -> [usize; 3] {
    let mut votes = [0_usize; 3];
    let rows = b.height * 5 / 1440;
    for v in y + 1..=y + rows {
        for u in x - b.width * 7 / 2560..x - b.width * 2 / 2560 {
            let [r, g, blue] = rgb(b, u, v);
            if r > 164 && g >= 147 && blue < 120 {
                votes[2] += 1;
            } else if r > 125 && r.saturating_sub(g) > 25 && g.saturating_sub(blue) > 18 {
                votes[0] += 1;
            } else if r > 105 && blue.saturating_sub(r) > 20 && g.saturating_sub(r) > 14 {
                votes[1] += 1;
            }
        }
    }
    votes
}

fn strip_winner(votes: [usize; 3], height: usize) -> Option<u8> {
    let rows = height * 5 / 1440;
    let best = (0..3).max_by_key(|&i| votes[i])?;
    (votes[best] >= rows.max(2) && votes[best] * 2 > votes.iter().sum::<usize>())
        .then_some(best as u8 + 1)
}

// The player's unsegmented health bar carries a navy square level plate.
// Require both features so a partly hidden star is still an unknown piece.
fn player_bar(b: &Pixels, x: usize, y: usize) -> bool {
    let u = |n| b.width * n / 2560;
    let v = |n| b.height * n / 1440;
    // The detector can start a few columns inside the bar when the
    // player is at the edge of the board or a detector box is clipped.
    let mut left = x;
    while x - left < u(28) && green(rgb(b, left - 1, y)) {
        left -= 1;
    }
    let x = left;
    let navy = |dx, dy| {
        let [r, g, z] = rgb(b, x - u(dx), y + v(dy));
        r < 24 && (18..=56).contains(&g) && z.saturating_sub(g) >= 9
    };
    navy(8, 2) && navy(22, 2) && navy(8, 5) && (x + 1..x + u(58)).all(|i| green(rgb(b, i, y)))
}

// A break between two health segments rules out a flat player bar.
// Compare sums over a few rows so one compressed scanline cannot decide.
fn even_bar(
    b: &Pixels,
    cols: std::ops::Range<usize>,
    y: usize,
    rows: usize,
    floor: usize,
    tolerance: usize,
) -> Option<(usize, usize)> {
    let mut min = usize::MAX;
    let mut max = 0;
    for col in cols {
        let sum = (y..y + rows)
            .map(|row| usize::from(rgb(b, col, row)[1]))
            .sum::<usize>();
        min = min.min(sum);
        max = max.max(sum);
        if min < floor * rows || max - min > tolerance * rows {
            return None;
        }
    }
    Some((min, max))
}

// A low-health player can leave just enough green for a recovery probe.
// Require the empty tail to start inside the usual unit bar and continue
// beyond it. Dark scenery past an otherwise full unit bar is not evidence.
fn short_player_bar(b: &Pixels, left: usize, y: usize) -> bool {
    let u = |n| b.width * n / 2560;
    let rows = b.height * 4 / 1440;
    let tail = left + u(62)..left + u(115);
    if tail.end > b.width
        || y + rows > b.height
        || even_bar(b, left + 2..left + u(36), y, rows, 175, 18).is_none()
    {
        return false;
    }
    let mut dark = 0;
    for row in y..y + rows {
        for col in tail.clone() {
            let [r, g, blue] = rgb(b, col, row);
            dark += usize::from(r < 65 && g < 82 && blue < 120);
        }
    }
    10 * dark >= 9 * rows * tail.len()
}

// On scaled PC frames the edges of the player's level plate blend into the
// arena. A bright digit in a dark square must still sit next to an even bar.
// The narrow gaps between a unit's HP segments rule out that interpretation.
fn scaled_player_plate(b: &Pixels, x: usize, y: usize, recovery: bool) -> bool {
    let u = |n| b.width * n / 2560;
    let v = |n| b.height * n / 1440;
    let mut left = x;
    // Recovery can enter the right half of a long bar. Follow only
    // continuous green back to the plate. Direct scans start at its edge.
    let reach = u(if recovery { 80 } else { 40 });
    while x - left < reach {
        let [r, g, z] = rgb(b, left - 1, y);
        if g < 160 || g.saturating_sub(r.max(z)) < 22 {
            break;
        }
        left -= 1;
    }
    let rows = v(6);
    // Only the longer, uniformly bright bar permits lighter plate corners.
    let flat = match even_bar(b, left + 2..left + u(60), y, rows, 175, 24) {
        Some((min, max)) => min >= 190 * rows && max - min <= 12 * rows,
        None if recovery && short_player_bar(b, left, y) => false,
        None => return false,
    };
    let mut dark = 0;
    let mut digit = 0;
    let mut total = 0;
    for row in y - v(5)..y + v(13) {
        for col in left - u(25)..left - u(3) {
            let [r, g, z] = rgb(b, col, row);
            dark += usize::from(r < 80 && g < 92 && z < 125);
            digit += usize::from(r > 55 && g > 90 && z > 80);
            total += 1;
        }
    }
    total > 0 && (3 * dark >= 2 * total || (flat && 5 * dark >= 3 * total)) && 12 * digit >= total
}

// A level-up flash can wash out the start of the player's bar. Check
// the digit and both navy sides before trying the longer, clear right end.
// A normal unit's bar ends before the far sample, even at full health.
fn flashing_plate(b: &Pixels, x: usize, y: usize) -> bool {
    let u = |n| b.width * n / 2560;
    let v = |n| b.height * n / 1440;
    let navy = |dx, dy| {
        let [r, g, blue] = rgb(b, x - u(dx), y + v(dy));
        r < 80 && g < 95 && blue < 130 && blue.saturating_sub(r) >= 20
    };
    if !green(rgb(b, x + u(101), y))
        || ![2, 5].into_iter().all(|dy| navy(22, dy) && navy(9, dy))
        || !(v(1)..=v(6)).any(|dy| b.gray(x - u(14), y + dy) >= 146)
    {
        return false;
    }
    even_bar(b, x + u(45)..x + u(102), y, v(4), 172, 18).is_some()
}

// A green movement marker can resemble a full bar at one scan line. It has
// no top border: the same solid green extends well above it.
fn continuous_glow(b: &Pixels, x: usize, y: usize) -> bool {
    let rows = b.height * 6 / 1440;
    let left = x + b.width * 4 / 2560;
    let right = x + b.width * 60 / 2560;
    for row in y - rows..y {
        let hits = (left..right)
            .filter(|&col| {
                let [r, g, z] = rgb(b, col, row);
                g > 172 && g.saturating_sub(r.max(z)) > 60
            })
            .count();
        if 10 * hits < 9 * (right - left) {
            return false;
        }
    }
    rows != 0 && right > left
}

fn decoration(b: &Pixels, x: usize, y: usize, recovery: bool) -> bool {
    if player_bar(b, x, y) {
        return true;
    }
    if b.width < 1280 || b.height < 720 {
        return false;
    }
    if scaled_player_plate(b, x, y, recovery) || flashing_plate(b, x, y) || continuous_glow(b, x, y)
    {
        return true;
    }
    // The same HP bar will be visited again one scan line lower. Align a
    // second probe with its upper edge so the skipped plate cannot reappear.
    let mut top = y;
    while y - top < b.height * 8 / 1440 && green(rgb(b, x, top - 1)) {
        top -= 1;
    }
    top < y
        && (player_bar(b, x, top)
            || scaled_player_plate(b, x, top, recovery)
            || flashing_plate(b, x, top))
}

fn badge(b: &Pixels, x: usize, y: usize) -> Option<u8> {
    let a = b.width * 10 / 1000;
    let mut count = [0usize; 4];
    for v in y - a / 3..=y + a / 3 {
        for u in x - a..x - (a / 7) {
            let [r, g, z] = rgb(b, u, v);
            if r > 145 && g >= 152 && z < 114 {
                count[3] += 1
            } else if r > 111 && r.saturating_sub(g) > 26 && g.saturating_sub(z) > 12 {
                count[1] += 1
            } else if z > 142 && z.saturating_sub(r) > 26 && g > 95 {
                count[2] += 1
            } else if z.saturating_sub(r) > 18 && z < 149 && z > g {
                count[0] += 1
            }
        }
    }
    if count[0] > a * a / 5 && count[2] < a * a / 13 {
        return None;
    }
    let star = (1..4).max_by_key(|i| count[*i])?;
    (count[star] * 36 > a * a).then_some(star as u8)
}
pub(super) enum BarStyle {
    Classic,
    CompactPc,
    Desktop,
}

pub(super) fn detect(b: &Pixels, style: BarStyle) -> Vec<Piece> {
    let pc = !matches!(style, BarStyle::Classic);
    let desktop = matches!(style, BarStyle::Desktop);
    let w = b.width;
    let h = b.height;
    let dx = (w / 1250).max(1);
    let dy = (h / 650).max(1);
    let (left, right) = (w * 20 / 100, w * 80 / 100);
    let mut bars: Vec<(usize, usize, u8, bool)> = vec![];
    for y in (h * 114 / 1000..h * 70 / 100).step_by(dy) {
        let mut x = left;
        while x < right {
            if !green(rgb(b, x, y)) {
                x += dx;
                continue;
            }
            let start = x;
            let mut end = start;
            let mut hits = 0;
            while x < right && x - end <= w * 2 / 1000 + dx {
                if green(rgb(b, x, y)) {
                    hits += 1;
                    end = x;
                }
                x += dx;
            }
            let width = end - start + dx;
            if !(w * 28 / 1000..=w * 51 / 1000).contains(&width) || hits * dx * 4 < width * 3 {
                continue;
            }
            let cx = (start + end) / 2;
            if bars
                .iter()
                .any(|&(a, b, ..)| a.abs_diff(cx) < w / 50 && b.abs_diff(y) < h / 54)
            {
                continue;
            }
            let border = h * 8 / 1000;
            let dark = (1..10)
                .filter(|i| {
                    let u = start + width * i / 10;
                    b.gray(u, y + border) < 112 || b.gray(u, y + border * 2 / 3) < 85
                })
                .count();
            if dark < 7 {
                continue;
            }
            let mut votes = [0; 3];
            let mark = if desktop && w >= 1280 && h >= 720 {
                if decoration(b, start, y, false) {
                    continue;
                }
                votes = strip_votes(b, start, y);
                strip_winner(votes, h)
            } else {
                badge(b, start, y)
            };
            if mark.is_none() {
                if !pc {
                    continue;
                }
                if width * 1000 > w * 36 || width * 1000 < w * 30 || dark < 8 {
                    continue;
                }
                // Resampling blends the thin top border into the background.
                let (dy, limit) = if h < 1080 {
                    (2, 116)
                } else {
                    (border / 2, 104)
                };
                let above = (1..10)
                    .filter(|i| b.gray(start + width * i / 10, y - dy) < limit)
                    .count();
                if above < 7 {
                    continue;
                }
            }
            let star = if desktop {
                pc_stars::verified(b, start, y, votes, mark)
            } else {
                mark.unwrap_or(0)
            };
            let contour_only = desktop
                && star == 0
                && mark.is_none()
                && pc_stars::faint_bronze(b, start, y, votes);
            bars.push((cx, y, star, contour_only));
            if bars.len() >= 24 {
                return vec![];
            }
        }
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut used = [None::<usize>; 9];
    for (x, y, star, contour_only) in bars {
        let slot = if y >= h * 605 / 1000 {
            let j = ((x as f32 / w as f32 - 0.261) / 0.0588).round();
            if !(0.0..=8.0).contains(&j) {
                continue;
            }
            let slot = j as usize;
            if let Some(index) = used[slot] {
                // Scan order favours the higher (often dragged) unit. A
                // second bar is evidence even if its crest is obscured.
                if desktop {
                    pieces[index].mark_overlap();
                }
                continue;
            }
            used[slot] = Some(pieces.len());
            Some(slot)
        } else {
            None
        };
        let (preview, feature) = crop(b, x, y, slot.is_some());
        pieces.push(Piece {
            x: (x * 1000 / w) as u16,
            y: (y * 1000 / h) as u16,
            slot,
            star: if contour_only { 1 } else { star },
            preview,
            feature,
            name: None,
            confidence: 0,
            recovered: false,
            contour_only,
            overlap: false,
        });
    }
    pieces.sort_by_key(|p| (p.slot.map(|i| i + 1).unwrap_or(0), p.x));
    pieces
}

// Count high-contrast strokes before invoking OCR on a moving playfield.
pub fn has_labels(b: &Pixels) -> bool {
    let step = (b.width / 1100).max(1);
    for y in (b.height / 4..b.height * 79 / 100).step_by(step * 2) {
        let mut transitions = 0;
        let mut last = 0;
        for x in (b.width / 5..b.width * 4 / 5).step_by(step) {
            let g = b.gray(x, y);
            if g > 195 && last < 88 {
                transitions += 1;
            }
            if x % (step * 50) < step {
                transitions = 0;
            }
            if transitions > 5 {
                return true;
            }
            last = g;
        }
    }
    false
}
// Three titles share a common baseline. One may be long or dim.
pub fn titles_visible(b: &Pixels) -> bool {
    [237, 500, 763]
        .into_iter()
        .filter(|&cx| {
            let mut bright = 0;
            for y in (b.height * 345 / 1000..b.height * 374 / 1000).step_by((b.height / 440).max(1))
            {
                for x in (b.width * (cx - 58) / 1000..b.width * (cx + 58) / 1000)
                    .step_by((b.width / 800).max(1))
                {
                    let [r, g, z] = rgb(b, x, y);
                    if r > 205 && g > 200 && z > 158 {
                        bright += 1;
                    }
                }
            }
            (8..435).contains(&bright)
        })
        .count()
        >= 2
}

pub fn pc_titles(b: &Pixels) -> bool {
    // Text on all cards occupies the same horizontal band, even when the
    // shop or a dimmed wallet remains visible behind an augment panel.
    let step = (b.width / 850).max(1);
    (b.height * 32 / 100..b.height * 63 / 100)
        .step_by(step * 2)
        .any(|y| {
            [277, 500, 723].into_iter().all(|x| {
                let left = b.width * (x - 81) / 1000;
                let right = b.width * (x + 81) / 1000;
                (left..right)
                    .step_by(step)
                    .filter(|&u| b.gray(u, y) > 192)
                    .take(6)
                    .count()
                    >= 6
            })
        })
}

// Two thin, bordered enemy health bars in the upper playfield. This cue
// changes scheduling only and never identifies a unit on the player's side.
pub fn enemy_bars(b: &Pixels) -> bool {
    let (w, h) = (b.width, b.height);
    let step = (w / 640).max(1);
    let red = |x, y| {
        let [r, g, z] = rgb(b, x, y);
        r > 163 && r.saturating_sub(g) > 83 && r.saturating_sub(z) > 65
    };
    let mut first: Option<(usize, usize)> = None;
    let gap = (h / 120).max(3);
    for y in (h / 8..h * 47 / 100).step_by((h / 480).max(1)) {
        let mut x = w / 4;
        while x < w * 3 / 4 {
            if !red(x, y) {
                x += step;
                continue;
            }
            let start = x;
            let mut hits = 0;
            while x < w * 3 / 4 && (red(x, y) || red(x + step, y)) {
                hits += usize::from(red(x, y));
                x += step;
            }
            if !(w / 45..=w / 19).contains(&(x - start)) || hits * step * 4 < (x - start) * 3 {
                continue;
            }
            if (1..9)
                .filter(|i| {
                    let p = start + (x - start) * i / 9;
                    b.gray(p, y + gap) < 112 && !red(p, y - gap) && !red(p, y + gap)
                })
                .count()
                < 6
            {
                continue;
            }
            if first.is_some_and(|(a, c)| start.abs_diff(a) > w / 28 || y.abs_diff(c) > h / 30) {
                return true;
            }
            first = Some((start, y));
        }
    }
    false
}

#[test]
fn enemy_bars_need_two_distinct_signals() {
    let mut data = vec![0; 1280 * 720 * 4];
    for x in [420, 680] {
        for y in 172..176 {
            for col in x..x + 47 {
                data[(y * 1280 + col) * 4] = 237;
            }
        }
        assert_eq!(
            enemy_bars(&Pixels {
                data: &data,
                stride: 1280 * 4,
                width: 1280,
                height: 720,
                bgra: false
            }),
            x == 680
        );
    }
}

// A cross-season detector sees enemies, summons and decorations too. Require an
// independent friendly bar with a dark base and never infer a star or identity.
pub(super) fn recover(b: &Pixels, pieces: &mut Vec<Piece>, boxes: &[super::vision::Detection]) {
    let (w, h) = (b.width, b.height);
    for d in boxes {
        if d.score < 0.62
            || !(0.21..0.79).contains(&d.cx)
            || !(0.25..0.76).contains(&d.cy)
            || !(0.018..0.12).contains(&d.w)
            || !(0.035..0.21).contains(&d.h)
            || pieces.len() >= 18
        {
            continue;
        }
        let x = (d.cx * w as f32) as usize;
        let mut best = None;
        let mut rank = 0;
        let top = ((d.cy - d.h / 2. - 0.037).max(0.15) * h as f32) as usize;
        let bottom = ((d.cy - d.h / 2. + 0.023).min(0.695) * h as f32) as usize;
        let step = (w / 850).max(1);
        for y in (top..bottom).step_by((h / 850).max(1)) {
            let mut first = w;
            let mut last = 0;
            let mut hits = 0;
            for u in (x - w / 40..x + w / 40).step_by(step) {
                if green(rgb(b, u, y)) && b.gray(u, y + h / 125) < 113 {
                    first = first.min(u);
                    last = u;
                    hits += 1;
                }
            }
            if hits > rank
                && hits * step >= w / 62
                && last - first < w / 23
                && hits * step * 2 > last - first
                && !decoration(b, first, y, true)
            {
                best = Some(((first + last) / 2, y));
                rank = hits;
            }
        }
        let Some((cx, y)) = best else { continue };
        let (nx, ny) = ((cx * 1000 / w) as u16, (y * 1000 / h) as u16);
        if pieces
            .iter()
            .any(|p| p.x.abs_diff(nx) < 34 && p.y.abs_diff(ny) < 40)
        {
            continue;
        }
        let slot = if ny >= 605 {
            let index = ((nx as f32 - 261.) / 58.8).round();
            if !(0.0..=8.0).contains(&index)
                || pieces.iter().any(|p| p.slot == Some(index as usize))
            {
                continue;
            }
            Some(index as usize)
        } else {
            None
        };
        let (preview, feature) = crop(b, cx, y, slot.is_some());
        pieces.push(Piece {
            x: nx,
            y: ny,
            slot,
            star: 0,
            preview,
            feature,
            name: None,
            confidence: 0,
            recovered: true,
            contour_only: false,
            overlap: false,
        });
    }
    pieces.sort_by_key(|p| (p.slot.map(|i| i + 1).unwrap_or(0), p.x));
}

#[test]
fn pc_overlapping_bench_bars_keep_one_unreadable_slot_until_the_drag_clears() {
    for (width, height) in [(1280, 720), (1920, 1080), (2560, 1440)] {
        let mut data = vec![0u8; width * height * 4];
        let paint = |data: &mut [u8], x: usize, y: usize, colour: [u8; 3]| {
            for row in height * y / 1000..height * (y + 4) / 1000 {
                for col in width * (x - 16) / 1000..width * (x + 16) / 1000 {
                    let i = (width * row + col) * 4;
                    data[i..i + 3].copy_from_slice(&colour);
                }
            }
        };
        let scan = |data: &[u8]| {
            detect(
                &Pixels {
                    data,
                    width,
                    height,
                    stride: width * 4,
                    bgra: false,
                },
                BarStyle::Desktop,
            )
        };
        let green = [127, 227, 109];
        paint(&mut data, 614, 638, green);
        paint(&mut data, 686, 638, green);
        let idle = scan(&data);
        assert_eq!(idle.len(), 2);
        assert!(idle.iter().all(|p| p.direct_bar() && !p.preview.is_empty()));
        // The higher bar is closer to the cell centre. Neither scan order
        // nor distance can settle which unit is stationary.
        paint(&mut data, 661, 617, green);
        let dragged = scan(&data);
        assert_eq!(dragged.len(), 2);
        assert_eq!(dragged[0], idle[0]);
        let p = &dragged[1];
        assert_eq!(p.slot, Some(7));
        assert!(p.overlap && !p.direct_bar() && !p.recovered);
        assert!(p.name.is_none() && p.confidence == 0 && p.star == 0);
        assert!(p.preview.is_empty() && p.feature.is_empty());
        paint(&mut data, 661, 617, [0; 3]);
        assert_eq!(scan(&data), idle);
    }
}

#[test]
fn pc_recovery_rejects_short_player_bars_but_keeps_clipped_units() {
    for (width, height) in [
        (1280, 720),
        (1366, 768),
        (1920, 1080),
        (2560, 1440),
        (3840, 2160),
    ] {
        let u = |n| width * n / 2560;
        let v = |n| height * n / 1440;
        for ny in [444, 624] {
            let (x, y) = (width / 2 - u(26), height * ny / 1000);
            let mut data = vec![0u8; width * height * 4];
            let paint = |data: &mut [u8],
                         cols: std::ops::Range<usize>,
                         rows: std::ops::Range<usize>,
                         color: [u8; 3]| {
                for row in rows {
                    for col in cols.clone() {
                        let i = (width * row + col) * 4;
                        data[i..i + 3].copy_from_slice(&color);
                    }
                }
            };
            let probe_at = |data: &[u8], cx| {
                let b = Pixels {
                    data,
                    width,
                    height,
                    stride: width * 4,
                    bgra: false,
                };
                let mut pieces = Vec::new();
                let d = super::vision::Detection {
                    cx,
                    cy: ny as f32 / 1000. + 0.065,
                    w: 0.055,
                    h: 0.13,
                    score: 0.8,
                };
                recover(&b, &mut pieces, &[d]);
                pieces
            };
            let probe = |data: &[u8]| probe_at(data, 0.5);
            let bar = y..y + v(8);
            let green = [121, 231, 99];
            let dark = [34, 48, 67];
            paint(&mut data, x..x + u(52), bar.clone(), green);
            paint(&mut data, x - u(26)..x, y - v(6)..y + v(14), dark);
            // Without the level digit, neither an empty tail nor a dark
            // patch beside a partly visible unit is enough to veto it.
            let restored = probe(&data);
            assert_eq!(restored.len(), 1);
            assert_eq!(restored[0].slot.is_some(), ny >= 605);
            assert!(restored[0].recovered && restored[0].star == 0 && restored[0].name.is_none());
            paint(
                &mut data,
                x - u(17)..x - u(11),
                y - v(1)..y + v(9),
                [136, 155, 163],
            );
            // Lower rows of the same plate must not win the next probe.
            assert!(probe(&data).is_empty(), "{width} at {ny}");
            // A segmented unit bar on the same dark background survives.
            paint(&mut data, x + u(20)..x + u(23), bar.clone(), dark);
            assert_eq!(probe(&data).len(), 1);
            paint(&mut data, x + u(20)..x + u(23), bar.clone(), green);
            // A full unit bar with a thin late gap and a dark arena past
            // its end must not be confused with a long empty tail.
            paint(&mut data, x + u(55)..x + u(82), bar.clone(), green);
            assert_eq!(probe(&data).len(), 1);
            // A shorter dark strip followed by a bright arena is not enough.
            paint(&mut data, x + u(55)..x + u(82), bar.clone(), dark);
            paint(
                &mut data,
                x + u(90)..x + u(115),
                bar.clone(),
                [124, 134, 90],
            );
            assert_eq!(probe(&data).len(), 1);

            // A box around the right half starts ~65 reference pixels
            // into the bar. Recover must find the actual plate to its left.
            paint(&mut data, x..x + u(116), bar.clone(), green);
            assert!(probe_at(&data, 0.54).is_empty(), "{width} at {ny}");
            // A real break stops the search, even with a digit behind it.
            paint(&mut data, x + u(25)..x + u(28), bar, dark);
            assert_eq!(probe_at(&data, 0.54).len(), 1);
        }
    }
}

#[test]
fn pc_star_strip_and_player_plate() {
    let (width, height) = (2560, 1440);
    // Only the scan lines used by these local detectors need backing pixels.
    let mut bytes = vec![0u8; width * 4 * 30];
    let paint = |image: &mut [u8], x0: usize, x1: usize, color: [u8; 3]| {
        for y in 10..=18 {
            for x in x0..x1 {
                let i: usize = (width * y + x) * 4;
                image[i..i + 3].copy_from_slice(&color);
            }
        }
    };
    let inspect = |image: &[u8], x| {
        let b = Pixels {
            data: image,
            width,
            height,
            stride: width * 4,
            bgra: false,
        };
        (
            strip_winner(strip_votes(&b, x, 10), height),
            player_bar(&b, x, 10),
        )
    };
    // A green arena and a brightly colored plant flank the thin badge.
    paint(&mut bytes, 470, 495, [115, 185, 245]);
    paint(&mut bytes, 501, 585, [112, 227, 85]);
    for (rgb, star) in [
        ([184, 125, 63], 1),
        ([174, 222, 235], 2),
        ([246, 195, 54], 3),
    ] {
        paint(&mut bytes, 496, 498, rgb);
        assert_eq!(inspect(&bytes, 501), (Some(star), false));
        assert_eq!(inspect(&bytes, 502), (Some(star), false));
    }
    paint(&mut bytes, 472, 501, [2, 28, 44]);
    assert_eq!(inspect(&bytes, 501), (None, true));
    assert!(inspect(&bytes, 513).1);
    paint(&mut bytes, 538, 540, [10, 29, 38]);
    assert!(!inspect(&bytes, 501).1);
}

#[test]
fn pc_scaled_level_plate_and_movement_marker_are_not_units() {
    for (width, height) in [(1280, 720), (1920, 1080), (2560, 1440)] {
        let (x, y) = (width / 3, height / 3);
        let u = |n| width * n / 2560;
        let v = |n| height * n / 1440;
        let mut bytes = vec![0u8; width * height * 4];
        let paint = |data: &mut [u8],
                     xs: std::ops::Range<usize>,
                     ys: std::ops::Range<usize>,
                     rgb: [u8; 3]| {
            for row in ys {
                for col in xs.clone() {
                    let i = (width * row + col) * 4;
                    data[i..i + 3].copy_from_slice(&rgb);
                }
            }
        };
        let probe = |data: &[u8], offset| {
            let src = Pixels {
                data,
                width,
                height,
                stride: width * 4,
                bgra: false,
            };
            (
                decoration(&src, x + offset, y, false),
                detect(&src, BarStyle::Desktop),
            )
        };
        let bar = |data: &mut [u8]| paint(data, x..x + u(82), y..y + v(7), [127, 227, 109]);
        bar(&mut bytes);
        // A partly covered star or dark arena alone cannot erase a unit.
        assert!(!probe(&bytes, 0).0);
        paint(&mut bytes, x - u(26)..x, y - v(6)..y + v(14), [43, 65, 70]);
        assert!(!probe(&bytes, 0).0);
        // Compression can shift the navy background and blur the digit.
        paint(
            &mut bytes,
            x - u(17)..x - u(11),
            y - v(1)..y + v(9),
            [136, 155, 163],
        );
        let (player, pieces) = probe(&bytes, 0);
        assert!(player && pieces.is_empty());
        assert!(probe(&bytes, u(30)).0);
        paint(&mut bytes, x + u(35)..x + u(38), y..y + v(7), [22, 54, 57]);
        let (player, pieces) = probe(&bytes, 0);
        assert!(!player);
        assert_eq!(pieces.len(), 1);

        // The level-up flash disrupts the left part of a long bar.
        bytes.fill(0);
        bar(&mut bytes);
        paint(&mut bytes, x - u(25)..x, y..y + v(8), [44, 64, 92]);
        paint(
            &mut bytes,
            x - u(16)..x - u(12),
            y..y + v(7),
            [180, 193, 214],
        );
        paint(
            &mut bytes,
            x + u(7)..x + u(14),
            y..y + v(7),
            [193, 255, 171],
        );
        // A normal length bar and a gap in the right half both veto the match.
        assert!(!probe(&bytes, 0).0);
        paint(
            &mut bytes,
            x + u(82)..x + u(110),
            y..y + v(7),
            [127, 227, 109],
        );
        assert!(probe(&bytes, 0).0);
        paint(&mut bytes, x + u(68)..x + u(70), y..y + v(7), [7, 45, 59]);
        assert!(!probe(&bytes, 0).0);

        bytes.fill(0);
        bar(&mut bytes);
        paint(
            &mut bytes,
            x - u(7)..x - u(2),
            y + 1..y + v(6),
            [186, 127, 65],
        );
        assert_eq!(probe(&bytes, 0).1.len(), 1);
        paint(&mut bytes, x..x + u(64), y - v(8)..y, [97, 246, 77]);
        assert!(probe(&bytes, 0).0);
        // A dark border between the marker and a real bar must keep it.
        paint(&mut bytes, x..x + u(64), y - 1..y, [12, 19, 23]);
        assert!(!probe(&bytes, 0).0);
    }
}
