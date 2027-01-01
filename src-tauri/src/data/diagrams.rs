//! Strategy diagrams are optional. A missing diagram must never suppress a
//! valid roster, or manufacture a player's positions or a statistical sample.
use super::{as_id, catalog::Catalog, list, strval};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value as V};
use std::{collections::BTreeSet, sync::LazyLock};

pub(super) fn snapshot(set: u64, patch: &str, id: &str) -> &'static V {
    static S19: LazyLock<V> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../seasons/19.2d.json")).unwrap());
    if S19["set"] == set && S19["version"] == patch {
        &S19["guides"][id]
    } else {
        &V::Null
    }
}

fn grid(measured: &V, catalog: &Catalog) -> Option<Vec<(String, String)>> {
    let map = measured.as_object()?;
    let mut used = BTreeSet::new();
    let mut cells = Vec::new();
    for (id, n) in map {
        let index = n.as_u64()?;
        if index >= 28 || !used.insert(index) || !catalog.units.contains_key(id) {
            return None;
        }
        cells.push((id.clone(), format!("{},{}", index / 7 + 1, index % 7 + 1)));
    }
    Some(cells)
}

fn lead(c: &V) -> Option<&str> {
    list(&c["heroes"]).iter().find(|h| h["isCarry"] == true)?["heroId"].as_str()
}

pub(super) fn apply(c: &mut V, source: &V, catalog: &Catalog) -> bool {
    if c["kind"] != "guide"
        || source["lead"].as_str().is_none()
        || source["lead"].as_str() != lead(c)
    {
        return false;
    }
    let Some(cells) = grid(&source["positions"], catalog) else {
        return false;
    };
    let current = list(&c["heroes"]);
    if current.is_empty()
        || cells.len() != current.len()
        || current
            .iter()
            .any(|h| !cells.iter().any(|(id, _)| h["heroId"] == *id))
    {
        return false;
    }
    let mut allowed = vec![];
    if let Some(req) = source.get("requires") {
        let Some(key) = req.as_str().filter(|s| catalog.hex.contains_key(*s)) else {
            return false;
        };
        allowed.push(json!({"type":"hex","value":key,"tag":""}));
    }
    let mut names = vec![];
    for id in list(&source["augments"]).iter().take(9) {
        if let Some(name) = catalog.hex.get(strval(id)) {
            if !names.contains(&name) {
                names.push(name)
            }
        }
    }
    let mut opening = vec![];
    if let Some(plan) = grid(&source["opening"], catalog).filter(|g| (2..=7).contains(&g.len())) {
        for (id, pos) in plan {
            opening.push(json!({"heroId":id,"position":pos}));
        }
    }
    // Keep the opening separate from steps, which represent measured samples
    // and can affect live purchases. These are diagrams for the guide only.
    for h in c["heroes"].as_array_mut().unwrap() {
        if let Some((_, p)) = cells.iter().find(|(id, _)| h["heroId"] == *id) {
            h["position"] = json!(p);
        }
    }
    c["opening"] = V::Array(opening);
    c["augments"] = json!(names);
    if !allowed.is_empty() {
        c["conditions"] = V::Array(allowed);
    }
    true
}

