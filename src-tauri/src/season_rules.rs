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
    #[serde(default, rename = "pcShopColors")]
    pub pc_shop_colors: BTreeMap<u8, [u8; 3]>,
    #[serde(default, rename = "exclusiveForms")]
    forms: Vec<[Form; 2]>,
    #[serde(default, rename = "fieldCopies")]
    field_copies: Vec<Form>,
    #[serde(default, rename = "withdrawnIdentityLabels")]
    withdrawn_identity_labels: BTreeMap<String, Vec<Form>>,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    id: String,
    name: String,
}

// Form identity is scoped to a season and a checked pair of names. Neither a
// shared display name nor a team-wide trait is an exclusivity rule.
pub(crate) fn opposite_form(db: &Value, id: &str) -> Option<&'static str> {
    let pair = get(db)?
        .forms
        .iter()
        .find(|p| p.iter().any(|u| u.id == id))?;
    if pair[0].id == pair[1].id
        || !pair
            .iter()
            .all(|u| crate::synergy::name(db, &u.id) == Some(u.name.as_str()))
    {
        return None;
    }
    pair.iter().find(|u| u.id != id).map(|u| u.id.as_str())
}

pub(crate) fn get(db: &Value) -> Option<&'static Rules> {
    SEASONS.get(&db["set"].as_u64()?)
}

// Only the audited graph and matching roster entry are affected. Future
// graphs can re-enable the label without changing the recognition loop.
pub(crate) fn withdrawn_identity_label(
    set: u64,
    sha256: &str,
    id: &str,
    roster: &[(String, String)],
) -> bool {
    SEASONS
        .get(&set)
        .and_then(|r| r.withdrawn_identity_labels.get(sha256))
        .is_some_and(|labels| {
            labels.iter().any(|label| {
                label.id == id
                    && roster
                        .iter()
                        .any(|(key, name)| key == id && name == &label.name)
            })
        })
}

// A detachable copy shares its owner's name, star and equipment. A single
// visible bar is ambiguous too, since the other bodies can be obscured.
pub(crate) fn field_copies(db: &Value) -> Vec<&'static str> {
    get(db)
        .into_iter()
        .flat_map(|r| &r.field_copies)
        .filter(|u| crate::synergy::name(db, &u.id) == Some(u.name.as_str()))
        .map(|u| u.id.as_str())
        .collect()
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
    fn forms_require_the_season_and_both_names() {
        let mut db = json!({"set":19, "heroes":[{"id":"5550","name":"阿卡丽·K/DA"},
            {"id":"5551","name":"阿卡丽·真实伤害"}]});
        assert_eq!(opposite_form(&db, "5550"), Some("5551"));
        assert_eq!(opposite_form(&db, "5551"), Some("5550"));
        assert_eq!(opposite_form(&db, "12"), None);
        db["set"] = json!(20);
        assert_eq!(opposite_form(&db, "5550"), None);
        db["set"] = json!(19);
        db["heroes"][1]["name"] = json!("阿卡丽");
        assert_eq!(opposite_form(&db, "5550"), None);
    }

    #[test]
    fn field_copies_require_the_season_and_identity() {
        let mut db = json!({"set":19,"heroes":[{"id":"7560","name":"洛"}]});
        assert_eq!(field_copies(&db), ["7560"]);
        db["set"] = json!(20);
        assert!(field_copies(&db).is_empty());
        db["set"] = json!(19);
        db["heroes"][0]["name"] = json!("其他");
        assert!(field_copies(&db).is_empty());
    }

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
