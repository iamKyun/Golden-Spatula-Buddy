//! Optional, locally prepared encyclopedia. Never fetch assets during an analysis.
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::Path,
};

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const PAGE: &str = "https://jcc.qq.com/ingame/#/view-buff-mode19s20-l3";
const BASE: &str = "https://game.gtimg.cn/images/lol/act/jkzlk/js";
const SOURCES: [&str; 7] = ["chess", "hex", "mission", "equip", "trait", "job", "race"];

#[derive(Default)]
pub(super) struct Catalog {
    version: Option<String>,
    rows: BTreeMap<&'static str, BTreeMap<String, Value>>,
    trait_names: BTreeMap<String, Option<String>>,
}

impl Catalog {
    pub(super) fn load(dir: &Path, db: &Value) -> Self {
        Self::read(dir, db).unwrap_or_default()
    }

    fn read(dir: &Path, db: &Value) -> Option<Self> {
        let file = File::open(dir.join("official.json")).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return None;
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        let raw: Value = serde_json::from_slice(&bytes).ok()?;
        Self::checked(&raw, db)
    }

    fn checked(raw: &Value, db: &Value) -> Option<Self> {
        let patch = raw["officialVersion"].as_str()?;
        let revision = patch.strip_prefix("19.19.")?;
        let local = db["version"].as_str()?.strip_prefix("19.")?;
        let sources = &raw["sources"];
        if local.is_empty()
            || revision.is_empty()
            || !revision.bytes().all(|b| b.is_ascii_digit())
            || db["set"] != 19
            || raw["set"] != db["set"]
            || raw["version"] != db["version"]
            || raw["format"] != 1
            || raw["season"] != "S20"
            || raw["source"] != PAGE
            || sources["manifest"] != format!("{BASE}/config/versiondataconfig.js")
            || SOURCES
                .iter()
                .any(|key| sources[*key] != format!("{BASE}/19/{patch}-S20/{key}.js"))
        {
            return None;
        }
        let mut catalog = Self::default();
        for table in ["heroes", "traits", "items", "augments"] {
            let official = raw[table].as_object()?;
            let mut seen = BTreeSet::new();
            let mut rows = BTreeMap::new();
            for local in db[table].as_array()? {
                let id = local["id"].as_str()?;
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || !seen.insert(id) {
                    return None;
                }
                if table == "traits" {
                    // A partial supplement cannot disambiguate a repeated local name.
                    catalog
                        .trait_names
                        .entry(local["name"].as_str()?.to_owned())
                        .and_modify(|id| *id = None)
                        .or_insert_with(|| Some(id.to_owned()));
                }
                if table == "augments" && db["hex"][id] != local["name"] {
                    continue;
                }
                if let Some(row) = official.get(id).and_then(|r| check_row(table, local, r)) {
                    rows.insert(id.to_owned(), row);
                }
            }
            if !rows.is_empty() {
                catalog.rows.insert(table, rows);
            }
        }
        if !catalog.rows.is_empty() {
            catalog.version = Some(patch.to_owned());
        }
        Some(catalog)
    }

    pub(super) fn get(&self, table: &str, id: &str) -> Option<&Value> {
        let rows = self.rows.get(table)?;
        if table == "traits" {
            if let Some(alias) = self.trait_names.get(id) {
                let target = alias.as_deref()?;
                if id != target && rows.contains_key(id) {
                    return None;
                }
                return rows.get(target);
            }
        }
        rows.get(id)
    }