fn layout(url: &str, set: u64, catalog: &Catalog) -> Option<(V, Vec<String>)> {
    let token = url.strip_prefix("https://jcc.datatft.com/team-builder/")?;
    if !token.is_ascii() || token.len() > 700 {
        return None;
    }
    let text = token
        .strip_suffix(&format!("s{set}"))?
        .replace("%7C", "|")
        .replace("%7c", "|")
        .replace("%5E", "^")
        .replace("%5e", "^");
    let (mut s, hex) = text.split_once('|').unwrap_or((&text, ""));
    if hex.len() % 2 != 0 || hex.len() > 40 {
        return None;
    }
    let mut cells = json!({});
    let mut used = BTreeSet::new();
    while !s.is_empty() {
        let pos = "ABCDEFGHIJKLMNOPQRSTUVWXYZab".find(s.chars().next()?)?;
        if !used.insert(pos) {
            return None;
        }
        let code = s.get(1..3)?;
        // Extra diagram objects (e.g. a drum) are not shop champions.
        if let Some(id) = catalog.unit_codes.get(code) {
            if cells.get(id).is_some() {
                return None;
            }
            cells[id] = json!(pos);
        } else if !code.starts_with('z') {
            return None;
        }
        s = s.get(3..)?;
        if let Some(n) = s.chars().next().and_then(|ch| ch.to_digit(10)) {
            if n > 3 {
                return None;
            }
            s = s.get(1 + n as usize * 2..)?;
        }
        if s.starts_with('*') {
            s = s.get(2..)?
        }
        if s.starts_with('_') {
            s = s.get(3..)?
        }
        while s.starts_with('^') {
            s = s.get(2..)?
        }
        if s.starts_with('-') {
            s = s.get(2..)?
        }
    }
    let ids = (0..hex.len())
        .step_by(2)
        .filter_map(|i| catalog.hex_codes.get(&hex[i..i + 2]).cloned())
        .collect();
    Some((cells, ids))
}

pub(super) fn parse(raw: &V, c: &V, cat: &Catalog, set: u64) -> Result<V> {
    ensure!(
        c["kind"] == "guide"
            && c["compId"] == as_id(&raw["id"])
            && c["name"] == raw["title"]
            && lead(c).is_some()
            && cat.by_refs(&raw["heroId"], &V::Null) == lead(c)
            && strval(&c["gameCode"]) == strval(&raw["jccCode"]),
        "攻略已变化，请先同步阵容库"
    );
    let (positions, augments) =
        layout(strval(&raw["teamUrl"]), set, cat).context("攻略站位与本赛季不符")?;
    let early = layout(strval(&raw["earlyTeamUrl"]), set, cat).map(|x| x.0);
    let detail = json!({"lead":lead(c),"positions":positions,"opening":early,"augments":augments});
    ensure!(
        apply(&mut c.clone(), &detail, cat),
        "站位名单与当前阵容不符"
    );
    Ok(detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagram_needs_exact_set_slots_and_roster() {
        let mut cat = Catalog::default();
        for (code, id) in [("AU", "1"), ("AC", "2")] {
            cat.units.insert(id.to_owned(), json!({"id":id}));
            cat.unit_codes.insert(code.into(), id.into());
        }
        let url = "https://jcc.datatft.com/team-builder/AAU2CuDx*3-1DzCbAC%5En-1%7CZZs5";
        let (map, _) = layout(url, 5, &cat).unwrap();
        assert_eq!(map, json!({"1":0,"2":27}));
        assert!(layout(url, 4, &cat).is_none());
        assert!(layout(&url.replace("bAC", "AAC"), 5, &cat).is_none());
        assert!(layout(&url.replace("bAC", "bZZ"), 5, &cat).is_none());
        let mut c = json!({"kind":"guide","heroes":[{"heroId":"1","isCarry":true},{"heroId":"2"}],"steps":[]});
        let original = c.clone();
        assert!(!apply(
            &mut c,
            &json!({"lead":"1","positions":{"1":1,"2":1}}),
            &cat
        ));
        assert!(!apply(&mut c, &json!({"lead":"2","positions":map}), &cat));
        assert!(!apply(
            &mut c,
            &json!({"lead":"1","positions":map,"requires":"42"}),
            &cat
        ));
        assert_eq!(c, original);
        assert!(apply(
            &mut c,
            &json!({"lead":"1","positions":map,"opening":map}),
            &cat
        ));
        assert_eq!(c["heroes"][1]["position"], "4,7");
        assert_eq!(list(&c["opening"]).len(), 2);
        assert_eq!(c["steps"], json!([]));
    }
    #[test]
    fn no_preloaded_guide_for_another_patch() {
        assert!(snapshot(19, "19.2d", "16402").is_object());
        assert_eq!(snapshot(19, "19.2e", "16402"), &V::Null);
        assert_eq!(snapshot(18, "19.2d", "16402"), &V::Null);
    }
}
