//! OCR is scoped to a visible in-match panel. Only validated IDs and counters
//! leave the reader. No OCR strings, player names or pixels cross the bridge.
use super::{normalize, Line, Pixels, Reader, Region};
use crate::data::list;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub id: String,
    pub current: Option<u32>,
    pub total: Option<u32>,
    pub done: bool,
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]{1,6}").unwrap());
static FRACTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^0-9])([0-9]{1,6})[/\\]([0-9]{1,6})(?:$|[^0-9])").unwrap());
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("弈子解锁|解锁弈子|解锁任务|英雄解锁|解锁进度|解锁条件|任务进度|解锁追踪|弈子任务|追踪任务|^解锁$|^任务栏$").unwrap()
});
static COMPLETE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("已解锁|已经解锁|解锁成功|任务已完成|任务完成|已达成|已完成").unwrap()
});
static NEGATIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("未解锁|尚未|还未|待解锁|未完成|未达成|不可|如果|尚需|无法解锁|解锁后|完成后|达成后|解锁时|解锁的|未达标|未能|未满足").unwrap()
});

fn targets(hero: &Value) -> Vec<u32> {
    let Some(raw) = hero["unlock"].as_str() else {
        return vec![];
    };
    let body = raw.split_once("级起;").map_or(raw, |p| p.1);
    body.split(';')
        .filter_map(|part| {
            NUMBER
                .find_iter(part.split_once("件装备配备").map_or(part, |p| p.0))
                .last()?
                .as_str()
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
        })
        .collect()
}

impl Reading {
    pub fn valid_for(&self, hero: &Value) -> bool {
        if hero["id"] != self.id || !hero["unlock"].is_string() {
            return false;
        }
        match (self.current, self.total) {
            (None, None) => self.done,
            (Some(n), Some(total)) => {
                n <= total && targets(hero).contains(&total) && (!self.done || n == total)
            }
            _ => false,
        }
    }
}
struct Entry {
    name: String,
    id: String,
    goals: Vec<u32>,
}
#[derive(Default)]
pub(super) struct Catalog(Vec<Entry>);
impl Catalog {
    pub(super) fn new(db: &Value) -> Self {
        if db["set"] != 19 {
            return Self::default();
        }
        Self(
            list(&db["heroes"])
                .iter()
                .filter_map(|h| {
                    h["unlock"].as_str()?;
                    let name = key(h["name"].as_str()?);
                    if name.is_empty() || name == "阿卡丽" {
                        return None;
                    }
                    Some(Entry {
                        name,
                        id: h["id"].as_str()?.into(),
                        goals: targets(h),
                    })
                })
                .collect(),
        )
    }

