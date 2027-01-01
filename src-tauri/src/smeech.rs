//! Season 19 split-board identifiers shared by recognition and the coach.
//! The right side is an eight-unit core. The ninth slot is earned in play.
use crate::{
    data::list,
    synergy::{self, Field},
};
use serde_json::Value;

pub const CORE: [(&str, &str); 8] = [
    ("5553", "蒙多医生"),
    ("3557", "加里奥"),
    ("3559", "卡莎"),
    ("4559", "蕾欧娜"),
    ("5559", "努努和威朗普"),
    ("2556", "贾克斯"),
    ("5567", "泽丽"),
    ("5564", "崔斯特"),
];
pub const TEMP: [(&str, &str); 9] = [
    ("1550", "伊莉丝"),
    ("2550", "安妮"),
    ("2555", "俄洛伊"),
    ("3552", "布隆"),
    ("4561", "梅尔"),
    ("1562", "芸阿娜"),
    ("2558", "卢锡安"),
    ("3554", "巴德"),
    ("2553", "伊泽瑞尔"),
];
pub const SEA: [(&str, &str); 4] = [
    ("2564", "雷克顿"),
    ("1560", "塔里克"),
    ("2551", "艾希"),
    ("1563", "吉格斯"),
];

pub fn member(group: &[(&str, &str)], id: &str) -> bool {
    group.iter().any(|(key, _)| *key == id)
}
pub fn matches(db: &Value, core: &[String], temp: &[String]) -> bool {
    let exact = |group: &[(&str, &str)], ids: &[String]| {
        group.len() == ids.len() && group.iter().all(|(id, _)| ids.iter().any(|k| k == id))
    };
    db["set"] == 19
        && exact(&CORE, core)
        && exact(&TEMP, temp)
        && CORE.iter().chain(&TEMP).chain(&SEA).all(|&(id, name)| {
            list(&db["heroes"])
                .iter()
                .any(|h| h["id"] == id && h["name"] == name)
        })
        && list(&db["heroes"]).iter().any(|h| {
            h["id"] == "7552"
                && h["name"] == "史密奇"
                && h["unlock"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("9级起;激活9个及以上的非单人羁绊"))
        })
}

// The same season catalog prices the missing temporary units and the final
// reward. A trait diagram never proves that a temporary unit is already held.
pub fn reserve(db: &Value, held: impl Fn(&str) -> bool) -> Option<u16> {
    if db["set"] != 19 {
        return None;
    }
    let price = |id: &str, name: &str| {
        let card = synergy::hero(db, id)?;
        let value = card["price"].as_u64()?;
        (card["name"] == name && (1..=15).contains(&value)).then_some(value as u16)
    };
    let reward = price("7552", "史密奇")?;
    TEMP.iter()
        .filter(|(id, _)| !held(id))
        .try_fold(reward, |sum, (id, name)| sum.checked_add(price(id, name)?))
}

