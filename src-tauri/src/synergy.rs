//! Season rules shared by the native strip and the coach's read-only tools.
//! A counter is evidence of progress only. Availability is checked separately.
use crate::{data::list, smeech};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Field<'a> = BTreeMap<&'a str, u8>;
pub fn hero<'a>(db: &'a Value, id: &str) -> Option<&'a Value> {
    list(&db["heroes"]).iter().find(|h| h["id"] == id)
}
pub fn name<'a>(db: &'a Value, id: &str) -> Option<&'a str> {
    hero(db, id)?["name"].as_str().filter(|s| !s.is_empty())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric {
    Traits,
    Units,
    Stars,
    Gold,
    Panel(&'static str),
}
impl Metric {
    pub fn unit(self) -> &'static str {
        match self {
            Self::Traits => "个羁绊",
            Self::Units => "人",
            Self::Stars => "星",
            Self::Gold => "金",
            Self::Panel(unit) => unit,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Rule<'a> {
    pub name: &'a str,
    pub min: u8,
    pub target: u32,
    pub metric: Metric,
    pub text: &'a str,
}
impl<'a> Rule<'a> {
    pub fn read(db: &'a Value, id: &str) -> Option<Self> {
        if db["set"] != 19 {
            return None;
        }
        let card = hero(db, id)?;
        let name = card["name"].as_str()?;
        let text = card["unlock"].as_str().filter(|s| !s.is_empty())?;
        let min = text
            .split_once("级起;")
            .and_then(|(s, _)| s.parse().ok())
            .unwrap_or(1);
        let number = |suffix: &str| {
            text.split_once(suffix)?
                .0
                .rsplit(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
        };
        let (metric, target) = if id == "7552"
            && name == "史密奇"
            && text.starts_with("9级起;激活9个及以上的非单人羁绊")
        {
            (Metric::Traits, number("个及以上")?)
        } else if let Some(n) = number("独特星级总数") {
            (Metric::Stars, n)
        } else if let Some(n) = number("个不同的") {
            (Metric::Units, n)
        } else if let Some(n) = number("或更多金币") {
            (Metric::Gold, n)
        } else {
            // A multi-part task's denominator and current objective come
            // exclusively from a validated, visible reading.
            let unit = match id {
                "4563" => "秒",
                "4565" | "5555" => "伤害",
                "7551" => "利息",
                "7554" => "热度",
                "7560" => "场",
                "2559" | "2566" | "2567" | "5554" | "7553" => "次",
                _ => "",
            };
            (Metric::Panel(unit), 0)
        };
        Some(Self {
            name,
            min,
            target,
            metric,
            text,
        })
    }
    pub fn multipart(&self) -> bool {
        self.name == "纳什男爵" && self.text.contains("男爵乐团") && self.text.contains("伤害")
    }
    pub fn unit(&self, target: u32) -> &'static str {
        if self.multipart() {
            match target {
                5 => "人",
                60000 => "伤害",
                _ => "",
            }
        } else {
            self.metric.unit()
        }
    }
    pub fn count(&self, db: &Value, field: &Field, gold: Option<u16>) -> Option<u32> {
        match self.metric {
            Metric::Gold => gold.map(u32::from),
            Metric::Panel(_) => None,
            Metric::Traits => Some(smeech::active(db, field)?.len() as u32),
            Metric::Stars | Metric::Units => {
                let mut value = 0;
                for (id, star) in field {
                    let card = hero(db, id)?;
                    // An overlapping origin and class still count only once.
                    if list(&card["traits"])
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|t| self.text.contains(&format!("【{t}】")))
                    {
                        value += if self.metric == Metric::Stars {
                            u32::from(*star)
                        } else {
                            1
                        };
                    }
                }
                Some(value)
            }
        }
    }
}

#[derive(Default, Debug)]
pub struct Delta<'a> {
    pub open: Vec<&'a str>,
    pub lost: Vec<&'a str>,
    pub up: Vec<(&'a str, u8)>,
    pub down: Vec<(&'a str, u8)>,
}
impl<'a> Delta<'a> {
    pub fn between(before: &Field<'a>, after: &Field<'a>) -> Self {
        let mut d = Self::default();
        for (&name, &level) in after {
            match before.get(name) {
                None => d.open.push(name),
                Some(old) if *old < level => d.up.push((name, level)),
                Some(old) if *old > level => d.down.push((name, level)),
                _ => {}
            }
        }
        d.lost
            .extend(before.keys().filter(|k| !after.contains_key(*k)).copied());
        d
    }
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.open.is_empty() {
            parts.push(format!("新开「{}」", self.open.join("、")));
        }
        if !self.lost.is_empty() {
            parts.push(format!("失去{}", self.lost.join("、")));
        }
        for (name, n) in &self.up {
            parts.push(format!("{name}升至{n}"));
        }
        for (name, n) in &self.down {
            parts.push(format!("{name}降至{n}"));
        }
        parts.join("，")
    }
}