    fn identify(&self, s: &str) -> Option<&Entry> {
        let name = key(s);
        let mut candidates = self.0.iter().filter(|hero| {
            if hero.name.chars().count() == 1 {
                name == hero.name
                    || name.strip_prefix(&hero.name).is_some_and(|r| {
                        r.starts_with(|c: char| c.is_ascii_digit()) || r.starts_with("已")
                    })
            } else {
                name.starts_with(&hero.name)
                    || name
                        .strip_prefix("解锁")
                        .is_some_and(|s| s.starts_with(&hero.name))
                    || name
                        .strip_prefix("已解锁")
                        .is_some_and(|s| s.starts_with(&hero.name))
            }
        });
        let first = candidates.next()?;
        if candidates.next().is_some()
            || self
                .0
                .iter()
                .any(|e| e.id != first.id && e.name.chars().count() > 1 && name.contains(&e.name))
        {
            return None;
        }
        Some(first)
    }
    pub(super) fn is_task_label(&self, text: &str, hits: &[Reading]) -> bool {
        !hits.is_empty()
            && self
                .identify(text)
                .is_some_and(|entry| hits.iter().any(|r| r.id == entry.id))
    }
    pub(super) fn parse(&self, lines: &[Line]) -> Vec<Reading> {
        if self.0.is_empty() {
            return vec![];
        }
        let mut found: BTreeMap<String, Option<Reading>> = BTreeMap::new();
        for (i, anchor) in lines.iter().enumerate() {
            let Some(entry) = self.identify(&anchor.s) else {
                continue;
            };
            let height = anchor.h.max(10.);
            let header = lines.iter().any(|l| {
                HEADER.is_match(&l.s)
                    && l.y <= anchor.y + height
                    && anchor.y - l.y < height * 26.
                    && (l.x - anchor.x).abs() < height * 24.
            });
            // Associate split OCR fragments on the same baseline, or the immediately
            // following counter. Never cross the next champion or an adjacent column.
            let mut text = anchor.s.clone();
            let mut same: Vec<_> = lines
                .iter()
                .enumerate()
                .filter(|(j, l)| {
                    i != *j
                        && l.x > anchor.x
                        && l.x - anchor.x < height * 22.
                        && (l.y + l.h * 0.5 - anchor.y - anchor.h * 0.5).abs() < height * 0.60
                })
                .map(|(_, l)| l)
                .collect();
            same.sort_by(|a, b| a.x.total_cmp(&b.x));
            for l in same {
                if self.identify(&l.s).is_some() {
                    break;
                }
                text.push_str(&l.s);
                if FRACTION.is_match(&text) || COMPLETE.is_match(&text) {
                    break;
                }
            }
            if header && !FRACTION.is_match(&text) && !COMPLETE.is_match(&text) {
                let below = lines
                    .iter()
                    .filter(|l| {
                        l.y > anchor.y + height * 0.65
                            && l.y < anchor.y + height * 2.45
                            && l.x > anchor.x - height * 2.0
                            && l.x < anchor.x + height * 14.0
                    })
                    .min_by(|a, b| a.y.total_cmp(&b.y));
                if let Some(l) = below.filter(|l| {
                    self.identify(&l.s).is_none()
                        && (FRACTION.is_match(&l.s) || COMPLETE.is_match(&l.s))
                }) {
                    text.push_str(&l.s);
                }
            }
            let complete = COMPLETE.is_match(&text) && !NEGATIVE.is_match(&text);
            let mut fractions = FRACTION.captures_iter(&text);
            let first = fractions.next();
            if fractions.next().is_some() {
                continue;
            }
            let mut row = Reading {
                id: entry.id.clone(),
                ..Default::default()
            };
            if let Some(caps) = first {
                let (Ok(n), Ok(goal)) = (caps[1].parse::<u32>(), caps[2].parse::<u32>()) else {
                    continue;
                };
                if !entry.goals.contains(&goal) || n > goal || complete && n < goal {
                    continue;
                }
                if !header
                    && !text.contains("解锁")
                    && !text.contains("任务")
                    && (entry.name.chars().count() < 2 || !FRACTION.is_match(&anchor.s))
                {
                    continue;
                }
                row.current = Some(n);
                row.total = Some(goal);
            } else if !complete
                || (!header && !text.contains("已解锁") && !text.contains("解锁成功"))
            {
                continue;
            }
            // "4/4" is not proof that the combat/level requirement has fired.
            row.done = complete;
            found
                .entry(entry.id.clone())
                .and_modify(|old| {
                    if old.as_ref() != Some(&row) {
                        *old = None;
                    }
                })
                .or_insert(Some(row));
        }
        found.into_values().flatten().collect()
    }
}
fn key(s: &str) -> String {
    normalize(s)
        .replace("K/DA", "KDA")
        .replace(['【', '】', '(', ')', '（', '）'], "")
}

#[derive(Default)]
pub(super) struct Scan {
    stamp: Option<(Instant, Region, Vec<u8>)>,
    hits: Vec<Reading>,
    panel: Option<Region>,
    body_mask: Option<Region>,
}

impl Scan {
    // Exclude names in the actual overlay even if the corresponding digits
    // are hidden or rejected. The same name elsewhere on the board is valid.
    pub(super) fn covers(&self, line: &Line, scale: usize, src: &Pixels) -> bool {
        let Some(r) = self.panel else { return false };
        let x = super::BOARD.0 as f32 + 1000. * line.x / scale as f32;
        let y =
            super::BOARD.1 as f32 + 1000. * line.y * src.width as f32 / (scale * src.height) as f32;
        (r.0 as f32..=r.2 as f32).contains(&x) && (r.1 as f32..=r.3 as f32).contains(&y)
    }
    // The scan region includes the heading and margins around the text. Exclude
    // the full body crop and a small safety margin, not the entire arena.
    pub(super) fn covers_piece(&self, x: u16, y: u16) -> bool {
        self.body_mask
            .or(self.panel)
            .is_some_and(|Region(l, t, r, b)| {
                x.saturating_add(45) >= l
                    && x <= r.saturating_add(45)
                    && y.saturating_add(152) >= t
                    && y <= b.saturating_add(20)
            })
    }
    pub(super) fn panel_visible(&self) -> bool {
        self.panel.is_some()
    }
}

