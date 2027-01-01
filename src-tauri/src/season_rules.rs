//! Small, reviewed exceptions to the ordinary game rules. Both the desktop
//! planner and the native action checks read this exact, bundled catalogue.
//! Neither a data sync nor an incoming model message can supply a ruleset.
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

const SOURCE: &str = include_str!("../season-rules.json");
static SEASONS: LazyLock<BTreeMap<u64, Rules>> =
    LazyLock::new(|| serde_json::from_str(SOURCE).expect("内置赛季规则格式错误"));

#[derive(Deserialize)]
pub(crate) struct Rules {
    #[serde(default)]
    plans: bool,
    traits: Traits,
    pub economy: Economy,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Traits {
    stars: Vec<String>,
    extra_evidence: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Economy {
    pub reserve: Vec<Augment>,
    pub cap: Vec<Augment>,
    pub xp_per_buy: Vec<Augment>,
    pub xp_price: Vec<Augment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Augment {
    pub id: String,
    pub name: String,
    pub value: u16,
}

pub(crate) fn get(db: &Value) -> Option<&'static Rules> {
    SEASONS.get(&db["set"].as_u64()?)
}

pub(crate) fn supports_plans(db: &Value) -> bool {
    get(db).is_some_and(|rules| rules.plans)
}

pub(crate) fn trait_weight(db: &Value, name: &str, star: u8) -> u8 {
    let Some(rules) = get(db) else { return 1 };
    if rules.traits.extra_evidence.iter().any(|t| t == name) {
        0
    } else if rules.traits.stars.iter().any(|t| t == name) {
        star
    } else {
        1
    }
}

// Populate the main WebView before evaluating any planner, without another
// IPC round trip, an async fetch, or a race with the first library event.
pub(crate) fn init_script() -> String {
    let json = serde_json::to_string(SOURCE).expect("无法序列化内置赛季规则");
    format!("Object.defineProperty(window,'__BUDDY_RULES__',{{value:JSON.parse({json})}});")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_synced_library_cannot_opt_in_to_another_season() {
        assert!(supports_plans(&json!({"set":19})));
        for set in [Value::Null, json!("19"), json!(-1), json!(999)] {
            let db = json!({"set":set,"plans":true,"version":"19.2d"});
            assert!(!supports_plans(&db));
            assert_eq!(trait_weight(&db, "K/DA", 3), 1);
            assert_eq!(trait_weight(&db, "合奏", 3), 1);
        }
    }
}
