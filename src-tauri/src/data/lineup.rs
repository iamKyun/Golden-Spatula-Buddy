//! DataTFT publishes strategy cards and statistical roster groups in one
//! response. They don't have the same evidence or the same sample counts.
use super::{as_id, catalog::Catalog, code, list, strval, valid_id};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value as V};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn strategy_id(id: &str) -> bool {
    valid_id(id) && !id.starts_with('0')
}
pub(super) fn group_id(id: &str) -> bool {
    id.strip_prefix("roster-").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

pub(super) fn rate(v: &V, max: f64) -> Result<f64> {
    v.as_f64()
        .filter(|n| n.is_finite() && (0.0..=max).contains(n))
        .context("阵容统计不完整")
}

impl Catalog {
    fn active_traits(&self, heroes: &[V]) -> Vec<V> {
        let mut counts = BTreeMap::new();
        for hero in heroes {
            let unit = &self.units[strval(&hero["heroId"])];
            for label in list(&unit["traits"]) {
                *counts.entry(strval(label)).or_insert(0usize) += 1;
            }
        }
        let mut traits: Vec<_> = self
            .traits
            .iter()
            .filter_map(|t| {
                let n = *counts.get(strval(&t["name"]))?;
                let tier = strval(&t["numList"])
                    .split('|')
                    .filter_map(|s| s.parse::<usize>().ok())
                    .filter(|v| *v <= n)
                    .max()?;
                Some(json!({"id":t["id"],"name":t["name"],"num":tier}))
            })
            .collect();
        traits.sort_by_key(|t| std::cmp::Reverse(t["num"].as_u64()));
        traits
    }

    fn unit(&self, id: &str, carry: bool, other: bool, stars: Option<u64>) -> V {
        let h = &self.units[id];
        json!({"heroId":id,"heroName":h["name"],"price":h["price"],"heroType":0,
               "heroStarNum":stars.filter(|s|*s==3),"isCarry":carry,"isCore":carry||other,
               "isSubCarry":!carry&&other,"position":null})
    }

    fn gear(&self, id: &str, values: &V) -> Result<Vec<V>> {
        // Multiple copies of the same item on one carry are legitimate.
        ensure!(list(values).len() <= 3, "出装数量异常");
        list(values)
            .iter()
            .map(|v| {
                let item = self.item_keys.get(strval(v)).context("装备不属于本季")?;
                Ok(json!({"heroId":id,"equipId":item}))
            })
            .collect()
    }

    pub fn comp(&self, r: &V) -> Result<V> {
        let id = as_id(&r["id"]);
        let name = strval(&r["title"]).trim();
        ensure!(
            !name.is_empty() && name.chars().count() <= 72,
            "阵容名称无效"
        );
        let mut heroes = Vec::new();
        let mut equips = Vec::new();
        let mut seen = BTreeSet::new();
        let mut c = json!({"compId":id,"name":name,"steps":[],"augments":[],"conditions":[],"tier":"",
            "sampleCount":null,"gameCode":null,"top4Rate":rate(&r["top4"],100.)?,"topRate":rate(&r["won"],100.)?,
            "avgPlacement":rate(&r["place"],8.)?,"pickRate":rate(&r["playRate"],8.)?});
        ensure!(
            c["avgPlacement"].as_f64() >= Some(1.)
                && c["top4Rate"].as_f64() >= c["topRate"].as_f64(),
            "阵容排名无效"
        );
        if let Some(g) = r.get("rosterGroup").filter(|v| v.is_object()) {
            ensure!(group_id(&id) && r.get("heros").is_none(), "统计组标识无效");
            let count = g["count"]
                .as_u64()
                .filter(|n| *n > 0)
                .context("统计组缺少样本")?;
            c["kind"] = json!("roster");
            c["sampleCount"] = json!(count);
            let lead = self
                .by_refs(&V::Null, &g["namingHero"])
                .context("统计组主力不属于本季")?;
            let mut core = BTreeMap::new();
            for data in list(&g["coreHeroes"]) {
                let key = self
                    .by_refs(&V::Null, &data["hero"])
                    .context("统计组核心无法核对")?;
                ensure!(core.insert(key, data).is_none(), "重复的核心弈子");
            }
            for key in list(&g["heroes"]) {
                let id = self
                    .by_refs(&V::Null, key)
                    .context("统计组名单不属于本季")?;
                ensure!(seen.insert(id), "统计组弈子重复");
                let extra = core.get(id);
                heroes.push(self.unit(
                    id,
                    id == lead,
                    extra.is_some(),
                    extra.and_then(|x| x["star"].as_u64()),
                ));
                if let Some(data) = extra {
                    equips.extend(self.gear(id, &data["items"])?);
                }
            }
            ensure!(seen.contains(lead), "统计组缺少阵容主力");
        } else {
            ensure!(
                strategy_id(&id) && as_id(&r["strategyId"]) == id,
                "攻略编号不一致"
            );
            let lead = self
                .by_refs(&r["heroId"], &V::Null)
                .context("攻略主力不属于本季")?;
            c["kind"] = json!("guide");
            c["tier"] = json!(strval(&r["tier"]).chars().take(3).collect::<String>());
            c["gameCode"] = r["jccCode"].clone();
            if code(&c).is_none() {
                c["gameCode"] = V::Null
            }
            for h in list(&r["heros"]) {
                let id = self
                    .by_refs(&h["id"], &h["key"])
                    .context("攻略弈子与赛季编号不一致")?;
                ensure!(seen.insert(id), "攻略弈子重复");
                let gear = self.gear(id, &h["tftEquips"])?;
                heroes.push(self.unit(id, id == lead, gear.len() >= 2, h["stars"].as_u64()));
                equips.extend(gear);
            }
            ensure!(seen.contains(lead), "攻略名单缺少主力");
        }
        ensure!((2..=12).contains(&heroes.len()), "成型阵容人数无效");
        c["traits"] = V::Array(self.active_traits(&heroes));
        c["heroes"] = V::Array(heroes);
        c["equips"] = V::Array(equips);
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catalog() -> Catalog {
        let mut c = Catalog::default();
        for id in ["1", "2"] {
            c.units.insert(
                id.into(),
                json!({"id":id,"price":5,"traits":["舞者"],"name":format!("形态{id}")}),
            );
            c.by_key.insert(format!("form{id}"), id.into());
            c.by_chess.insert(format!("80{id}"), id.into());
        }
        c.traits = vec![json!({"id":"9","name":"舞者","numList":"2|4"})];
        c.item_keys.insert("belt".into(), "7".into());
        c
    }
    fn row() -> V {
        json!({"id":38,"strategyId":38,"title":"舞者","heroId":"802","heros":[{"id":"801","key":"form1"},
        {"id":"802","key":"form2","stars":3,"tftEquips":["belt","belt"]}],"tier":"A",
        "jccCode":"【阵容码】#舞者#MTIzNDU2Nzg5","place":3.64,"won":22.1,"top4":55.1,"playRate":1.1})
    }
    #[test]
    fn guide_preserves_double_items_and_unknown_count() {
        let c = catalog().comp(&row()).unwrap();
        assert_eq!(c["heroes"][1]["isCarry"], true);
        assert_eq!(c["heroes"][1]["heroStarNum"], 3);
        assert_eq!(c["traits"][0]["num"], 2);
        assert_eq!(list(&c["equips"]).len(), 2);
        assert_eq!(c["sampleCount"], V::Null);
        assert_eq!(c["heroes"][1]["position"], V::Null);
        assert!(code(&c).is_some());
        let mut x = row();
        x["heros"][0]["key"] = json!("form2");
        assert!(catalog().comp(&x).is_err());
    }
    #[test]
    fn group_is_not_a_guide_or_a_level_sample() {
        let mut x = row();
        x.as_object_mut().unwrap().remove("heros");
        x["id"] = json!(format!("roster-{}", "e".repeat(64)));
        x["rosterGroup"] = json!({"heroes":["form1","form2"],"count":71,"namingHero":"form2",
          "coreHeroes":[{"hero":"form2","star":2,"items":["belt"]}]});
        let c = catalog().comp(&x).unwrap();
        assert_eq!(c["kind"], "roster");
        assert_eq!(c["sampleCount"], 71);
        assert_eq!(c["gameCode"], V::Null);
        assert_eq!(c["steps"], json!([]));
        x["rosterGroup"]["count"] = V::Null;
        assert!(catalog().comp(&x).is_err());
        assert!(!group_id("roster-arbitrary"));
    }
}