// OCR's search box can span unrelated text on the opposite side of the
// board. Narrow the exclusion only for a confirmed, tall navy PC task panel.
// Keep the original, conservative box on skins without this signature.
fn panel_body(src: &Pixels, area: Region) -> Option<Region> {
    let Region(l, t, r, b) = area;
    if b.saturating_sub(t) < 235 {
        return None;
    }
    let mut cols = Vec::new();
    for x in (0..1000usize).step_by(8) {
        let hits = (0..36usize)
            .filter(|i| {
                let y = t as usize + (2 * i + 1) * (b - t) as usize / 72;
                let [red, green, blue] =
                    super::readouts::rgb(src, x * src.width / 1000, y * src.height / 1000);
                red < 41 && green < 48 && blue < 72 && blue > red + 7 && green + 5 >= red
            })
            .count();
        if hits >= 16 {
            cols.push(x as u16);
        }
    }
    let mut groups = cols.chunk_by(|a, b| b - a <= 32).filter(|g| {
        let left = g[0];
        let right = g[g.len() - 1];
        g.len() >= 16
            && (150..=360).contains(&(right - left))
            && right.min(r).saturating_sub(left.max(l)) >= 85
    });
    let one = groups.next()?;
    if groups.next().is_some() {
        return None;
    }
    Some(Region(
        one[0].saturating_sub(32),
        t,
        (one[one.len() - 1] + 32).min(1000),
        b,
    ))
}

// Sample a sparse grid for small, bright strokes against a dark HUD. Bound
// the extra OCR work to one text cluster, including on wide or scaled windows.
fn locate(src: &Pixels) -> Option<Region> {
    let mut best = None;
    let mut score = 0;
    for (left, right) in [(0, 36), (29, 71), (64, 100)] {
        let mut rows = Vec::new();
        for y in 5..46 {
            let mut min = right;
            let mut max = left;
            let mut n = 0;
            for x in left..right {
                let mut light = 0;
                let mut dark = 0;
                for j in 0..5 {
                    let py = (y * 10 + j * 2 + 1) * src.height / 560;
                    for i in 0..5 {
                        let px = (x * 10 + i * 2 + 1) * src.width / 1000;
                        let gray = src.gray(px, py);
                        light += usize::from(gray >= 166);
                        dark += usize::from(gray < 101);
                    }
                }
                if light >= 2 && dark >= 13 {
                    n += 1;
                    min = min.min(x);
                    max = max.max(x);
                }
            }
            if n >= 3 {
                rows.push((y, min, max, n));
            }
        }
        for cluster in rows.chunk_by(|a, b| b.0 - a.0 <= 5) {
            let weight = cluster.iter().map(|p| p.3).sum::<usize>();
            if weight < 8 || weight <= score {
                continue;
            }
            let x = cluster.iter().map(|p| p.1).min()?;
            let end = cluster.iter().map(|p| p.2).max()?;
            let y = cluster.first()?.0;
            let bottom = cluster.last()?.0;
            // The upper/lower margins retain a short heading and separated goals.
            best = Some(Region(
                (x.saturating_sub(5) * 10) as u16,
                ((y - 3) * 1000 / 56) as u16,
                ((end + 6).min(100) * 10) as u16,
                ((bottom + 4) * 1000 / 56) as u16,
            ));
            score = weight;
        }
    }
    best
}

