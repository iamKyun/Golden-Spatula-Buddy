//! PC formation guide. Coordinates use the detail pane's own 1550 x 1440
//! reference space. The two highlighted tabs locate it inside the game client.
use super::{
    read_notes, unsafe_line, valid_panel, Line, OcrEngine, Pixels, Reader, Record, Region,
};
use crate::{data, reader::readouts::rgb};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(super) struct Stage {
    index: u8,
    population: usize,
    slots: Vec<Slot>,
    priority: Vec<String>,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
struct Slot {
    id: Option<String>,
    row: u8,
    col: u8,
    stars: u8,
    items: Vec<String>,
}

pub(super) struct Panel<'a> {
    pixels: Pixels<'a>,
    stage: u8,
    tasks: bool,
}
impl<'a> Panel<'a> {
    pub(super) fn locate(src: &Pixels<'a>) -> Option<Self> {
        let scale = src.height as f32 / 1440.;
        let px = |n: f32| (n * scale).round() as usize;
        if src.height < 630 || src.width < px(1540.) {
            return None;
        }
        // The underlines on the left and right have different lengths.
        for y in px(158.)..=px(167.) {
            let mut start = None;
            let mut left = None;
            for x in 0..src.width {
                let [r, g, b] = rgb(src, x, y);
                if r > 212 && (165..=231).contains(&g) && b < 146 && g > b + 48 {
                    start.get_or_insert(x);
                    continue;
                }
                let Some(from) = start.take() else { continue };
                let len = x - from;
                if len.abs_diff(px(307.)) <= px(6.) {
                    left = Some(from);
                } else if len.abs_diff(px(227.)) <= px(6.) {
                    let Some(first) = left else { continue };
                    for stage in 0..3 {
                        let offset = px(45. + 307. * stage as f32);
                        if first + px(5.) < offset {
                            continue;
                        }
                        let origin = first.saturating_sub(offset);
                        let width = (src.width - origin).min(px(1550.));
                        if width < px(1540.) {
                            continue;
                        }
                        for (right, tasks) in [(1048., false), (1274., true)] {
                            if (origin + px(right)).abs_diff(from) <= px(7.) {
                                return Some(Self {
                                    pixels: Pixels {
                                        data: &src.data[4 * origin..],
                                        width,
                                        height: src.height,
                                        stride: src.stride,
                                        bgra: src.bgra,
                                    },
                                    stage,
                                    tasks,
                                });
                            }
                        }
                    }
                }
            }
        }
        None
    }
    pub(super) fn stamp(&self) -> Vec<u8> {
        // The underlying lobby may be animated. Only compare the open panel.
        let mut stamp = Region(0, 18, 990, 905).key(&self.pixels);
        stamp.extend([self.stage * 80, self.tasks as u8 * 80]);
        stamp
    }
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let scale = self.pixels.height as f32 / 1440.;
        rgb(
            &self.pixels,
            ((x * scale) as usize).min(self.pixels.width - 1),
            ((y * scale) as usize).min(self.pixels.height - 1),
        )
    }
    fn stars(&self, x: f32, y: f32) -> u8 {
        let mut run = 0;
        let mut n = 0;
        for dx in -46..=46 {
            let bright = (-49..=-47)
                .filter(|dy| self.at(x + dx as f32, y + *dy as f32)[1] > 175)
                .count()
                >= 2;
            if bright {
                run += 1;
            } else {
                if (8..=20).contains(&run) {
                    n += 1;
                }
                run = 0;
            }
        }
        if n <= 4 {
            n
        } else {
            0
        }
    }
    fn carry(&self, x: f32, y: f32) -> bool {
        let mut gold = 0;
        for dx in -50..=-32 {
            for dy in -29..=-9 {
                let [r, g, b] = self.at(x + dx as f32, y + dy as f32);
                if r > 190 && g > 145 && b < 116 && r > g {
                    gold += 1;
                }
            }
        }
        gold > 155
    }
    fn gear(&self, icons: &Icons, x: f32, y: f32) -> Vec<String> {
        // The one-, two- and three-item strips all align to the hex center.
        for layout in [&[-33., 0., 33.][..], &[-16.5, 16.5][..], &[0.][..]] {
            let row: Vec<_> = layout
                .iter()
                .filter_map(|dx| icons.identify(self, x + dx, y + 46., 29.))
                .collect();
            if !row.is_empty() {
                return row;
            }
        }
        vec![]
    }
    pub(super) fn read(
        &self,
        engine: &OcrEngine,
        db: &Value,
        cards: &mut Option<Cards>,
        dir: &Path,
    ) -> Option<Record> {
        let top = Reader::ocr_text(
            engine,
            &self.pixels,
            Region(0, 0, 640, 240),
            2325,
            false,
            true,
        )
        .ok()?;
        if !valid_panel(&top, db) || !top.iter().any(|l| l.s.contains("阵容详情")) {
            return None;
        }
        let title = top
            .iter()
            .find(|l| l.y < 129. && l.x > 75. && l.x < 276.)?
            .s
            .trim_matches(['|', '丨', '《', '丿'])
            .replace(['．', '.'], "·");
        if unsafe_line(&title) || !(2..=40).contains(&title.chars().count()) {
            return None;
        }
        let population = top
            .iter()
            .filter(|l| l.x > 600. && l.x < 875. && l.y > 255.)
            .find_map(|l| l.s.strip_suffix("人口")?.parse::<usize>().ok())?;
        if !(2..=12).contains(&population) {
            return None;
        }
        let bank = cards.get_or_insert_with(|| Cards::load(db, dir));
        let mut slots = vec![];
        let mut ids = vec![];
        let mut carry = None;
        for row in 0..4 {
            for col in 0..7 {
                let x = 97. + 125.4 * col as f32 + 67.5 * (row % 2) as f32;
                let y = 423.5 + 126.7 * row as f32;
                let stars = self.stars(x, y);
                let id = bank.heroes.identify(self, x, y, 108.);
                if id.is_none() && stars == 0 {
                    continue;
                }
                let mut items = vec![];
                if let Some(hero) = id.as_ref() {
                    if ids.contains(hero) {
                        return None;
                    }
                    if self.carry(x, y) && carry.replace(hero.clone()).is_some() {
                        return None;
                    }
                    ids.push(hero.clone());
                    items = self.gear(&bank.items, x, y);
                }
                slots.push(Slot {
                    id,
                    row: row + 1,
                    col: col + 1,
                    stars,
                    items,
                });
            }
        }
        // Summoned pieces can occupy extra hexes. Keep those hexes as unknown;
        // never add a non-shop piece, or guess the ID of a missing player unit.
        if ids.len() != population || slots.len() > population + 3 {
            return None;
        }
        let side = Reader::ocr_text(
            engine,
            &self.pixels,
            Region(660, 125, 995, 920),
            3100,
            false,
            true,
        )
        .ok()?;
        let mut notes = BTreeMap::new();
        let mut tasks = BTreeMap::new();
        if self.tasks {
            tasks = unlock_text(&side, db);
        } else {
            notes = read_notes(&side);
        }
        if let Some(id) = &carry {
            ids.sort_by_key(|unit| unit != id);
        }
        let priority = [76.5, 194., 311.5]
            .into_iter()
            .filter_map(|x| bank.items.identify(self, x, 1257.5, 57.))
            .collect();
        Some(Record {
            set: db["set"].as_u64()?,
            version: db["version"].as_str()?.into(),
            title,
            ids,
            carry,
            notes,
            portraits: true,
            stage: Some(Stage {
                index: self.stage,
                population,
                slots,
                priority,
            }),
            tasks,
        })
    }
}