    pub(super) fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

fn clean(value: &Value, limit: usize) -> Option<&str> {
    let text = value.as_str()?;
    (text.chars().count() <= limit && !text.chars().any(char::is_control)).then_some(text)
}

// Return a small allowlist only. Local notes, URLs, image paths and unknown keys
// must not reach the coach, even if present in an edited JSON file.
fn check_row(table: &str, local: &Value, row: &Value) -> Option<Value> {
    let id = local["id"].as_str()?;
    let name = clean(&local["name"], 64)?;
    let desc = clean(&row["desc"], 1024)?;
    let source_id = if table == "heroes" {
        format!("1{id}")
    } else {
        id.to_owned()
    };
    if name.is_empty()
        || row["verified"] != true
        || row["officialId"] != source_id
        || row["id"] != id
        || row["name"] != name
    {
        return None;
    }
    let mut out = json!({"id":id, "name":name, "verified":true, "desc":desc});
    match table {
        "heroes" => {
            let skill = clean(&row["skill"], 64)?;
            if skill.is_empty()
                || desc.is_empty()
                || skill.contains("://")
                || desc.contains("://")
                || row["price"].as_u64()? != local["price"].as_u64()?
                || row["traits"].as_array()? != local["traits"].as_array()?
                || !row["traits"]
                    .as_array()?
                    .iter()
                    .all(|t| clean(t, 64).is_some())
            {
                return None;
            }
            out["skill"] = skill.into();
            out["price"] = local["price"].clone();
            out["traits"] = local["traits"].clone();
            let verified = row["unlockVerified"] == true
                && row["unlock"] == local["unlock"]
                && (row["unlock"].is_null() || clean(&row["unlock"], 512).is_some());
            out["unlockVerified"] = verified.into();
            if verified {
                out["unlock"] = local["unlock"].clone();
            }
        }
        "traits" => {
            if row["desc"] != local["rule"] {
                return None;
            }
            for field in ["checkId", "numList", "tiers"] {
                if clean(&row[field], 1024)? != local[field].as_str()? {
                    return None;
                }
                out[field] = local[field].clone();
            }
        }
        "items" => {
            let basic = clean(&row["basicDesc"], 512)?;
            if desc != local["descText"].as_str().unwrap_or_default()
                || basic != local["basicDesc"].as_str().unwrap_or_default()
            {
                return None;
            }
            out["basicDesc"] = basic.into();
            for field in ["synthesis1", "synthesis2"] {
                if clean(&row[field], 16)? != local[field].as_str()? {
                    return None;
                }
                out[field] = local[field].clone();
            }
        }
        "augments" => {
            if desc.is_empty()
                || row["desc"] != local["descText"]
                || row["level"].as_u64()? != local["level"].as_u64()?
            {
                return None;
            }
            out["level"] = local["level"].clone();
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Value, Value) {
        let db = json!({
            "set":19, "version":"19.2d",
            "heroes":[{"id":"7552","name":"史密奇","price":5,"traits":["爵士乐"],"unlock":"9级起，9个非单人羁绊"}],
            "traits":[{"id":"20","checkId":"30","name":"爵士乐","numList":"2|4","rule":"效果","tiers":"档位"}],
            "items":[{"id":"11","name":"散件","basicDesc":"属性","descText":null,"synthesis1":"0","synthesis2":"0"}],
            "augments":[{"id":"30009","name":"投资++","level":3,"descText":"回合开始计算"}],
            "hex":{"30009":"投资++"}
        });
        let mut raw = json!({
            "set":19,"version":"19.2d","season":"S20","officialVersion":"19.19.4",
            "format":1,"source":PAGE,"sources":{"manifest":format!("{BASE}/config/versiondataconfig.js")},
            "heroes":{"7552":{"id":"7552","officialId":"17552","name":"史密奇","price":5,
                "traits":["爵士乐"],"skill":"节奏上扬","desc":"技能说明","verified":true,
                "unlockVerified":true,"unlock":"9级起，9个非单人羁绊","private":"不可传出"}},
            "traits":{"20":{"id":"20","officialId":"20","name":"爵士乐","checkId":"30","numList":"2|4",
                "desc":"效果","tiers":"档位","verified":true}},
            "items":{"11":{"id":"11","officialId":"11","name":"散件","basicDesc":"属性","desc":"",
                "synthesis1":"0","synthesis2":"0","verified":true}},
            "augments":{"30009":{"id":"30009","officialId":"30009","name":"投资++","level":3,
                "desc":"回合开始计算","verified":true}}
        });
        for key in SOURCES {
            raw["sources"][key] = format!("{BASE}/19/19.19.4-S20/{key}.js").into();
        }
        (raw, db)
    }

    #[test]
    fn file_fallback_and_whitelisted_fields() {
        let dir = tempfile::tempdir().unwrap();
        let (raw, db) = fixture();
        let path = dir.path().join("official.json");
        assert!(Catalog::load(dir.path(), &db).version().is_none());
        std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        let data = Catalog::load(dir.path(), &db);
        assert_eq!(data.version(), Some("19.19.4"));
        let hero = data.get("heroes", "7552").unwrap();
        assert_eq!(hero["unlock"], db["heroes"][0]["unlock"]);
        assert!(hero.get("private").is_none());
        assert!(data.get("items", "11").is_some());
        assert_eq!(data.get("traits", "爵士乐").unwrap()["id"], "20");
        assert_eq!(data.get("augments", "30009").unwrap()["level"], 3);
        File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert!(Catalog::load(dir.path(), &db).version().is_none());
    }

    #[test]
    fn wrong_patch_set_source_and_ambiguous_trait_fail_closed() {
        let (raw, mut db) = fixture();
        for key in ["version", "set", "source", "officialVersion", "season"] {
            let mut bad = raw.clone();
            bad[key] = "wrong".into();
            assert!(Catalog::checked(&bad, &db).is_none());
        }
        let mut bad = raw.clone();
        bad["sources"]["mission"] = "https://example.invalid/mission.js".into();
        assert!(Catalog::checked(&bad, &db).is_none());
        db["traits"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"99","name":"爵士乐"}));
        let data = Catalog::checked(&raw, &db).unwrap();
        assert!(data.get("traits", "爵士乐").is_none());
        assert!(data.get("traits", "20").is_some());
    }

    #[test]
    fn inconsistent_rules_do_not_leak_into_lookup() {
        let (mut raw, db) = fixture();
        raw["heroes"]["7552"]["unlock"] = "8个即可".into();
        raw["traits"]["20"]["numList"] = "1|2".into();
        raw["augments"]["30009"]["name"] = "投资+".into();
        raw["items"]["11"]["synthesis1"] = "13".into();
        let data = Catalog::checked(&raw, &db).unwrap();
        let hero = data.get("heroes", "7552").unwrap();
        assert_eq!(hero["unlockVerified"], false);
        assert!(hero.get("unlock").is_none());
        assert!(data.get("traits", "20").is_none());
        assert!(data.get("augments", "30009").is_none());
        assert!(data.get("items", "11").is_none());
        raw["heroes"]["7552"]["traits"] = json!(["别的羁绊"]);
        assert!(Catalog::checked(&raw, &db).unwrap().version().is_none());
    }
}
