//! Local five-slot reader. Preserve holes and duplicates here, deduplicate only
//! when converting to the roster ranker's shop list.
use super::{normalize, readouts, Line, Pixels, Reader, Region};
use anyhow::Result;
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Strip {
    pub ids: [Option<String>; 5],
    pub pc: bool,
    pub gold: Option<u16>,
}
impl Strip {
    pub fn names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for id in self.ids.iter().flatten() {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
    }
}
fn grid(pc: bool) -> (usize, usize) {
    if pc {
        (290, 106)
    } else {
        (255, 122)
    }
}
pub fn center(pc: bool, i: usize) -> usize {
    let (start, pitch) = grid(pc);
    start + pitch * i + pitch / 2
}
#[derive(Default)]
pub struct Shop {
    size: (usize, usize, bool),
    last: Vec<u8>,
    strip: Strip,
    // Reuse known lettering after rolling back into a previous shop.
    known: VecDeque<(Vec<u8>, [Option<String>; 5])>,
    glyphs: VecDeque<(Vec<u8>, String)>,
}
fn similar(a: &[u8], b: &[u8]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter()
            .zip(b)
            .filter(|(a, b)| a.abs_diff(**b) > 32)
            .take(5)
            .count()
            < 5
}
pub(super) fn parse(
    lines: &[Line],
    area: Region,
    scale: usize,
    pc: bool,
    keys: &[(String, String)],
    out: &mut Strip,
) {
    let (start, pitch) = grid(pc);
    for l in lines {
        let x = area.0 as usize + (l.x * 1000. / scale as f32).round() as usize;
        if x + 16 < start || x >= start + 5 * pitch {
            continue;
        }
        let i = (x + 16 - start) / pitch;
        if i >= 5 || x > start + i * pitch + pitch / 2 {
            continue;
        }
        let text =
            normalize(&l.s).replace(|c: char| c.is_ascii_digit() || "★☆币￥$".contains(c), "");
        let Some((_, id)) = keys.iter().find(|(k, _)| &text == k) else {
            continue;
        };
        out.ids[i].get_or_insert_with(|| id.clone());
    }
}
// Keep only a bounded set of binary name masks. Tight crop permits reuse in a
// different slot. Match exactly, never guess from a similar portrait or price.
fn glyph(b: &Pixels, pc: bool, i: usize) -> Vec<u8> {
    let (start, pitch) = grid(pc);
    let x = start + i * pitch;
    let (x, y, w, h) = Region(x as u16, 839, (x + pitch * 4 / 5) as u16, 997).bounds(b);
    let (mut left, mut top, mut right, mut bottom, mut count) = (w, h, 0, 0, 0);
    for v in 0..h {
        for u in 0..w {
            if b.gray(x + u, y + v) < 175 {
                continue;
            }
            left = left.min(u);
            right = right.max(u);
            top = top.min(v);
            bottom = bottom.max(v);
            count += 1;
        }
    }
    if count < 32 || right - left < 8 || bottom - top < 8 {
        return vec![];
    }
    let mut mask = Vec::with_capacity(4 + count / 2);
    mask.extend_from_slice(&((right - left) as u16).to_le_bytes());
    mask.extend_from_slice(&((bottom - top) as u16).to_le_bytes());
    let mut bit = 0;
    for v in top..=bottom {
        for u in left..=right {
            if bit == 0 {
                mask.push(0);
            }
            if b.gray(x + u, y + v) >= 175 {
                *mask.last_mut().unwrap() |= 1 << bit;
            }
            bit = (bit + 1) % 8;
        }
    }
    mask
}
impl Reader {
    // A probe accepts only the bottom 27% of the client. Keep its OCR and
    // cache independent of the full-frame observation used for purchases.
    pub fn probe(&mut self, b: &Pixels, pc: bool) -> Result<Strip> {
        let size = (b.width, b.height, pc);
        if size != self.fast.size {
            self.fast = Shop {
                size,
                ..Default::default()
            };
        }
        let region = Region(235, 805, 899, 997);
        let (x, y, w, h) = region.bounds(b);
        let mut key = Vec::with_capacity(w * h / 6);
        for v in (y..y + h).step_by(2) {
            for u in (x..x + w).step_by(3) {
                let g = b.gray(u, v);
                key.push(if g < 124 { 0 } else { g });
            }
        }
        let gold = readouts::strip_gold(b, pc);
        if similar(&key, &self.fast.last) {
            self.fast.strip.gold = gold;
            return Ok(self.fast.strip.clone());
        }
        let mut strip = Strip {
            pc,
            gold,
            ..Default::default()
        };
        if let Some((_, ids)) = self
            .fast
            .known
            .iter()
            .rev()
            .find(|(old, _)| similar(&key, old))
        {
            strip.ids = ids.clone();
        } else if key.iter().filter(|&&v| v > 160).take(9).count() >= 9 {
            let masks: [Vec<u8>; 5] = std::array::from_fn(|i| glyph(b, pc, i));
            for (i, mask) in masks.iter().enumerate() {
                if let Some((_, id)) = self.fast.glyphs.iter().find(|(a, _)| a == mask) {
                    strip.ids[i] = Some(id.clone());
                }
            }
            self.local.fill_shop(b, &mut strip, &self.hero_keys, true);
            for (area, scale, boost) in [
                (Region(235, 804, 899, 1000), 3750, true),
                (Region(246, 844, 886, 998), 4850, false),
            ] {
                if strip.ids.iter().all(Option::is_some) {
                    break;
                }
                let lines = self.read_text(b, area, scale, boost)?;
                parse(&lines, area, scale, pc, &self.hero_keys, &mut strip);
            }
            for (mask, id) in masks.into_iter().zip(&strip.ids) {
                if let Some(id) = id {
                    if mask.is_empty() || self.fast.glyphs.iter().any(|(a, _)| *a == mask) {
                        continue;
                    }
                    if self.fast.glyphs.len() >= 128 {
                        self.fast.glyphs.pop_front();
                    }
                    self.fast.glyphs.push_back((mask, id.clone()));
                }
            }
            if strip.ids.iter().any(Option::is_some) {
                if self.fast.known.len() >= 12 {
                    self.fast.known.pop_front();
                }
                self.fast.known.push_back((key.clone(), strip.ids.clone()));
            }
        }
        self.fast.last = key;
        self.fast.strip = strip.clone();
        Ok(strip)
    }
    #[cfg(test)]
    pub fn shop_frame(&mut self, b: &Pixels, pc: bool) -> Result<Strip> {
        let top = b.height * 730 / 1000;
        let band = Pixels {
            data: &b.data[top * b.stride..],
            height: b.height - top,
            ..*b
        };
        self.probe(&band, pc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_holes_and_duplicates() {
        let keys = vec![
            ("凯尔".to_string(), "k".to_string()),
            ("蔚".into(), "v".into()),
        ];
        let lines =
            [(295, "凯尔"), (507, "凯尔4"), (717, "蔚"), (398, "其他")].map(|(x, s)| Line {
                s: s.to_string(),
                x: x as f32,
                y: 0.,
                h: 21.,
            });
        let mut out = Strip::default();
        parse(
            &lines,
            Region(0, 0, 1000, 1000),
            1000,
            true,
            &keys,
            &mut out,
        );
        assert_eq!(
            out.ids,
            [
                Some("k".into()),
                None,
                Some("k".into()),
                None,
                Some("v".into())
            ]
        );
        assert_eq!(out.names(), ["k", "v"]);
        assert_eq!(center(true, 4), 767);
        assert_eq!(center(false, 0), 316);
    }
}