fn unlock_text(lines: &[Line], db: &Value) -> BTreeMap<String, String> {
    let mut tasks = BTreeMap::new();
    for label in lines {
        let name = label.s.trim_start_matches(['丿', '|', '丨', '《']);
        let Some(hero) = data::list(&db["heroes"])
            .iter()
            .find(|h| h["name"] == name && h["unlock"].is_string())
        else {
            continue;
        };
        let mut rows: Vec<_> = lines
            .iter()
            .filter(|l| l.y > label.y + 50. && l.y < label.y + 405. && l.x < 200.)
            .collect();
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        let Some(first) = rows.first().and_then(|l| l.s.split_once("解锁条件")) else {
            continue;
        };
        let mut body = first.1.trim_start_matches(['：', ':']).to_owned();
        for line in rows.iter().skip(1).take(3) {
            if unsafe_line(&line.s) || line.s.contains("解锁条件") {
                break;
            }
            if !body.ends_with(['。', '，', ' ', '〕', '】']) && line.y - rows[0].y < 115. {
                body.push(' ');
            }
            body.push_str(&line.s);
        }
        if body.chars().count() >= 6 && !unsafe_line(&body) {
            if let Some(id) = hero["id"].as_str() {
                tasks.insert(id.into(), body.chars().take(180).collect());
            }
        }
    }
    tasks
}