impl Reader {
    pub(super) fn missions(&mut self, src: &Pixels, force: bool) -> Vec<Reading> {
        if self.catalog.0.is_empty() {
            return vec![];
        }
        let Some(region) = locate(src) else {
            self.cache.task_scan = Scan::default();
            return vec![];
        };
        let scan = &self.cache.task_scan;
        if !force
            && scan.hits.is_empty()
            && scan.stamp.as_ref().is_some_and(|(at, prior, _)| {
                at.elapsed() < Duration::from_millis(3200)
                    && prior.0.abs_diff(region.0) < 150
                    && prior.1.abs_diff(region.1) < 130
                    && prior.2.abs_diff(region.2) < 150
                    && prior.3.abs_diff(region.3) < 130
            })
        {
            return vec![];
        }
        let key = region.key(src);
        if let Some((at, prior, stamp)) = &scan.stamp {
            if !force && region == *prior && at.elapsed() < Duration::from_secs(10) && *stamp == key
            {
                return scan.hits.clone();
            }
        }
        let Ok(lines) = self.read_text(src, region, 3150, true) else {
            self.cache.task_scan = Scan::default();
            return vec![];
        };
        let mut hits = self.catalog.parse(&lines);
        let header = lines.iter().any(|l| HEADER.is_match(&l.s));
        if header
            && (hits.is_empty()
                || hits.len()
                    < lines
                        .iter()
                        .filter(|l| FRACTION.is_match(&l.s) || COMPLETE.is_match(&l.s))
                        .count())
        {
            if let Ok(raw) = self.read_text(
                src,
                region,
                if src.width >= 2200 { 3000 } else { 3750 },
                false,
            ) {
                for row in self.catalog.parse(&raw) {
                    if !hits.iter().any(|r| r.id == row.id) {
                        hits.push(row);
                    }
                }
            }
        }
        let panel = (header || !hits.is_empty()).then_some(region);
        self.cache.task_scan = Scan {
            stamp: Some((Instant::now(), region, key)),
            panel,
            body_mask: panel.and_then(|area| panel_body(src, area)),
            hits: hits.clone(),
        };
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn rows(lines: &[&str]) -> Vec<Line> {
        lines
            .iter()
            .enumerate()
            .map(|(i, s)| Line {
                s: normalize(s),
                x: 10.,
                y: i as f32 * 34.,
                h: 22.,
            })
            .collect()
    }
    #[test]
    fn mask_only_overlapping_body_crops() {
        let scan = Scan {
            panel: Some(Region(540, 410, 810, 790)),
            ..Default::default()
        };
        assert!(!scan.covers_piece(432, 642));
        assert!(!scan.covers_piece(588, 234));
        assert!(scan.covers_piece(522, 326));
        assert!(scan.covers_piece(720, 687));
        assert!(!Scan::default().covers_piece(720, 687));
    }
    #[test]
    fn task_rows_are_scoped_and_checked() {
        let db = json!({"set":19,"heroes":[
            {"id":"a","name":"凯尔","unlock":"7级起;4个不同的弈子。"},
            {"id":"b","name":"娑娜","unlock":"10级起;灵光一闪15次。"},
            {"id":"c","name":"阿卡丽·真实伤害","unlock":"累计320点"},
            {"id":"d","name":"阿卡丽·K/DA","unlock":"12星"}]});
        let cat = Catalog::new(&db);
        let data = cat.parse(&rows(&["解锁任务", "凯尔", "3 / 4", "娑娜 15／15"]));
        assert_eq!(data.len(), 2);
        assert_eq!(data[0].current, Some(3));
        assert!(!data[1].done);
        for line in [
            "凯尔未解锁",
            "上场凯尔 4/4",
            "凯尔 任务完成后可用",
            "凯尔 娑娜 已解锁",
            "凯尔 4/5",
            "凯尔 5/4",
            "凯尔 3/4 已解锁",
            "娑娜已解锁条件未完成",
            "阿卡丽 已解锁",
            "英雄等级 3/4",
        ] {
            assert!(cat.parse(&rows(&["解锁进度", line])).is_empty(), "{line}");
        }
        assert!(cat.parse(&rows(&["凯尔 解锁成功"]))[0].done);
        assert!(cat.parse(&rows(&["解锁任务", "凯尔", "娑娜", "12/15"]))[0].id == "b");
        assert!(cat
            .parse(&rows(&["解锁任务", "凯尔", "娑娜", "3/4"]))
            .is_empty());
        assert_eq!(
            cat.parse(&rows(&["解锁任务", "阿卡丽(真实伤害) 150/320"]))[0].id,
            "c"
        );
        assert!(cat
            .parse(&rows(&["解锁任务", "凯尔 1/4", "凯尔 2/4"]))
            .is_empty());
        assert!(Catalog::new(&json!({"set":20}))
            .parse(&rows(&["凯尔已解锁"]))
            .is_empty());
    }
}
