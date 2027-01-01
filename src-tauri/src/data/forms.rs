//! Match only evidence printed with this unit. A team-wide trait, a nearby
//! price or a favourite composition can never resolve a bare shared name.
use super::{list, strval, valid_id};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn signatures<'a>(units: impl Iterator<Item = &'a Value>) -> BTreeMap<String, BTreeSet<String>> {
    let mut families = BTreeMap::<&str, Vec<&Value>>::new();
    let mut reserved = BTreeSet::new();
    for h in units {
        let base = strval(&h["baseName"]);
        let full = strval(&h["name"]);
        reserved.insert(full.to_uppercase());
        if !base.is_empty() && base.chars().count() <= 24 && valid_id(strval(&h["id"])) {
            families.entry(base).or_default().push(h);
        }
    }
    let mut owner = BTreeMap::new();
    for (base, group) in families {
        if group.len() < 2 {
            continue;
        }
        for h in &group {
            let id = strval(&h["id"]);
            let Some(price) = h["price"].as_u64().filter(|n| (1..=15).contains(n)) else {
                continue;
            };
            let mut hints = BTreeSet::new();
            if group.iter().all(|other| {
                other["id"] == id || other["price"].is_u64() && other["price"] != price
            }) {
                hints.insert(format!("{price}费"));
            }
            for t in list(&h["traits"]) {
                let trait_name = strval(t);
                if trait_name.is_empty()
                    || trait_name.chars().count() > 16
                    || !trait_name
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '/' | '&' | '·' | ' '))
                    || group.iter().any(|other| {
                        other["id"] != id
                            && (!other["traits"].is_array() || list(&other["traits"]).contains(t))
                    })
                {
                    continue;
                }
                hints.insert(trait_name.to_owned());
                if trait_name.contains('/') {
                    hints.insert(trait_name.replace('/', ""));
                }
            }
            for hint in hints {
                if hint.is_empty() {
                    continue;
                }
                for key in [
                    format!("{base}{hint}"),
                    format!("{hint}{base}"),
                    format!("{base}({hint})"),
                    format!("{base}（{hint}）"),
                ] {
                    if reserved.contains(&key.to_uppercase()) {
                        continue;
                    }
                    owner
                        .entry(key.to_uppercase())
                        .and_modify(|v: &mut Option<&str>| {
                            if *v != Some(id) {
                                *v = None;
                            }
                        })
                        .or_insert(Some(id));
                }
            }
        }
    }
    let mut result = BTreeMap::<String, BTreeSet<String>>::new();
    for (key, who) in owner {
        if let Some(id) = who {
            result.entry(id.to_owned()).or_default().insert(key);
        }
    }
    result
}

pub(super) fn attach(units: &mut BTreeMap<String, Value>) {
    for (id, labels) in signatures(units.values()) {
        if let Some(h) = units.get_mut(&id) {
            h["formLabels"] = json!(labels);
        }
    }
}

pub(super) fn valid(units: &[Value]) -> bool {
    let mut expected = signatures(units.iter());
    units
        .iter()
        .all(|h| match expected.remove(strval(&h["id"])) {
            Some(keys) => h["formLabels"] == json!(keys),
            None => h.get("formLabels").is_none(),
        })
        && expected.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_distinct_cost_or_trait_resolves_a_shared_base() {
        let mut a =
            json!({"id":"1","name":"青羽·晨","baseName":"青羽","price":5,"traits":["A/B","护卫"]});
        let b =
            json!({"id":"2","name":"青羽·暮","baseName":"青羽","price":5,"traits":["乐队","护卫"]});
        let both = signatures([&a, &b].into_iter());
        assert!(both["1"].contains("青羽（AB）") && both["2"].contains("乐队青羽"));
        for bare in ["青羽", "5费青羽", "青羽护卫", "护卫青羽"] {
            assert!(!both.values().any(|v| v.contains(bare)));
        }
        a["price"] = json!(4);
        let distinct = signatures([&a, &b].into_iter());
        assert!(distinct["1"].contains("4费青羽") && !distinct["2"].contains("4费青羽"));
        let mut units = BTreeMap::from([("1".to_string(), a), ("2".to_string(), b)]);
        attach(&mut units);
        let mut v = units.into_values().collect::<Vec<_>>();
        assert!(valid(&v));
        v[0]["formLabels"] = json!(["青羽"]);
        assert!(!valid(&v));
    }
}