#[test]
fn reserve_uses_current_catalog_for_missing_cards_only() {
    let mut db: Value = serde_json::from_str(include_str!("../../tests/smeech.json")).unwrap();
    assert_eq!(reserve(&db, |_| false), Some(25));
    let update = |db: &mut Value, id: &str, price: u16| {
        db["heroes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|h| h["id"] == id)
            .unwrap()["price"] = price.into();
    };
    update(&mut db, "7552", 7);
    assert_eq!(reserve(&db, |_| false), Some(27));
    assert_eq!(reserve(&db, |_| true), Some(7));
    assert_eq!(reserve(&db, |id| id != "4561"), Some(11));
    update(&mut db, "4561", 3);
    assert_eq!(reserve(&db, |id| id != "4561"), Some(10));
    update(&mut db, "7552", 0);
    assert_eq!(reserve(&db, |_| true), None);
}

fn count(db: &Value, field: &Field) -> Option<usize> {
    Some(synergy::active(db, field)?.len())
}

// A flex slot is only available once the nine actual units are on the board.
// A candidate must advance a trait breakpoint or be a five-cost unit.
pub fn flex(
    db: &Value,
    pieces: &[(String, bool, Option<u8>)],
    units: &[String],
    id: &str,
    star: u8,
) -> bool {
    if member(&CORE, id) || id == "7552" || !(1..=3).contains(&star) {
        return false;
    }
    let mut base = Field::new();
    for (key, bench, level) in pieces {
        if *bench {
            continue;
        }
        let Some(n @ 1..=3) = *level else {
            return false;
        };
        if !units.contains(key)
            || pieces.iter().filter(|p| !p.1 && p.0 == *key).count() != 1
            || n > star && !member(&CORE, key) && key != "7552"
        {
            return false;
        }
        if member(&CORE, key) || key == "7552" {
            base.insert(key.as_str(), n);
        }
    }
    if base.len() != 9 || pieces.iter().filter(|p| !p.1).count() > 10 {
        return false;
    }
    let Some(card) = list(&db["heroes"]).iter().find(|c| c["id"] == id) else {
        return false;
    };
    if card["price"] == 5 {
        return true;
    }
    synergy::fill_gain(db, base, id, star, &Default::default()).is_some()
}

// Validate the whole projected path before authorizing its first step. A later
// read must revalidate locations and stars; this function never issues clicks.
pub fn checked_move(
    db: &Value,
    level: u8,
    ready: bool,
    pieces: &[(String, bool, Option<u8>)],
    units: &[String],
    path: &[(String, Option<String>)],
    target: Option<&[String]>,
) -> Option<String> {
    use std::collections::BTreeMap;
    let mut field = BTreeMap::new();
    let mut bench = BTreeMap::new();
    let name = |id: &str| {
        list(&db["heroes"])
            .iter()
            .find(|h| h["id"] == id)?
            .get("name")?
            .as_str()
    };
    for (id, slot, star) in pieces {
        let unique = pieces
            .iter()
            .filter(|p| p.0 == *id && (*slot || !p.1))
            .count()
            == 1;
        if !unique || !units.contains(id) || !matches!(star, Some(1..=3)) || name(id).is_none() {
            if !slot {
                return None;
            }
            continue;
        }
        if *slot {
            bench.insert(id.as_str(), (*star)?);
        } else {
            field.insert(id.as_str(), (*star)?);
        }
    }
    let size = usize::from(level);
    if !(3..=10).contains(&level) || field.is_empty() || field.len() > size || path.len() > size {
        return None;
    }
    let solving = !ready && level >= 9;
    if solving && count(db, &field)? >= 9 {
        return None;
    }
    let mut first = None;
    for (i, (add, remove)) in path.iter().enumerate() {
        let star = bench.remove(add.as_str())?;
        let allowed = if ready {
            member(&CORE, add)
                || add == "7552"
                || level == 10 && i == 0 && path.len() == 1 && flex(db, pieces, units, add, star)
        } else if solving {
            target.is_some() || member(&TEMP, add) || member(&CORE, add)
        } else {
            member(&TEMP, add) || member(&SEA, add)
        };
        if !allowed || field.contains_key(add.as_str()) {
            return None;
        }
        if let Some(out) = remove {
            if field.len() != size
                || target.is_none() && matches!(out.as_str(), "5564" | "5567")
                || pieces.iter().any(|p| p.1 && p.0 == *out)
            {
                return None;
            }
            let old = field.remove(out.as_str())?;
            let cost = list(&db["heroes"]).iter().find(|h| h["id"] == *add)?["price"].as_u64()?;
            if old >= 3
                || (!solving && old > star && cost < 5)
                || ready && (member(&CORE, out) || out == "7552")
            {
                return None;
            }
            if !solving
                && matches!(out.as_str(), "1562" | "2551")
                && !matches!(add.as_str(), "5564" | "5567")
                && !field.contains_key("5564")
                && !field.contains_key("5567")
            {
                return None;
            }
            if !ready
                && !solving
                && !["1562", "1550", "2550", "2564", "1560", "2551"]
                    .iter()
                    .all(|k| units.iter().any(|id| id == k))
            {
                return None;
            }
            if i == 0 {
                first = Some(format!("下{}，上{}", name(out)?, name(add)?));
            }
        } else {
            if field.len() >= size {
                return None;
            }
            if i == 0 {
                first = Some(format!("有空位上{}", name(add)?));
            }
        }
        field.insert(add.as_str(), star);
        if solving && (count(db, &field)? >= 9) != (i + 1 == path.len()) {
            return None;
        }
    }
    if let Some(target) = target {
        if !solving
            || target.len() != field.len()
            || !target.iter().all(|id| field.contains_key(id.as_str()))
        {
            return None;
        }
    }
    first
}
