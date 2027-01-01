use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Local, Utc};
use regex::Regex;
use reqwest::blocking::Client;
use serde_json::{json, Value as V};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        LazyLock, Mutex,
    },
    time::Duration,
};

const HOST: &str = "https://www.dataj.cc";
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:【阵容码】|〖阵容码〗)#[^#\r\n]{0,100}#[A-Za-z0-9+/=_-]{8,200}$").unwrap()
});
// Only return the selected share blocks, never the surrounding chat.
pub fn share_texts(text: &str) -> Vec<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new("【阵容码】|〖阵容码〗").unwrap());
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9+/=_-]+").unwrap());
    if text.len() > 12288 {
        return Vec::new();
    }
    let text = text
        .replace(['\u{200b}', '\u{feff}', '\u{2060}'], "")
        .replace('＃', "#");
    let marks: Vec<_> = MARK.find_iter(&text).collect();
    if !(1..=8).contains(&marks.len()) {
        return Vec::new();
    }
    // Reject incomplete batches instead of silently locking the only valid entry.
    let parse = |(i, mark): (usize, &regex::Match<'_>)| -> Option<String> {
        let end = marks.get(i + 1).map_or(text.len(), |m| m.start());
        let (title, tail) = text[mark.end()..end]
            .trim_start()
            .strip_prefix('#')?
            .split_once('#')?;
        let title = title.replace(['\r', '\n'], "");
        let mut rest = tail.trim_start();
        let mut token = PART.find(rest)?.as_str().to_owned();
        // Rejoin soft-wrapped lines only when they form one complete 30-digit share ID.
        let mut joined = token.clone();
        while joined.len() < 40 {
            rest = &rest[PART.find(rest)?.end()..];
            if !rest.starts_with(char::is_whitespace) {
                break;
            }
            rest = rest.trim_start();
            let Some(part) = PART.find(rest) else { break };
            joined.push_str(part.as_str());
        }
        if joined.len() == 40
            && joined != token
            && STANDARD
                .decode(&joined)
                .is_ok_and(|v| v.len() == 30 && v.iter().all(u8::is_ascii_digit))
        {
            token = joined;
        }
        let code = format!("{}#{}#{token}", mark.as_str(), title.trim());
        CODE.is_match(&code).then_some(code)
    };
    marks
        .iter()
        .enumerate()
        .map(parse)
        .collect::<Option<_>>()
        .unwrap_or_default()
}
pub fn share_text(text: &str) -> Option<String> {
    let mut codes = share_texts(text);
    if codes.len() == 1 {
        codes.pop()
    } else {
        None
    }
}
pub fn code(c: &V) -> Option<&str> {
    c["gameCode"].as_str().filter(|s| CODE.is_match(s))
}
pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 12 && s.bytes().all(|x| x.is_ascii_digit())
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn strval(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn as_id(v: &V) -> String {
    if v.is_number() {
        v.to_string()
    } else {
        strval(v).to_owned()
    }
}
fn clean(v: &V) -> String {
    strval(v).replace(['·', ' '], "")
}
fn project(v: &V, keys: &[&str]) -> V {
    let mut out = json!({});
    for k in keys {
        out[*k] = v[*k].clone();
    }
    out
}
pub fn stale(db: &V) -> bool {
    db.get("heroStats").is_none()
        || (db["set"] == 19 && db["traits"][0].get("rule").is_none())
        || DateTime::parse_from_rfc3339(strval(&db["updated"]))
            .map_or(true, |t| (Utc::now() - t.to_utc()).num_hours() >= 4)
}
pub fn valid(db: &V) -> bool {
    db["set"].is_u64()
        && db["version"].is_string()
        && list(&db["heroes"]).len() > 30
        && list(&db["traits"]).len() > 10
        && list(&db["comps"]).iter().any(|c| code(c).is_some())
        && list(&db["comps"]).iter().all(|c| {
            valid_id(strval(&c["compId"]))
                && c["name"].is_string()
                && c["sampleCount"].is_number()
                && c["top4Rate"].is_number()
                && c["topRate"].is_number()
                && c["avgPlacement"].is_number()
                && !list(&c["heroes"]).is_empty()
                && c["heroes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|h| valid_id(strval(&h["heroId"])))
                && ["traits", "equips", "conditions", "steps", "augments"]
                    .iter()
                    .all(|k| c[*k].is_array())
        })
        && ["heroes", "items", "traits"]
            .iter()
            .all(|k| list(&db[*k]).iter().all(|i| valid_id(strval(&i["id"]))))
}
pub fn load(dir: &Path) -> Option<V> {
    let content = fs::read(dir.join("library.json")).ok()?;
    serde_json::from_slice(&content).ok().filter(valid)
}
pub fn is_icon(s: &str) -> bool {
    static PAT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[0-9]{1,3}-[hti][0-9]{1,12}\.png$").unwrap());
    PAT.is_match(s)
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("new");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(())
}
fn fetch(client: &Client, url: &str, limit: u64) -> Result<Vec<u8>> {
    let response = client.get(url).send()?.error_for_status()?;
    let mut bytes = Vec::new();
    response.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "内容超出大小限制");
    Ok(bytes)
}
fn get(client: &Client, path: &str) -> Result<V> {
    let v: V = serde_json::from_slice(&fetch(
        client,
        &format!("{HOST}/api/web/{path}"),
        8_000_000,
    )?)?;
    ensure!(
        v["success"] == true && !v["data"].is_null(),
        "网站暂时没有数据"
    );
    Ok(v["data"].clone())
}
struct Season {
    units: Vec<V>,
    traits: Vec<V>,
    by_id: BTreeMap<String, String>,
    names: BTreeMap<String, String>,
    thresholds: BTreeMap<String, (V, V)>,
}
// A shared display name does not imply a shared shop card or mission.
fn hero_name(hero: &V, set: u32) -> String {
    let name = clean(&hero["name"]);
    match (set, name.as_str(), strval(&hero["heroPaint"])) {
        (19, "阿卡丽", "s19_akali_kda") => "阿卡丽·K/DA".into(),
        (19, "阿卡丽", "s19_akali_td") => "阿卡丽·真实伤害".into(),
        _ => name,
    }
}

impl Season {
    fn new(cat: &V, set: u32, version: &str) -> Result<Self> {
        let mut names = BTreeMap::new();
        let mut canonical = BTreeMap::new();
        let mut units = vec![];
        let mut thresholds = BTreeMap::new();
        let mut primary = BTreeMap::<String, V>::new();
        for t in list(&cat["trait"]) {
            let n = strval(&t["name"]).to_owned();
            thresholds.insert(as_id(&t["id"]), (t["name"].clone(), t["num"].clone()));
            if primary
                .get(&n)
                .is_none_or(|v| v["num"].as_i64() > t["num"].as_i64())
            {
                let mut row = project(t, &["id", "checkId", "name", "num", "numList", "picture"]);
                // Template counters in the catalog are not live measurements.
                let effect = |key: &str| {
                    let text = strval(&t[key])
                        .split("当前客串：")
                        .next()
                        .unwrap_or_default();
                    json!(text
                        .replace("(0/7)", "")
                        .replace("当前：0额外【生命上限】", "")
                        .trim())
                };
                row["rule"] = effect("prefix");
                row["tiers"] = effect("desc2Text");
                primary.insert(n, row);
            }
        }
        for h in list(&cat["hero"]) {
            let full = strval(&h["id"]);
            if full.len() != 5
                || !full.starts_with('1')
                || !valid_id(full)
                || !b"123457".contains(&full.as_bytes()[1])
                || h["heroType"] != 0
            {
                continue;
            }
            let id = full[1..].to_owned();
            let name = hero_name(h, set);
            if canonical.contains_key(&name) {
                continue;
            }
            names.insert(id.clone(), name.clone());
            canonical.insert(name.clone(), id.clone());
            let raw = format!("{}|{}", strval(&h["jobId"]), strval(&h["raceId"]));
            let keys: BTreeSet<_> = raw.split('|').collect();
            let mut seen = BTreeSet::new();
            let traits: Vec<_> = list(&cat["trait"])
                .iter()
                .filter(|t| keys.contains(strval(&t["checkId"])) && seen.insert(strval(&t["name"])))
                .map(|t| &t["name"])
                .collect();
            let mut aliases: Vec<_> = list(&cat["searchAlias"])
                .iter()
                .filter(|a| a["entityType"] == "hero" && clean(&a["name"]) == name)
                .flat_map(|a| list(&a["keywords"]).iter().filter_map(V::as_str))
                .collect();
            if let Some(paint) = strval(&h["heroPaint"]).split('_').next_back() {
                aliases.push(paint);
            }
            let mission = list(&cat["heroUnlock"])
                .iter()
                .find(|u| u["heroId"] == full && as_id(&u["setId"]) == set.to_string());
            let mut unlock = mission
                .and_then(|u| u["condition"].as_str())
                .filter(|s| !s.trim().is_empty());
            // Only repair the known missing number for this exact patch and source text.
            let corrected = set == 19
                && version == "19.2d"
                && name == "薇恩"
                && unlock == Some("7级起;独特星级总数的【摇滚恶魔】或【花式射手】。");
            if corrected {
                unlock = Some("7级起;5独特星级总数的【摇滚恶魔】或【花式射手】。");
            }
            units.push(json!({"id":id,"name":name,"baseName":clean(&h["name"]),"picture":h["picture"],
                "price":h["price"],"traits":traits,"aliases":aliases,"unlock":unlock,"corrected":corrected,
                "deploy":mission.is_some_and(|u|u["tasktips"]=="在战斗中登场")}));
        }
        units.sort_by_key(|u| (u["price"].as_i64(), as_id(&u["id"])));
        let mut by_id = BTreeMap::new();
        for h in list(&cat["hero"]) {
            if let Some(id) = strval(&h["id"]).strip_prefix('1').filter(|i| i.len() == 4) {
                if let Some(base) = canonical.get(&hero_name(h, set)) {
                    by_id.insert(id.to_owned(), base.clone());
                }
            }
        }
        ensure!(units.len() > 30 && primary.len() > 10, "赛季资料不完整");
        if set == 19 {
            ensure!(
                units.iter().filter(|h| h["unlock"].is_string()).count() >= 32
                    && primary
                        .values()
                        .filter(|t| !strval(&t["rule"]).is_empty())
                        .count()
                        > 10,
                "S19 解锁或羁绊资料不完整，保留原有缓存"
            );
        }
        Ok(Self {
            units,
            traits: primary.into_values().collect(),
            by_id,
            names,
            thresholds,
        })
    }
    fn stages(&self, data: &V) -> Vec<V> {
        let mut steps = vec![];
        for level in list(data) {
            let mut builds = vec![];
            for b in list(&level["builds"]) {
                let heroes:Vec<_>=list(&b["heroes"]).iter().filter(|h|h["heroType"]==0).filter_map(|h|{
                    let id=self.by_id.get(&as_id(&h["heroBaseId"]))?;
                    Some(json!({"heroBaseId":id,"position":h["position"],"heroType":0,"heroStarNum":h["heroStarNum"]}))
                }).collect();
                if heroes.is_empty() {
                    continue;
                }
                let mut p = project(b, &["sampleCount", "rank", "avgPlacement", "winRate"]);
                p["heroes"] = V::Array(heroes);
                builds.push(p);
            }
            builds.sort_by_key(|v| v["rank"].as_i64());
            builds.truncate(3);
            if !builds.is_empty() {
                steps.push(json!({"peopleNum":level["peopleNum"],"playRate":level["playRate"],"builds":builds}));
            }
        }
        steps.sort_by_key(|s| s["peopleNum"].as_i64());
        steps
    }
    fn comp(&self, client: &Client, row: &V, q: &str, old: Option<&V>) -> Result<V> {
        let id = as_id(&row["compId"]);
        ensure!(valid_id(&id), "阵容编号无效");
        let source = get(client, &format!("comp/{id}{q}"))?;
        ensure!(
            source["compId"] == row["compId"] && source["name"] == row["name"],
            "排行与详情不一致"
        );
        // The leaderboard and the per-comp detail can refresh separately.
        // Use the same aggregate snapshot for every card, details for builds.
        let mut c = project(
            row,
            &[
                "compId",
                "name",
                "tier",
                "avgPlacement",
                "sampleCount",
                "top4Rate",
                "topRate",
                "pickRate",
            ],
        );
        c["desc"] = source["desc"].clone();
        c["gameCode"] = json!(code(&source));
        let mut units = vec![];
        for h in list(&source["heroes"]) {
            let mut unit = project(
                h,
                &[
                    "heroId",
                    "heroName",
                    "price",
                    "isCore",
                    "isCarry",
                    "isSubCarry",
                    "heroType",
                    "heroStarNum",
                    "position",
                ],
            );
            if h["heroType"] == 0 {
                let hero = self
                    .by_id
                    .get(&as_id(&h["heroId"]))
                    .context("弈子与赛季不匹配")?;
                unit["heroId"] = json!(hero);
                unit["heroName"] = json!(self.names[hero]);
            }
            units.push(unit);
        }
        c["heroes"] = V::Array(units);
        c["equips"] = list(&source["equips"])
            .iter()
            .map(|e| {
                let id = as_id(&e["heroId"]);
                json!({"heroId":self.by_id.get(&id).unwrap_or(&id),"equipId":e["equipId"]})
            })
            .collect();
        c["traits"] = list(&source["traits"])
            .iter()
            .map(|t| {
                if let Some((name, n)) = self.thresholds.get(&as_id(&t["id"])) {
                    json!({"name":name,"num":n,"id":t["id"]})
                } else {
                    json!({"name":t["name"],"num":0,"id":t["id"]})
                }
            })
            .collect();
        c["conditions"] = list(&source["conditions"])
            .iter()
            .map(|e| project(e, &["type", "value", "tag"]))
            .collect();
        let previous = |key: &str| old.map(|x| x[key].clone()).unwrap_or_else(|| json!([]));
        c["steps"] = match get(client, &format!("comp/{id}/battle-builds{q}")) {
            Ok(rows) if rows.is_array() => V::Array(self.stages(&rows)),
            _ => previous("steps"),
        };
        c["augments"] = match get(client, &format!("comp/{id}/recommended-hexes{q}")) {
            Ok(data) if data["hexes"].is_array() => list(&data["hexes"])
                .iter()
                .take(5)
                .map(|x| x["name"].clone())
                .collect(),
            _ => previous("augments"),
        };
        Ok(c)
    }
}

// The public hero leaderboard embeds all champion rows in the initial page.
// Keep the in-game click path offline and never mix seasons or patches.
fn hero_stats(page: &str, set: u32, version: &str, units: &[V], items: &[V]) -> Result<V> {
    let page = page.replace("\\\"", "\"");
    let table = page
        .match_indices(r#"{"initialRows":["#)
        .filter_map(|(i, _)| {
            serde_json::Deserializer::from_str(&page[i..])
                .into_iter::<V>()
                .next()?
                .ok()
        })
        .find(|v| v["initialSetId"] == set && v["initialGameVersion"] == version)
        .context("英雄数据与当前版本不一致")?;
    let known: BTreeSet<_> = items.iter().map(|i| as_id(&i["id"])).collect();
    let mut stats = json!({});
    for h in list(&table["initialRows"]) {
        let id = as_id(&h["heroId"]);
        if !units.iter().any(|u| {
            u["id"] == id
                && (clean(&u["name"]) == clean(&h["name"])
                    || u["baseName"].is_string() && clean(&u["baseName"]) == clean(&h["name"]))
        }) {
            continue;
        }
        let mut row = project(
            h,
            &[
                "sampleCount",
                "avgPlacement",
                "top4Rate",
                "topRate",
                "threeStarRate",
            ],
        );
        let equips: Vec<_> = list(&h["recommendedEquips"])
            .iter()
            .filter_map(|e| {
                let id = as_id(&e["equipId"]);
                known
                    .contains(&id)
                    .then(|| json!({"equipId":id,"sampleCount":e["sampleCount"]}))
            })
            .take(5)
            .collect();
        row["recommendedEquips"] = V::Array(equips);
        stats[id] = row;
    }
    ensure!(
        stats.as_object().is_some_and(|m| !m.is_empty()),
        "英雄榜暂无数据"
    );
    Ok(stats)
}

// The website defaults to a minimum sample and sorts the resulting rows in
// the browser. Keep the full ranking for the library, including uncoded rows.
fn ranking_page(page: &str, set: u32, version: &str) -> Option<V> {
    page.match_indices(r#"{"initialRows":["#)
        .filter_map(|(i, _)| {
            serde_json::Deserializer::from_str(&page[i..])
                .into_iter::<V>()
                .next()?
                .ok()
        })
        .find(|v| {
            v["initialSetId"] == set
                && v["initialGameVersion"] == version
                && v["initialDataMode"] == "stats"
                && valid_ranking(&v["initialRows"])
        })
}

fn valid_ranking(data: &V) -> bool {
    let rows = list(data);
    let mut ids = BTreeSet::new();
    (1..=250).contains(&rows.len())
        && rows.iter().all(|r| {
            let id = strval(&r["compId"]);
            valid_id(id)
                && ids.insert(id)
                && !strval(&r["name"]).trim().is_empty()
                && r["sampleCount"].is_u64()
                && r["pickRate"].as_f64().is_some_and(|n| n >= 0.)
                && r["avgPlacement"].is_number()
                && ["top4Rate", "topRate"]
                    .iter()
                    .all(|k| r[*k].as_f64().is_some_and(|n| (0.0..=100.0).contains(&n)))
        })
}

pub fn sync_summary(old: &V, db: &V) -> String {
    let rows = list(&db["comps"]);
    let same = old["set"] == db["set"]
        && old["version"] == db["version"]
        && old["battles"] == db["battles"]
        && old["comps"] == db["comps"]
        && old["rankMinSample"].as_u64().unwrap_or(50)
            == db["rankMinSample"].as_u64().unwrap_or(50);
    let caption = if same {
        "阵容榜无变化"
    } else {
        "阵容榜已更新"
    };
    format!(
        "{caption} · {} · {} 局 · 共 {} 套",
        strval(&db["version"]),
        db["battles"],
        rows.len()
    )
}

pub fn sync(dir: &Path, old: &V, status: impl Fn(String) + Sync) -> Result<V> {
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Golden-Spatula-Buddy/", env!("BUDDY_APP_VERSION")))
        .build()?;
    status("检查赛季与版本…".into());
    let page = String::from_utf8(fetch(&client, &format!("{HOST}/comp"), 4_000_000)?)?
        .replace("\\\"", "\"");
    let ver = Regex::new(r#""initialSetId":(\d{1,3}),"initialGameVersion":"([^"]+)""#)?
        .captures(&page)
        .context("网站版本信息缺失")?;
    let set = ver[1].parse::<u32>()?;
    let ver = &ver[2];
    let base = format!("?setId={set}");
    let escaped: String = reqwest::Url::parse(HOST)?
        .query_pairs_mut()
        .append_pair("gameVersion", ver)
        .finish()
        .query()
        .unwrap()
        .to_string();
    let query = format!("{base}&{escaped}");
    let (ranking, min_sample) = if let Some(mut page) = ranking_page(&page, set, ver) {
        (
            page["initialRows"].take(),
            page["initialMinSample"].as_u64().unwrap_or(50),
        )
    } else {
        (get(&client, &format!("comp/rank{query}"))?, 50)
    };
    ensure!(
        valid_ranking(&ranking),
        "排行榜为空或数据异常，保留本地缓存"
    );
    let rows = list(&ranking);
    let versions = get(&client, &format!("gamedata/gameVersion{base}"))?;
    let battles = list(&versions)
        .iter()
        .find(|x| x["gameVersion"] == ver)
        .and_then(|v| v["battleCount"].as_u64())
        .filter(|n| *n > 0)
        .context("当前版本对局数缺失")?;
    let cat = get(&client, &format!("gamedata{base}"))?;
    let season = Season::new(&cat, set, ver)?;
    let done = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for offset in 0..3 {
            let (s, http, res, progress, done, query) =
                (&season, &client, &results, &status, &done, &query);
            scope.spawn(move || {
                crate::low_priority();
                for i in (offset..rows.len()).step_by(3) {
                    let prev = list(&old["comps"]).iter().find(|x| {
                        old["set"] == set
                            && old["version"] == ver
                            && x["compId"] == rows[i]["compId"]
                    });
                    let item = s.comp(http, &rows[i], query, prev);
                    res.lock().unwrap().push((i, item));
                    progress(format!(
                        "同步阵容与过渡 {}/{}",
                        done.fetch_add(1, Ordering::Relaxed) + 1,
                        rows.len()
                    ));
                }
            });
        }
    });
    let mut rows = results.into_inner().unwrap();
    rows.sort_by_key(|x| x.0);
    let comps: Vec<V> = rows.into_iter().map(|x| x.1).collect::<Result<_>>()?;
    let ids: BTreeSet<_> = comps
        .iter()
        .flat_map(|c| list(&c["equips"]).iter().map(|e| as_id(&e["equipId"])))
        .collect();
    let items: Vec<_> = list(&cat["equip"])
        .iter()
        .filter(|e| {
            valid_id(&as_id(&e["id"]))
                && (ids.contains(&as_id(&e["id"])) || strval(&e["type"]) != "-1")
        })
        .map(|e| {
            project(
                e,
                &[
                    "name",
                    "id",
                    "picture",
                    "type",
                    "basicDesc",
                    "descText",
                    "synthesis1",
                    "synthesis2",
                ],
            )
        })
        .collect();
    let hex: BTreeMap<_, _> = list(&cat["hex"])
        .iter()
        .map(|x| (as_id(&x["id"]), &x["name"]))
        .collect();
    let augments: Vec<_> = list(&cat["hex"])
        .iter()
        .map(|h| project(h, &["id", "name", "descText", "level", "icon"]))
        .collect();
    status("同步英雄与推荐装备…".into());
    let mut stats = if old["set"] == set && old["version"] == ver && old["heroStats"].is_object() {
        old["heroStats"].clone()
    } else {
        json!({})
    };
    if let Ok(bytes) = fetch(&client, &format!("{HOST}/hero"), 4_000_000) {
        if let Ok(fresh) = hero_stats(
            &String::from_utf8_lossy(&bytes),
            set,
            ver,
            &season.units,
            &items,
        ) {
            if let (Some(cache), Some(rows)) = (stats.as_object_mut(), fresh.as_object()) {
                cache.extend(rows.clone());
            }
        }
    }
    let db = json!({"set":set,"version":ver,"battles":battles,"rankMinSample":min_sample,"updated":Local::now().to_rfc3339(),"comps":comps,
        "heroes":season.units,"heroStats":stats,"traits":season.traits,"items":items,"hex":hex,"augments":augments});
    ensure!(valid(&db), "资料不完整，保留本地缓存");
    fs::create_dir_all(dir.join("img"))?;
    let paths: Vec<(PathBuf, String)> = [("heroes", "h"), ("traits", "t"), ("items", "i")]
        .iter()
        .flat_map(|(key, prefix)| {
            list(&db[*key]).iter().filter_map(move |a| {
                let file = format!("{set}-{prefix}{}.png", strval(&a["id"]));
                let path = dir.join("img").join(&file);
                let url = strval(&a["picture"]);
                (is_icon(&file)
                    && !path.exists()
                    && url.starts_with("https://img.dataj.cc/images/"))
                .then_some((path, url.to_owned()))
            })
        })
        .collect();
    for (i, (path, url)) in paths.iter().enumerate() {
        if i % 15 == 0 {
            status(format!("补充图标 {}/{}", i + 1, paths.len()));
        }
        if let Ok(bytes) = fetch(&client, url, 2_000_000) {
            if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                let _ = atomic(path, &bytes);
            }
        }
    }
    atomic(&dir.join("library.json"), &serde_json::to_vec(&db)?)?;
    Ok(db)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaderboard_is_scoped_and_sync_feedback_tracks_same_patch_changes() {
        let row = json!({"compId":"123","name":"无分享码","sampleCount":88,"pickRate":0.42,"top4Rate":50,"topRate":10,"avgPlacement":4.5});
        let page = format!(
            r#"prefix{{"initialRows":[{row}],"initialSetId":19,"initialGameVersion":"19.2d","initialDataMode":"stats","initialMinSample":50}}suffix"#
        );
        assert!(ranking_page(&page, 19, "19.2").is_none());
        assert!(ranking_page(&page, 18, "19.2d").is_none());
        let found = ranking_page(&page, 19, "19.2d").unwrap();
        assert_eq!(found["initialMinSample"], 50);
        assert_eq!(found["initialRows"][0], row);
        assert!(!valid_ranking(&json!([row, row])));
        assert!(!valid_ranking(&json!([{"compId":"123"}])));
        let db = json!({"set":19,"version":"19.2d","comps":[row],"battles":200});
        let mut next = db.clone();
        next["updated"] = json!("different");
        assert!(sync_summary(&db, &next).contains("无变化"));
        next["comps"][0]["sampleCount"] = json!(89);
        assert!(sync_summary(&db, &next).contains("已更新"));
    }
    #[test]
    fn check_inputs() {
        assert!(is_icon("19-h2563.png"));
        assert!(!is_icon("../19-h2563.png"));
        let share = "【阵容码】##abcdefghi";
        assert_eq!(
            share_text(&format!("分享 {share} 快去试试")).as_deref(),
            Some(share)
        );
        let token = "MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0NTY3ODkw";
        let chat = format!(
            "群聊\n【阵容码】 ＃同名\r\n阵容＃\n{}\n{}\nw\n聊点别的",
            &token[..19],
            &token[19..39]
        );
        let expected = format!("【阵容码】#同名阵容#{token}");
        assert_eq!(share_text(&chat), Some(expected.clone()));
        assert_eq!(
            share_texts(&format!("{chat}\n{share} 分享")),
            [expected, share.into()]
        );
        assert!(share_texts(&format!("{chat}【阵容码】#截断")).is_empty());
        assert_eq!(share_text(&share.repeat(2)), None);
        assert_eq!(share_text("这是其他剪贴板内容"), None);
        assert_eq!(share_text(&format!("{share}{}", "x".repeat(200))), None);
        assert!(code(&json!({"gameCode":"【阵容码】##abcdefghi"})).is_some());
        assert!(code(&json!({"gameCode":"【阵容码】#test#bad\ncode"})).is_none());
    }
    #[test]
    fn hero_stats_scoped_to_patch() -> Result<()> {
        let rows = r#"x{"initialRows":[{"heroId":7,"name":"甲","recommendedEquips":[{"equipId":2},{"equipId":3}]},{"heroId":8,"name":"乙"}],"initialSetId":19,"initialGameVersion":"19.2d"}tail"#;
        let units = [json!({"id":"7","name":"甲"})];
        let items = [json!({"id":"2"})];
        let stats = hero_stats(rows, 19, "19.2d", &units, &items)?;
        assert_eq!(stats["7"]["recommendedEquips"][0]["equipId"], "2");
        assert_eq!(list(&stats["7"]["recommendedEquips"]).len(), 1);
        assert!(stats.get("8").is_none());
        assert!(hero_stats(rows, 19, "19.3", &units, &items).is_err());
        assert!(hero_stats(rows, 20, "19.2d", &units, &items).is_err());
        Ok(())
    }
    #[test]
    #[ignore = "online DataJ integration test"]
    fn online() -> Result<()> {
        let dir = Path::new("../.work/sync-test");
        let old = load(dir).unwrap_or(V::Null);
        let next = sync(dir, &old, |s| println!("{s}"))?;
        let plans: usize = list(&next["comps"])
            .iter()
            .flat_map(|c| list(&c["steps"]))
            .map(|l| list(&l["builds"]).len())
            .sum();
        println!(
            "{} comps {} codes {} builds {} heroes",
            list(&next["comps"]).len(),
            list(&next["comps"])
                .iter()
                .filter(|c| code(c).is_some())
                .count(),
            plans,
            list(&next["heroes"]).len()
        );
        assert!(plans > 0 && load(dir).is_some());
        let stats = next["heroStats"].as_object().unwrap();
        println!("{} hero equipment records", stats.len());
        assert!(stats
            .values()
            .any(|row| !list(&row["recommendedEquips"]).is_empty()));
        Ok(())
    }
}
