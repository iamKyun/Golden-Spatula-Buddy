//! Adapt the public season catalog to stable, local game identities. Provider
//! keys, simulator codes and display names have different lifetimes.
use super::{as_id, list, strval, valid_id};
use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde_json::{json, Value as V};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

pub(super) fn bindings(set: u64) -> &'static V {
    static S19: LazyLock<V> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../seasons/19.json")).unwrap());
    match set {
        19 => &S19,
        _ => &V::Null,
    }
}

pub(super) fn plain(s: &str) -> String {
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
    static STAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"【[A-Z]+】").unwrap());
    let text = TAGS
        .replace_all(s, " ")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    STAT.replace_all(&text, |m: &regex::Captures<'_>| {
        match &m[0] {
            "【AD】" => "攻击力",
            "【AP】" => "法术强度",
            "【AS】" => "攻速",
            "【HP】" => "生命值",
            "【MP】" => "法力值",
            "【MANAREGEN】" => "法力回复",
            "【MR】" => "魔抗",
            "【ARMOR】" => "护甲",
            "【CRIT】" => "暴击率",
            "【CRITMULT】" => "暴击伤害",
            "【DA】" => "伤害增幅",
            "【SV】" => "全能吸血",
            "【DR】" => "伤害减免",
            "【DIST】" => " · ",
            "【GOLD】" => "",
            other => other,
        }
        .to_owned()
    })
    .replace("生命值生命值", "生命值")
    .replace("攻击力法术强度", "攻击力和法术强度")
    .replace("护甲魔抗", "护甲和魔抗")
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

fn unlock(s: &str) -> Option<String> {
    static MIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^需求等级[：:]\s*(\d{1,2})\s*").unwrap());
    let s = plain(s);
    (!s.is_empty()).then(|| MIN.replace(&s, "${1}级起;").into_owned())
}

fn normalized(name: &str) -> String {
    name.replace(['·', ' '], "")
}

fn name(row: &V) -> &str {
    row["jccname"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(strval(&row["name"]))
        .trim()
}

fn number(v: &V) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

// No default for an ambiguous form. Names, cost and traits must agree with
// the provider key even when the two forms happen to have the same cost.
fn hero_binding<'a>(catalog: &'a V, h: &V, traits: &[&str]) -> Result<&'a V> {
    let key = strval(&h["key"]);
    let name = normalized(strval(&h["displayName"]));
    let cost = number(&h["price"]).context("弈子费用缺失")?;
    let matches = |entry: &V| {
        let label = strval(&entry[1]);
        (normalized(label) == name
            || label
                .split_once('·')
                .is_some_and(|(base, _)| normalized(base) == name))
            && number(&entry[2]) == Some(cost)
            && list(&entry[3])
                .iter()
                .map(strval)
                .eq(traits.iter().copied())
    };
    let Some(all) = catalog["heroes"].as_object() else {
        return Ok(&V::Null);
    };
    if let Some(spec) = all.get(key) {
        ensure!(matches(spec), "弈子形态或费用不匹配 · {name}");
        return Ok(spec);
    }
    let mut candidates = all.values().filter(|r| matches(r));
    let row = candidates.next().context("本赛季暂未核对该弈子")?;
    ensure!(candidates.next().is_none(), "同名弈子形态不明确");
    Ok(row)
}

fn item_kind(kind: &str) -> &'static str {
    match kind {
        "part" => "基础装备",
        "common" => "成型装备",
        "guangming" => "光明武器",
        "aoen" => "神器装备",
        "zhuanzhi" | "zhuanzhiJgg" | "zhuanzhi2" => "转职纹章",
        _ => "特殊装备",
    }
}

fn augment_url(icon: &str) -> Option<String> {
    // Some S19 sprites reuse a previous season's artwork, e.g.
    // DeadlierCaps_3_.TFT_Set15. Keep this a single known filename.
    let mut parts = icon.split('.');
    token(parts.next()?).then_some(())?;
    if let Some(suffix) = parts.next() {
        let set = suffix.strip_prefix("TFT_Set")?;
        (valid_id(set) && parts.next().is_none()).then_some(())?;
    }
    Some(format!("https://static.datatft.com/images/hex2/{icon}.png"))
}

