//! Season rules shared by the native strip and the coach's read-only tools.
//! A counter is evidence of progress only. Availability is checked separately.
use crate::{data::list, season_rules::trait_weight};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Field<'a> = BTreeMap<&'a str, u8>;
pub fn hero<'a>(db: &'a Value, id: &str) -> Option<&'a Value> {
    list(&db["heroes"]).iter().find(|h| h["id"] == id)
}
pub fn name<'a>(db: &'a Value, id: &str) -> Option<&'a str> {
    hero(db, id)?["name"].as_str().filter(|s| !s.is_empty())
}

// Field is keyed by identity. Neither a spare copy nor a repeated trait on
// the same card can contribute twice. A zero weight needs other evidence.
fn counts<'a>(db: &'a Value, field: &Field) -> Option<Field<'a>> {
    let mut totals = Field::new();
    for (&id, &star) in field {
        let tags = list(&hero(db, id)?["traits"]);
        for (i, tag) in tags.iter().enumerate() {
            let name = tag.as_str()?;
            let weight = trait_weight(db, name, star);
            if weight == 0 || tags[..i].contains(tag) {
                continue;
            }
            let total = totals.entry(name).or_default();
            *total = total.checked_add(weight)?;
        }
    }
    Some(totals)
}

// Keep the highest reached tier once per trait. A single-unit exclusive is
// not a breakpoint, but the first step of a multi-tier trait can be one.
pub fn active<'a>(db: &'a Value, field: &Field) -> Option<Field<'a>> {
    let totals = counts(db, field)?;
    let mut active = Field::new();
    for t in list(&db["traits"]) {
        let name = t["name"].as_str()?;
        let Some(&n) = totals.get(name) else { continue };
        let Some(steps) = t["numList"].as_str() else {
            continue;
        };
        let mut previous = 0;
        for step in steps.split('|') {
            // Match the catalogue's canonical positive integers. Rust's
            // parser alone would accept "+2" and "02" as active tiers.
            if !matches!(step.as_bytes().first(), Some(b'1'..=b'9')) {
                return None;
            }
            let k = step.parse::<u8>().ok()?;
            if k <= previous {
                return None;
            }
            if k <= n && (k > 1 || steps.contains('|')) {
                active.insert(name, k);
            }
            previous = k;
        }
    }
    Some(active)
}

pub struct FillGain<'a> {
    pub delta: Delta<'a>,
    pub strongest: (&'a str, u8),
}

// A projected unit must be new to the field. Check every gain against the
// visible counter before either the coach or its pinned view claims one.
pub fn fill_gain<'a, 'f>(
    db: &'a Value,
    mut field: Field<'f>,
    id: &'f str,
    star: u8,
    observed: &BTreeMap<String, u8>,
) -> Option<FillGain<'a>> {
    if !(1..=3).contains(&star) || field.contains_key(id) {
        return None;
    }
    let before = active(db, &field)?;
    field.insert(id, star);
    let after = active(db, &field)?;
    let mut strongest = None;
    for (&name, &tier) in &after {
        if before.get(name).is_some_and(|&old| old >= tier) {
            continue;
        }
        if let Some(&read) = observed.get(name).filter(|&&n| n > 0) {
            if read >= tier || read.saturating_add(trait_weight(db, name, star)) < tier {
                return None;
            }
        }
        if strongest.is_none_or(|(_, best)| tier >= best) {
            strongest = Some((name, tier));
        }
    }
    Some(FillGain {
        strongest: strongest?,
        delta: Delta::between(&before, &after),
    })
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
            Metric::Traits => Some(active(db, field)?.len() as u32),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(set: u16) -> Value {
        json!({"set":set,
            "heroes":[
                {"id":"a","traits":["K/DA","合奏","护卫","独有","多档"]},
                {"id":"b","traits":["K/DA","护卫","护卫"]},
                {"id":"c","traits":["合奏","多档"]}],
            "traits":[
                {"name":"K/DA","numList":"3|5|7"},
                {"name":"合奏","numList":"2|4"},
                {"name":"护卫","numList":"2|3"},
                {"name":"独有","numList":"1"},
                {"name":"多档","numList":"1|2"}]})
    }

    #[test]
    fn ordinary_seasons_do_not_inherit_special_trait_weights() {
        let board = Field::from([("a", 3), ("b", 2), ("c", 1)]);
        let old = sample(19);
        assert_eq!(
            active(&old, &board),
            Some(Field::from([("K/DA", 5), ("护卫", 2), ("多档", 2)]))
        );
        let next = sample(20);
        assert_eq!(
            active(&next, &board),
            Some(Field::from([("合奏", 2), ("护卫", 2), ("多档", 2)]))
        );
        assert_eq!(
            active(&old, &Field::from([("a", 1)])),
            Some(Field::from([("多档", 1)]))
        );
    }

    #[test]
    fn a_gain_needs_a_new_piece_and_consistent_live_counters() {
        let db = sample(19);
        let gains = |count, front| {
            let observed = BTreeMap::from([("K/DA".to_owned(), count), ("护卫".to_owned(), front)]);
            fill_gain(&db, Field::from([("a", 3)]), "b", 2, &observed)
        };
        let g = gains(3, 1).unwrap();
        assert_eq!(g.strongest, ("K/DA", 5));
        assert_eq!(g.delta.open, ["护卫"]);
        assert_eq!(g.delta.up, [("K/DA", 5)]);
        assert!(gains(0, 0).is_some());
        assert!(gains(2, 1).is_none());
        assert!(gains(5, 1).is_none());
        assert!(gains(3, 2).is_none());
        assert!(fill_gain(&db, Field::from([("a", 1)]), "a", 3, &BTreeMap::new()).is_none());
        assert!(fill_gain(&db, Field::from([("a", 1)]), "b", 0, &BTreeMap::new()).is_none());
    }

    #[test]
    fn incomplete_catalog_or_non_increasing_tiers_give_no_projection() {
        let mut db = sample(19);
        assert!(active(&db, &Field::from([("missing", 1)])).is_none());
        for tiers in ["5|3", "2|2", "0|2", "2|?", "02", "+2", "256"] {
            db["traits"][2]["numList"] = json!(tiers);
            assert!(active(&db, &Field::from([("b", 1)])).is_none());
        }
    }
}