const SIZE: usize = 12;
type Template = [[u8; 3]; SIZE * SIZE];
struct Icons {
    images: Vec<(String, Template)>,
    canvas: usize,
}
pub(super) struct Cards {
    heroes: Icons,
    items: Icons,
}
impl Cards {
    fn load(db: &Value, dir: &Path) -> Self {
        Self {
            heroes: Icons::load(db, dir, "heroes", "h", 20),
            items: Icons::load(db, dir, "items", "i", 14),
        }
    }
}
impl Icons {
    fn load(db: &Value, dir: &Path, key: &str, kind: &str, canvas: usize) -> Self {
        let images = data::list(&db[key])
            .iter()
            .filter_map(|item| {
                if kind == "i" && item["type"] == "特殊装备" {
                    return None;
                }
                let id = item["id"].as_str().filter(|id| data::valid_id(id))?;
                let pic = image::open(dir.join(format!("{}-{kind}{id}.png", db["set"])))
                    .ok()?
                    .resize_exact(
                        canvas as u32,
                        canvas as u32,
                        image::imageops::FilterType::Triangle,
                    )
                    .to_rgb8();
                let pad = (canvas - SIZE) / 2;
                let tile = std::array::from_fn(|i| {
                    pic.get_pixel((pad + i % SIZE) as u32, (pad + i / SIZE) as u32)
                        .0
                });
                Some((id.to_owned(), tile))
            })
            .collect();
        Self { images, canvas }
    }
    fn identify(&self, panel: &Panel<'_>, x: f32, y: f32, side: f32) -> Option<String> {
        if self.images.len() < 2 {
            return None;
        }
        let cell = side / self.canvas as f32;
        let sample = |x: f32, y: f32| -> Template {
            std::array::from_fn(|i| {
                let x = x + (i % SIZE) as f32 * cell - 5.5 * cell;
                let y = y + (i / SIZE) as f32 * cell - 5.5 * cell;
                let d = cell * 0.31;
                let a = panel.at(x - d, y - d);
                let b = panel.at(x + d, y - d);
                let c = panel.at(x - d, y + d);
                let e = panel.at(x + d, y + d);
                std::array::from_fn(|j| {
                    ((a[j] as u16 + b[j] as u16 + c[j] as u16 + e[j] as u16) / 4) as u8
                })
            })
        };
        let initial = sample(x, y);
        if initial
            .iter()
            .filter(|p| p[0].max(p[1]).max(p[2]) > 88)
            .count()
            < 10
        {
            return None;
        }
        let mut best = (u32::MAX, "");
        let mut second = u32::MAX;
        let mut tiles = vec![initial];
        let step = if side > 80. { 2. } else { 1. };
        for (dx, dy) in [
            (-1., 0.),
            (1., 0.),
            (0., -1.),
            (0., 1.),
            (-1., -1.),
            (1., -1.),
            (-1., 1.),
            (1., 1.),
        ] {
            tiles.push(sample(x + dx * step, y + dy * step));
        }
        let limit = 24 * (SIZE * SIZE * 3) as u32;
        for (id, icon) in &self.images {
            let mut score = second.min(limit * 2);
            for tile in &tiles {
                let mut dist = 0;
                for (a, b) in icon.iter().zip(tile) {
                    dist += u32::from(a[0].abs_diff(b[0]))
                        + u32::from(a[1].abs_diff(b[1]))
                        + u32::from(a[2].abs_diff(b[2]));
                    if dist >= score {
                        break;
                    }
                }
                score = score.min(dist);
            }
            if score < best.0 {
                second = best.0;
                best = (score, id);
            } else {
                second = second.min(score);
            }
        }
        (best.0 < limit && best.0 * 100 < second * 88).then(|| best.1.to_owned())
    }
}
