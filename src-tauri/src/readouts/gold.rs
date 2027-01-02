//! PC gold counter. Never infer a missing column from the previous wallet.
use super::{glyph, parse, rgb, run_digits, white, Pixels, Rail, Region};

pub(super) fn desktop_gold(b: &Pixels, rail: Rail, band: bool) -> Option<u16> {
    // Keep the bright glint above the wallet and the lower rim out of the
    // digit components. A joined glint can otherwise hide the units column.
    let r = Region(541, rail.line(-34, band), 564, rail.line(-15, band));
    if cursor_on_counter(b, r) {
        return None;
    }
    let (min, max) = if band { (31, 65) } else { (8, 18) };
    let cuts = if b.width < 1920 {
        [132, 142, 125, 145, 155]
    } else {
        [164, 143, 184, 155, 172]
    };
    let mut seen = [None; 5];
    for (i, cut) in cuts.into_iter().enumerate() {
        let mut digits = run_digits(b, r, min, max, cut);
        if b.width < 1600 && digits.len() < 2 {
            if let Some(pair) = split_wallet(b, r, cut) {
                digits = pair;
            }
        }
        // At low resolution a thin curved digit can lose its middle; 1 has
        // no gaps in its stem. Reject clipped columns before voting.
        if b.width < 1600 && !intact_ones(b, r, cut, &digits) {
            continue;
        }
        seen[i] = wallet_number(&digits, b.width, rail.edge);
        if i == 3 && seen[0].is_some() && seen[..4].iter().all(|n| n == &seen[0]) {
            return seen[0];
        }
    }
    // Avoid resolving a disagreement by read order, including at 1080p.
    // One stray result is tolerated only if all four other readings agree.
    let count = |n| seen.iter().filter(|&&c| c == Some(n)).count();
    seen.into_iter()
        .flatten()
        .find(|&n| count(n) >= 4 || (count(n) >= 2 && seen.iter().flatten().all(|&v| v == n)))
}

// The blue pointer can cut a loop in a white digit, e.g. turn 0 into 6.
// Require several saturated pixels in the counter before abstaining.
fn cursor_on_counter(b: &Pixels, r: Region) -> bool {
    let (x, y, w, h) = r.bounds(b);
    let threshold = (w * h / 60).max(5);
    let mut count = 0;
    for v in y..y + h {
        for u in x..x + w {
            let [red, green, blue] = rgb(b, u, v);
            if blue >= 145 && blue.saturating_sub(red) >= 38 && green.saturating_sub(red) >= 18 {
                count += 1;
                if count >= threshold {
                    return true;
                }
            }
        }
    }
    false
}

fn intact_ones(b: &Pixels, r: Region, cut: u8, digits: &[(usize, u16)]) -> bool {
    let (x, y, w, h) = r.bounds(b);
    digits.iter().all(|&(start, n)| {
        if n != 1 {
            return true;
        }
        let mut active = false;
        let mut ended = false;
        let mut count = 0;
        let mut extent = 0;
        for j in 0..h {
            let width = (start..(start + (b.width * 5 / 1000)).min(w))
                .filter(|&u| white(b, x + u, y + j, cut))
                .count();
            if width > 0 {
                if ended {
                    return false;
                }
                active = true;
                count += width;
                extent += 1;
            } else if active {
                ended = true;
            }
        }
        // A 1 occupies a narrower strip than a clipped loop or a diagonal.
        extent > 0 && count * 10000 < extent * b.width * 23
    })
}

// The two digits can touch at 720p. Only split ink spanning two character
// cells, then require two independent glyph matches at the normal pitch.
fn split_wallet(b: &Pixels, r: Region, cut: u8) -> Option<Vec<(usize, u16)>> {
    let (x, y, w, h) = r.bounds(b);
    let light = |u, v| white(b, x + u, y + v, cut);
    let active = |u| (0..h).filter(|&v| light(u, v)).count() >= 2;
    let l = (0..w).find(|&u| active(u))?;
    let r = (l..w).rfind(|&u| active(u))? + 1;
    if !((b.width * 8 + 500) / 1000..=b.width * 12 / 1000).contains(&(r - l)) {
        return None;
    }
    let m = (l + r).div_ceil(2);
    let read = |a: usize, z: usize| {
        let on = |v| (a..z).any(|u| light(u, v));
        let y = (0..h).find(|&v| on(v))?;
        let last = (y..h).rfind(|&v| on(v))? + 1;
        if !(b.width * 5..=b.width * 9).contains(&((last - y) * 1000)) {
            return None;
        }
        glyph(z - a, last - y, |u, v| light(a + u, y + v))
    };
    Some(vec![(l, read(l, m)?), (m, read(m, r)?)])
}

