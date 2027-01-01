//! Per-composition plans inferred from the current patch. No saved guide
//! text, share titles or opponent data participate in this derivation.
use super::{list, s, V};
use crate::data::valid_id;

pub(crate) const SOURCE: &str = "阵容运营";

pub(crate) fn lead(c: &V) -> Option<&V> {
    let units = list(&c["heroes"])
        .iter()
        .filter(|u| u["heroType"].as_u64().unwrap_or(0) == 0);
    units
        .clone()
        .find(|h| h["isCarry"] == true)
        .or_else(|| units.clone().find(|h| h["isCore"] == true))
        .or_else(|| units.into_iter().next())
}

fn position(h: &V) -> u8 {
    s(&h["position"])
        .split(',')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

// The reference build must be a single real observation for each population.
// Nothing in this offline comparison extends the live shop allowlist.
pub(super) fn plan(lib: &V, c: &V) -> Option<String> {
    let hero = |id: &V| {
        list(&lib["heroes"])
            .iter()
            .find(|h| h["id"] == *id && valid_id(s(id)) && !s(&h["name"]).is_empty())
    };
    let units: Vec<_> = list(&c["heroes"])
        .iter()
        .filter(|h| h["heroType"].as_u64().unwrap_or(0) == 0 && hero(&h["heroId"]).is_some())
        .collect();
    let main = lead(c)?;
    let main_id = &main["heroId"];
    let name = |h: &V| hero(&h["heroId"]).map_or("", |u| s(&u["name"]));
    let carry = s(&hero(main_id)?["name"]);
    let geared = |h: &V| {
        list(&c["equips"])
            .iter()
            .any(|e| e["heroId"] == h["heroId"])
    };
    let other = |h: &&V| h["heroId"] != *main_id;
    let front = units
        .iter()
        .copied()
        .filter(other)
        .filter(|h| matches!(position(h), 1 | 2))
        .min_by_key(|h| (h["isCore"] != true && h["isSubCarry"] != true, !geared(h)));
    let secondary = units
        .iter()
        .copied()
        .filter(other)
        .filter(|h| front.is_none_or(|f| f["heroId"] != h["heroId"]))
        .filter(|h| h["isCore"] == true || h["isSubCarry"] == true || geared(h))
        .min_by_key(|h| h["isCore"] != true && h["isSubCarry"] != true);
    let mut lines = Vec::new();
    let mut priority = vec![format!("主力{carry}")];
    if let Some(h) = front {
        priority.push(format!("前排{}", name(h)));
    }
    if let Some(h) = secondary {
        priority.push(format!("副核{}", name(h)));
    }
    lines.push(priority.join("，"));
    let mut stages = list(&c["steps"])
        .iter()
        .filter_map(|row| {
            let level = row["peopleNum"].as_u64()?;
            if !(4..=10).contains(&level) {
                return None;
            }
            let best = list(&row["builds"])
                .iter()
                .filter_map(|b| {
                    let n = b["sampleCount"].as_u64()?;
                    let cards = list(&b["heroes"]);
                    if n == 0 || cards.is_empty() || cards.len() > level as usize {
                        return None;
                    }
                    let mut ids = Vec::new();
                    for card in cards {
                        let id = &card["heroBaseId"];
                        if card["heroType"].as_u64().unwrap_or(0) != 0 || ids.contains(&id) {
                            return None;
                        }
                        hero(id)?;
                        ids.push(id);
                    }
                    Some((n, ids))
                })
                .max_by_key(|(n, _)| *n)?;
            Some((level, best.0, best.1))
        })
        .collect::<Vec<_>>();
    stages.sort_by_key(|r| r.0);
    let member = |id: &V| units.iter().any(|u| u["heroId"] == *id);
    let labels = |ids: Vec<&V>| {
        ids.into_iter()
            .filter_map(hero)
            .map(|h| s(&h["name"]))
            .take(3)
            .collect::<Vec<_>>()
            .join("、")
    };
    if let Some((n, count, ids)) = stages.iter().find(|s| s.0 <= 6) {
        let keep = labels(ids.iter().copied().filter(|id| member(id)).collect());
        let temp = labels(ids.iter().copied().filter(|id| !member(id)).collect());
        let mut start = Vec::new();
        if !keep.is_empty() {
            start.push(format!("留{keep}"));
        }
        if !temp.is_empty() {
            start.push(format!("{temp}过渡"));
        }
        lines.push(format!("{n}人口样本（{count}局）{}", start.join("，")));
        if let Some((next, _, later)) = stages
            .iter()
            .find(|(l, _, cards)| *l > *n && cards.iter().any(|id| !ids.contains(id) && member(id)))
        {
            let add = labels(
                later
                    .iter()
                    .copied()
                    .filter(|id| !ids.contains(id) && member(id))
                    .collect(),
            );
            if !add.is_empty() {
                lines.push(format!("{next}人口样本补{add}"));
            }
        }
    }
    // The snapshot was matched to this patch, carry and final roster
    // during import. It is a guide diagram, never a measured sample.
    if stages.is_empty() && lib["provider"] == crate::data::PROVIDER {
        if let Some(opening) =
            crate::data::opening(c).filter(|g| g.iter().all(|u| hero(&u["heroId"]).is_some()))
        {
            let (keep, temp): (Vec<_>, Vec<_>) = opening.iter().partition(|u| member(&u["heroId"]));
            let mut tips = Vec::new();
            let names = |cards: Vec<&V>| cards.into_iter().map(name).collect::<Vec<_>>().join("、");
            if !keep.is_empty() {
                tips.push(format!("{}也在成型阵容里", names(keep)));
            }
            if !temp.is_empty() {
                tips.push(format!("{}只作过渡", names(temp)));
            }
            lines.push(format!(
                "DataTFT {} 人口示意中，{}",
                opening.len(),
                tips.join("，")
            ));
        }
    }
    let price = |h: &V| {
        h["price"]
            .as_u64()
            .or_else(|| hero(&h["heroId"])?["price"].as_u64())
            .unwrap_or(0)
    };
    let chase = units
        .iter()
        .copied()
        .filter(|h| {
            h["heroStarNum"] == 3
                && (1..=3).contains(&price(h))
                && (h["isCore"] == true || h["isCarry"] == true || h["isSubCarry"] == true)
        })
        .collect::<Vec<_>>();
    if !chase.is_empty() {
        for tier in 1..=3 {
            let pool = chase
                .iter()
                .filter(|h| price(h) == tier)
                .map(|h| name(h))
                .collect::<Vec<_>>();
            if !pool.is_empty() {
                lines.push(format!("{}人口按来牌追{}三星", tier + 4, pool.join("、")));
            }
        }
        lines.push("同行多先做两星，改补其他核心".into());
    } else if price(main) >= 5 {
        lines.push(format!("8人口稳前排，能保住血量再上9找{carry}"));
    } else if price(main) == 4 {
        lines.push(format!("8人口先找{carry}两星，前排稳住再加人"));
    } else {
        lines.push(format!("先补{carry}两星，再按羁绊补位"));
    }
    let mut gear = Vec::new();
    for owner in [Some(main), front, secondary].into_iter().flatten() {
        let mut items = Vec::new();
        for e in list(&c["equips"])
            .iter()
            .filter(|e| e["heroId"] == owner["heroId"])
        {
            if let Some(item) = list(&lib["items"])
                .iter()
                .find(|it| it["id"] == e["equipId"])
            {
                let label = s(&item["name"]);
                if !label.is_empty() && !items.contains(&label) {
                    items.push(label);
                }
                if items.len() == 2 {
                    break;
                }
            }
        }
        if !items.is_empty() {
            gear.push(format!("{}配{}", name(owner), items.join("、")));
        }
    }
    if !gear.is_empty() {
        lines.push(gear.join("，"));
    }
    Some(lines.join("。") + "。")
}

#[cfg(test)]
#[test]
fn opening_guide_distinguishes_temporary_units_without_claiming_samples() {
    use serde_json::json;
    let lib = json!({"provider":"datatft","heroes":[{"id":"1","name":"甲"},{"id":"2","name":"乙"},{"id":"3","name":"丙"}]});
    let mut c = json!({"kind":"guide","heroes":[{"heroId":"1","isCarry":true},{"heroId":"2"}],
        "opening":[{"heroId":"2","position":"1,3"},{"heroId":"3","position":"4,2"}]});
    let text = plan(&lib, &c).unwrap();
    assert!(text.contains("DataTFT 2 人口示意中，乙也在成型阵容里，丙只作过渡"));
    assert!(!text.contains("样本"));
    for bad in [
        json!({"heroId":"3","position":"1,3"}),
        json!({"heroId":"4","position":"2,3"}),
        json!({"heroId":"2","position":"1,4"}),
    ] {
        c["opening"][1] = bad;
        assert!(!plan(&lib, &c).unwrap().contains("示意"));
    }
    c["opening"][1] = json!({"heroId":"3","position":"4,2"});
    c["steps"] =
        json!([{"peopleNum":4,"builds":[{"sampleCount":3,"heroes":[{"heroBaseId":"2"}]}]}]);
    let text = plan(&lib, &c).unwrap();
    assert!(text.contains("4人口样本") && !text.contains("示意"));
}