fn token(s: &str) -> bool {
    (1..=120).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn bind(map: &mut BTreeMap<String, String>, key: &str, id: &str) -> Result<()> {
    ensure!(
        token(key) && valid_id(id) && map.insert(key.to_owned(), id.to_owned()).is_none(),
        "赛季标识缺失或重复"
    );
    Ok(())
}

fn stable_id(spec: &V, external: &str, expected: &str) -> Result<String> {
    ensure!(
        !expected.is_empty() && expected.chars().count() <= 80,
        "资料名称无效"
    );
    if spec.is_null() {
        ensure!(valid_id(external), "资料编号无效");
        return Ok(external.to_owned());
    }
    ensure!(spec[1] == expected, "赛季资料名称不符 · {expected}");
    let id = as_id(&spec[0]);
    ensure!(valid_id(&id), "资料编号无效");
    Ok(id)
}

#[derive(Default)]
pub(super) struct Catalog {
    pub units: BTreeMap<String, V>,
    pub by_key: BTreeMap<String, String>,
    pub by_chess: BTreeMap<String, String>,
    pub unit_codes: BTreeMap<String, String>,
    pub item_keys: BTreeMap<String, String>,
    pub item_codes: BTreeMap<String, String>,
    pub hex_codes: BTreeMap<String, String>,
    pub items: Vec<V>,
    pub traits: Vec<V>,
    pub augments: Vec<V>,
    pub hex: BTreeMap<String, String>,
}
impl Catalog {
    pub fn parse(cat: &V, set: u64) -> Result<Self> {
        let data = |name: &str| list(&cat[format!("{name}{set}")]);
        let mut c = Self::default();
        let defs = bindings(set);
        let heroes = data("heros");
        let items = data("equips");
        ensure!(
            (30..=300).contains(&heroes.len()) && (40..=1000).contains(&items.len()),
            "赛季图鉴不完整"
        );
        if let Some(entries) = defs["heroes"].as_object() {
            ensure!(
                entries.len() == heroes.len(),
                "赛季名单发生变化，请等待适配"
            );
        }
        let mut trait_names = BTreeSet::new();
        let mut trait_ids = BTreeSet::new();
        for t in data("races").iter().chain(data("jobs")) {
            let key = strval(&t["key"]);
            let name = name(t);
            let spec = &defs["traits"][key];
            let native_id = if let Some(id) = number(&t["jobId"]) {
                format!("2{id}")
            } else {
                format!("1{}", number(&t["raceId"]).context("羁绊编号")?)
            };
            let id = stable_id(spec, &native_id, name)?;
            ensure!(
                trait_names.insert(name) && trait_ids.insert(id.clone()),
                "羁绊重复"
            );
            let mut tiers = BTreeMap::new();
            for row in list(&t["level"]) {
                let n = number(&row["level"])
                    .filter(|n| (1..=50).contains(n))
                    .context("羁绊档位无效")?;
                let text = plain(strval(&row["levelDesc"]));
                tiers.insert(n, format!("({n}){text}"));
            }
            let first = *tiers.keys().next().context("缺少羁绊档位")?;
            let levels = tiers
                .keys()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("|");
            let icon = strval(&spec[3]);
            let dir = strval(&defs["traitIconDir"]);
            let picture = (!icon.is_empty() && token(dir))
                .then(|| format!("https://game.gtimg.cn/images/lol/act/jkzlk/{dir}/trait/{icon}"));
            let tiers = tiers.into_values().collect::<Vec<_>>().join("|");
            let intro = plain(strval(&t["introduce"]));
            let rule = if intro.is_empty() { &tiers } else { &intro };
            c.traits.push(json!({"id":id,"checkId":spec[2].as_str().unwrap_or(&native_id),"name":name,"num":first,
                "numList":levels,"rule":rule,"tiers":tiers,"picture":picture}));
        }
        ensure!(c.traits.len() >= 10, "羁绊目录不完整");
        let mut item_ids = BTreeMap::new();
        for e in items {
            let key = strval(&e["key"]);
            let ext = as_id(&e["equipId"]);
            let id = stable_id(&defs["items"][key], &ext, name(e))?;
            ensure!(
                valid_id(&ext) && !item_ids.values().any(|i| i == &id),
                "装备编号无效或重复"
            );
            bind(&mut c.item_keys, key, &id)?;
            bind(&mut item_ids, &ext, &id)?;
            bind(&mut c.item_codes, strval(&e["code"]), &id)?;
        }
        for e in items {
            let ext = as_id(&e["equipId"]);
            let (first, second) = match strval(&e["formula"]).split_once(',') {
                Some((a, b)) => (item_ids.get(a), item_ids.get(b)),
                None => (None, None),
            };
            let icon = if matches!(ext.as_str(), "529" | "1529") {
                format!("{ext}x")
            } else {
                ext.clone()
            };
            c.items.push(json!({"id":item_ids[&ext],"name":name(e),"type":item_kind(strval(&e["type2"])),
                "basicDesc":plain(strval(&e["effectAttr"])),"descText":plain(strval(&e["effect"])),
                "synthesis1":first,"synthesis2":second,"picture":format!("https://static.datatft.com/images/equips/{icon}.png")}));
        }
        let mut seen_names = BTreeSet::new();
        for h in heroes {
            let key = strval(&h["key"]);
            let ext = as_id(&h["chessId"]);
            let mut traits: Vec<_> = list(&h["jobs"])
                .iter()
                .chain(list(&h["races"]))
                .map(strval)
                .collect();
            traits.sort_unstable();
            traits.dedup();
            ensure!(
                valid_id(&ext)
                    && !traits.is_empty()
                    && traits.iter().all(|n| trait_names.contains(n)),
                "弈子与羁绊不匹配"
            );
            let spec = hero_binding(defs, h, &traits)?;
            let base = normalized(strval(&h["displayName"]));
            let name = spec[1].as_str().unwrap_or(&base);
            let id = spec[0].as_str().unwrap_or(&ext);
            ensure!(
                !name.is_empty() && seen_names.insert(name.to_owned()),
                "弈子名称或形态重复"
            );
            let price = number(&h["price"])
                .filter(|v| (1..=15).contains(v))
                .context("弈子费用有误")?;
            let aliases: BTreeSet<_> = ["CN", "US"]
                .iter()
                .flat_map(|region| list(&h["searchNames"][*region]))
                .filter_map(V::as_str)
                .filter(|s| !s.is_empty() && *s != name && *s != base && s.chars().count() <= 40)
                .collect();
            let defaults: Vec<_> = strval(&h["recEquip"])
                .split(',')
                .filter_map(|i| item_ids.get(i.trim()))
                .take(3)
                .collect();
            bind(&mut c.by_key, key, id)?;
            bind(&mut c.by_chess, &ext, id)?;
            bind(&mut c.unit_codes, strval(&h["code"]), id)?;
            let unit = json!({"id":id,"name":name,"baseName":base,"traits":traits,"price":price,"aliases":aliases,
                "deploy":spec[4].as_bool().unwrap_or(false),"unlock":unlock(strval(&h["unlockDesc"])),
                "recommended":defaults,"dataTftId":ext,"role":plain(strval(&h["role"])),
                "skill":plain(strval(&h["skillName"])),"skillText":plain(strval(&h["skillDetail2"])) ,
                "picture":format!("https://static.datatft.com/images/heros/default/{ext}.jpg")});
            ensure!(
                c.units.insert(id.to_owned(), unit).is_none(),
                "同一弈子出现多次"
            );
        }
        if let Some(aliases) = defs["aliases"].as_object() {
            for (alias, target) in aliases {
                let id = c
                    .by_key
                    .get(strval(target))
                    .context("弈子别名缺少本季资料")?
                    .clone();
                bind(&mut c.by_key, alias, &id)?;
            }
        }
        if data("hexs").len() != 3 {
            bail!("强化资料不完整")
        }
        for (tier, level) in data("hexs").iter().enumerate() {
            for h in list(level) {
                let key = strval(&h["hexId"]);
                let spec = &defs["augments"][key];
                let label = name(h);
                let id = if spec.is_null() {
                    // An opaque provider ID must never accidentally become a verified model ID.
                    let code = stable_extension_id(key)?;
                    stable_id(&V::Null, &code, label)?
                } else {
                    ensure!(spec[2] == tier + 1, "强化档位不符 · {label}");
                    stable_id(spec, "", label)?
                };
                bind(&mut c.hex_codes, strval(&h["code"]), &id)?;
                ensure!(
                    c.hex.insert(id.clone(), label.to_owned()).is_none(),
                    "强化编号重复"
                );
                let icon = strval(&h["img"]);
                let picture = augment_url(icon);
                c.augments.push(json!({"id":id,"level":tier+1,"name":label,"descText":plain(strval(&h["desc"])),"icon":picture}));
            }
        }
        ensure!(c.augments.len() >= 90, "缺少本季强化符文");
        c.augments
            .sort_by_cached_key(|v| strval(&v["id"]).to_owned());
        super::forms::attach(&mut c.units);
        c.items.sort_by_cached_key(|v| strval(&v["id"]).to_owned());
        Ok(c)
    }

    pub fn by_refs(&self, by_id: &V, by_key: &V) -> Option<&str> {
        let id = as_id(by_id);
        let key = strval(by_key);
        match (id.is_empty(), key.is_empty()) {
            (true, false) => self.by_key.get(key),
            (false, true) => self.by_chess.get(&id),
            (false, false) => self
                .by_chess
                .get(&id)
                .filter(|v| self.by_key.get(key) == Some(*v)),
            _ => None,
        }
        .map(String::as_str)
    }
}

// Namespace for previously unseen augment IDs. A collision causes catalog
// validation to fail rather than silently changing an existing identity.
fn stable_extension_id(key: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    ensure!(!key.is_empty() && key.len() <= 160, "强化标识无效");
    let bytes = Sha256::digest(key.as_bytes());
    let n = u32::from_be_bytes(bytes[..4].try_into().unwrap());
    Ok(format!("9{n:010}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_name_needs_cost_and_form_traits() {
        let defs = bindings(19);
        let mut h = json!({"displayName":"阿卡丽","price":5,"key":"DA_AkaliKDA19"});
        let kda = ["K/DA"];
        let mut real = ["真实伤害", "说唱女王"];
        real.sort();
        assert_eq!(hero_binding(defs, &h, &kda).unwrap()[0], "5550");
        assert!(hero_binding(defs, &h, &real).is_err());
        h["key"] = json!("new-provider-id");
        assert_eq!(hero_binding(defs, &h, &real).unwrap()[0], "5551");
        assert!(hero_binding(defs, &h, &[]).is_err());
        h["price"] = json!(4);
        assert!(hero_binding(defs, &h, &kda).is_err());
        assert!(hero_binding(defs, &h, &real).is_err());
        assert!(bindings(20).is_null());
    }
    #[test]
    fn catalog_text_is_plain_and_unlock_has_level() {
        assert_eq!(
            unlock("需求等级：9<br>激活<strong>9</strong>个羁绊。").as_deref(),
            Some("9级起;激活 9 个羁绊。")
        );
        assert_eq!(
            plain("【AD】+35%【DIST】【CRIT】+35%"),
            "攻击力+35% · 暴击率+35%"
        );
        assert_eq!(
            plain("【EMO】获得10%【AS】和10%【DR】"),
            "【EMO】获得10%攻速和10%伤害减免"
        );
        assert_eq!(unlock(" <br> "), None);
        assert!(augment_url("DeadlierCaps_3_.TFT_Set15").is_some());
        for bad in ["", "a..b", "a/b", "a.TFT_Set0.png", "a?x=1", "a.TFT_Set"] {
            assert!(augment_url(bad).is_none());
        }
        assert_eq!(plain("每秒&nbsp;1%<br>直到结束"), "每秒 1% 直到结束");
    }
    #[test]
    fn refs_cannot_cross_match() {
        let mut cat = Catalog::default();
        cat.by_chess.insert("50".into(), "1".into());
        cat.by_key.insert("form2".into(), "2".into());
        assert_eq!(cat.by_refs(&json!(50), &V::Null), Some("1"));
        assert_eq!(cat.by_refs(&json!("50"), &json!("form2")), None);
        assert_eq!(cat.by_refs(&json!("xx"), &json!("form2")), None);
    }
}
