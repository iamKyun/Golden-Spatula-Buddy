//! Local five-slot reader. Preserve holes and duplicates here, deduplicate only
//! when converting to the roster ranker's shop list.
use super::{normalize, readouts, Line, Pixels, Reader, Region};
use anyhow::Result;
use std::collections::VecDeque;

#[path = "shop/rail.rs"]
pub(crate) mod rail;
use rail::Rail;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Strip {
    pub ids: [Option<String>; 5],
    pub pc: bool,
    pub gold: Option<u16>,
    #[serde(skip)]
    pub(crate) rail: Option<Rail>,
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
    let (start, pitch) = out.rail.map_or_else(|| grid(pc), Rail::grid);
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
// White names sit on colored panels. The gold gradient and sparkles can
// otherwise join the strokes, particularly on consecutive five-cost cards.
pub(super) fn name_light(b: &Pixels, x: usize, y: usize) -> u8 {
    let [r, g, z] = readouts::rgb(b, x, y);
    let l = ((3 * r as u16 + 4 * g as u16 + z as u16) / 8) as u8;
    if r > 155 && r.saturating_sub(z) > 45 {
        l.min(z.saturating_add(42))
    } else {
        l
    }
}

pub(super) fn name_region(pc: bool, rail: Option<Rail>, i: usize, band: bool) -> Region {
    let (start, pitch) = rail.map_or_else(|| grid(pc), Rail::grid);
    let left = start + i * pitch;
    if let Some(r) = rail {
        let (a, z) = r.name_band(band);
        return Region((left + 3) as u16, a, (left + pitch * 73 / 100) as u16, z);
    }
    Region(
        left as u16,
        if band { 839 } else { 957 },
        (left + pitch * 4 / 5) as u16,
        if band { 997 } else { 999 },
    )
}
// Cache only exact cropped name masks, never guess from price or portrait.
fn glyph(b: &Pixels, strip: &Strip, i: usize) -> Vec<u8> {
    let (x, y, w, h) = name_region(strip.pc, strip.rail, i, true).bounds(b);
    let (mut left, mut top, mut right, mut bottom, mut count) = (w, h, 0, 0, 0);
    for v in 0..h {
        for u in 0..w {
            if name_light(b, x + u, y + v) < 175 {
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
            if name_light(b, x + u, y + v) >= 175 {
                *mask.last_mut().unwrap() |= 1 << bit;
            }
            bit = (bit + 1) % 8;
        }
    }
    mask
}
fn band_key(b: &Pixels) -> Vec<u8> {
    let (x, y, w, h) = Region(235, 805, 899, 997).bounds(b);
    let mut key = Vec::with_capacity(w * h / 6);
    for v in (y..y + h).step_by(2) {
        for u in (x..x + w).step_by(3) {
            let g = b.gray(u, v);
            key.push(if g < 124 { 0 } else { g });
        }
    }
    key
}

impl Reader {
    // A confirmed full read is also a valid baseline for the next quick probe.
    // Preserve exact positions, including repeated names separated by empty slots.
    pub(super) fn prime_shop(&mut self, b: &Pixels, strip: &Strip) {
        if strip.rail.is_none() || strip.ids.iter().all(Option::is_none) {
            return;
        }
        let top = b.height * 730 / 1000;
        let band = Pixels {
            data: &b.data[top * b.stride..],
            height: b.height - top,
            ..*b
        };
        let size = (band.width, band.height, strip.pc);
        if self.fast.size != size || self.fast.strip.rail != strip.rail {
            self.fast = Shop {
                size,
                ..Default::default()
            };
        }
        self.fast.last = band_key(&band);
        self.fast.strip = strip.clone();
    }

    // Fit all five names into one Windows OCR pass, stripping out coins,
    // portrait edges and the rest of the UI before resampling.
    pub(super) fn pc_names(&mut self, b: &Pixels, strip: &mut Strip, band: bool) -> Result<()> {
        if strip.ids.iter().all(Option::is_some) {
            return Ok(());
        }
        let Some(rail) = strip.rail else {
            return Ok(());
        };
        let (a, z) = rail.name_band(band);
        let (_, y, _, h) = Region(0, a, 1000, z).bounds(b);
        let stride = b.width * 4;
        let mut row = vec![0u8; stride * h];
        let mut any = false;
        let mut small_gold = false;
        for (i, id) in strip.ids.iter().enumerate() {
            if id.is_some() {
                continue;
            }
            let (x, _, w, _) = name_region(true, Some(rail), i, band).bounds(b);
            let [red, green, blue] = readouts::rgb(b, x + w - 1, y + h / 2);
            let gold = b.width < 1920 && red > 128 && green > 75 && red.saturating_sub(blue) > 95;
            small_gold |= gold;
            for v in 0..h {
                for u in x..x + w {
                    let start = v * stride + u * 4;
                    let val = if gold {
                        readouts::rgb(b, u, y + v)[1]
                            .saturating_sub(155)
                            .saturating_mul(4)
                    } else {
                        name_light(b, u, y + v)
                            .saturating_sub(112)
                            .saturating_mul(2)
                    };
                    row[start..start + 3].fill(val);
                    any |= val > 170;
                }
            }
        }
        if any {
            let src = Pixels {
                data: &row,
                width: b.width,
                height: h,
                stride,
                bgra: false,
            };
            let area = Region(280, 0, 870, 1000);
            let scale = if small_gold { 5000 } else { 4000 };
            let lines = self.read_text(&src, area, scale, false)?;
            parse(&lines, area, scale, true, &self.hero_keys, strip);
        }
        Ok(())
    }
    // A probe accepts only the bottom 27% of the client. Keep its OCR and
    // cache independent of the full-frame observation used for purchases.
    pub fn probe(&mut self, b: &Pixels, pc: bool) -> Result<Strip> {
        let size = (b.width, b.height, pc);
        let rail = self.cache.data.strip.rail.filter(|_| {
            pc && self.cache.data.width == b.width
                && self.cache.data.height - self.cache.data.height * 730 / 1000 == b.height
        });
        if size != self.fast.size || rail != self.fast.strip.rail {
            self.fast = Shop {
                size,
                ..Default::default()
            };
        }
        let key = band_key(b);
        let gold = readouts::strip_gold(b, pc, rail);
        if similar(&key, &self.fast.last) {
            self.fast.strip.gold = gold;
            return Ok(self.fast.strip.clone());
        }
        let mut strip = Strip {
            pc,
            gold,
            rail,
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
            let masks: [Vec<u8>; 5] = std::array::from_fn(|i| glyph(b, &strip, i));
            for (i, mask) in masks.iter().enumerate() {
                if let Some((_, id)) = self.fast.glyphs.iter().find(|(a, _)| a == mask) {
                    strip.ids[i] = Some(id.clone());
                }
            }
            self.local.fill_shop(b, &mut strip, &self.hero_keys, true);
            self.pc_names(b, &mut strip, true)?;
            for (area, scale, boost) in [
                (Region(235, 804, 899, 1000), 3750, true),
                (Region(246, 844, 886, 998), 4850, false),
            ] {
                if rail.is_some() && boost {
                    continue;
                }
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