fn wallet_number(digits: &[(usize, u16)], width: usize, edge: u16) -> Option<u16> {
    let value = parse(digits, 999)?;
    // Positions within the wallet in ten-thousandths of client width. In
    // this centred label one more digit moves the left edge half a pitch.
    // The compact PC layout is shifted right, and a leading 1 is narrower.
    let compact = if edge > 858 { 26 } else { 0 };
    let leading = if digits[0].1 == 1 { 8 } else { 0 };
    // The smaller HUD shifts centred digits slightly to the left even at
    // 1080p. Keep the units column of a two-digit price outside this range.
    let inset = match (width, digits.len(), edge) {
        (..=1366, 1, _) => 6,
        (_, 1, 852..=858) => 9,
        _ => 0,
    };
    let expected = 85 + compact + leading - 27 * digits.len() - inset;
    if digits.len() == 3 {
        // A sparkle after the units place can also look like a 1. Check
        // the overall advance before accepting all three components.
        let span = (digits[2].0 - digits[0].0) * 10000 / width;
        if !(88..=120).contains(&span) {
            return None;
        }
    }
    let start = (digits[0].0 * 10000 + width / 2) / width;
    let spaced = digits.windows(2).all(|pair| {
        let advance = (pair[1].0 - pair[0].0) * 10000 / width;
        (32..=80).contains(&advance)
    });
    let tolerance = match (width <= 1366, digits.len()) {
        (true, 1) => 11,
        (true, _) => 18,
        _ => 13,
    };
    (start.abs_diff(expected) <= tolerance && spaced).then_some(value)
}

#[cfg(test)]
#[test]
fn pc_gold_needs_centred_digits_at_wallet_spacing() {
    assert_eq!(wallet_number(&[(12, 7)], 1920, 849), Some(7));
    assert_eq!(wallet_number(&[(6, 3), (17, 4)], 1920, 849), Some(34));
    assert_eq!(
        wallet_number(&[(4, 1), (16, 0), (30, 9)], 2560, 849),
        Some(109)
    );
    assert_eq!(wallet_number(&[(14, 5), (26, 0)], 2301, 868), Some(50));
    assert_eq!(wallet_number(&[(4, 6), (11, 3)], 1280, 849), Some(63));
    // First digit hidden, last digit joined to a star, or a third fragment.
    assert_eq!(wallet_number(&[(17, 4)], 1920, 849), None);
    assert_eq!(wallet_number(&[(6, 3)], 1920, 849), None);
    assert_eq!(wallet_number(&[(6, 3), (17, 4), (39, 7)], 1920, 849), None);
    assert_eq!(wallet_number(&[(3, 1), (13, 2), (35, 7)], 1920, 849), None);
    assert_eq!(wallet_number(&[], 1920, 849), None);
    assert_eq!(wallet_number(&[(2, 8), (9, 6)], 1280, 853), Some(86));
    assert_eq!(wallet_number(&[(9, 6)], 1280, 853), None);
    assert_eq!(wallet_number(&[(4, 1), (14, 0), (28, 1)], 1920, 853), None);
    assert_eq!(wallet_number(&[(8, 5)], 1920, 854), Some(5));
    assert_eq!(wallet_number(&[(10, 1)], 1920, 854), Some(1));
    assert_eq!(wallet_number(&[(6, 6)], 1280, 853), Some(6));
    assert_eq!(wallet_number(&[(7, 1)], 1280, 853), Some(1));
}

#[cfg(test)]
#[test]
fn small_pc_wallet_reads_touching_pair_and_rejects_broken_stem() {
    // At 720p the two anti-aliased columns can share a continuous run.
    // Exercise both the cropped and the full-height coordinate transforms.
    let (width, height) = (1280, 720);
    let stride = width * 4 + 8;
    let rail = Rail {
        top: 614,
        edge: 853,
        centers: [0; 5],
    };
    let mut data = vec![0u8; stride * height];
    let write = |bytes: &mut [u8], x: usize, y: usize, light: bool| {
        let start = (592 + y) * stride + (width * 541 / 1000 + x) * 4;
        bytes[start..start + 3].fill(if light { 220 } else { 0 });
    };
    for (row, pattern) in [
        ".####....##.",
        "##..##..###.",
        "##..##..###.",
        ".####..#.##.",
        "##..####.##.",
        "##..########",
        "##..##...##.",
        ".####....##.",
    ]
    .iter()
    .enumerate()
    {
        for (u, ch) in pattern.bytes().enumerate() {
            write(&mut data, 4 + u, row, ch == b'#');
        }
    }
    let wallet = |pixels: &[u8], band: bool| {
        let top = if band { height * 730 / 1000 } else { 0 };
        desktop_gold(
            &Pixels {
                data: &pixels[top * stride..],
                width,
                height: height - top,
                stride,
                bgra: band,
            },
            rail,
            band,
        )
    };
    for band in [false, true] {
        assert_eq!(wallet(&data, band), Some(84));
    }
    for row in 0..7 {
        let start = (592 + row) * stride + (width * 541 / 1000 + 13) * 4;
        data[start..start + 3].copy_from_slice(&[80, 150, 210]);
    }
    assert_eq!(wallet(&data, false), None);
    data.fill(0);
    for row in 0..8 {
        for x in 8..10 {
            write(&mut data, x, row, true);
        }
    }
    let stem = |data: &[u8]| {
        intact_ones(
            &Pixels {
                data,
                width,
                height,
                stride,
                bgra: false,
            },
            Region(541, 819, 564, 838),
            144,
            &[(8, 1)],
        )
    };
    assert!(stem(&data));
    for x in 8..10 {
        write(&mut data, x, 4, false);
    }
    assert!(!stem(&data));
    assert_eq!(wallet(&data, false), None);
    assert_eq!(wallet(&data, true), None);
}
