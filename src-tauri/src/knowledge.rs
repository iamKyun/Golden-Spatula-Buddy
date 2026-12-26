use crate::data::{list, valid_id};
use anyhow::{ensure, Context, Result};
use regex::Regex;
use rusqlite::{params, Connection};
use serde_json::{json, Value as V};
use std::{collections::BTreeSet, io::Read, path::Path, time::Duration};

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn names(rows: &V, k: &str) -> Vec<String> {
    list(rows)
        .iter()
        .filter_map(|v| v[k].as_str())
        .filter(|n| n.chars().count() <= 24)
        .map(|s| s.replace(['·', ' '], ""))
        .collect()
}
fn open(dir: &Path) -> Result<Connection> {
    let db = Connection::open(dir.join("knowledge.sqlite3"))?;
    db.busy_timeout(Duration::from_secs(4))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS facts(version TEXT,comp TEXT,kind TEXT,heading TEXT,body TEXT,url TEXT,stamp TEXT);
      CREATE INDEX IF NOT EXISTS scope ON facts(version,comp);")?;
    Ok(db)
}
fn fetch(set: u64) -> Result<V> {
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(9))
        .build()?;
    let mut data = Vec::new();
    client.get(format!("https://raw.githubusercontent.com/sereinibex/jcc-lab/main/public/data/s{set}-meta.json")).send()?.error_for_status()?.take(3_000_001).read_to_end(&mut data)?;
    ensure!(data.len() <= 3_000_000, "攻略数据过大");
    Ok(serde_json::from_slice(&data)?)
}
fn build(dir: &Path, lib: &V, extra: Option<V>) -> Result<usize> {
    let set = lib["set"].as_u64().context("无赛季")?;
    let v = s(&lib["version"]);
    let mut db = open(dir)?;
    let tx = db.transaction()?;
    const ADD: &str = "INSERT INTO facts VALUES(?1,?2,?3,?4,?5,?6,?7)";
    let insert = |id: &str,
                  kind: &str,
                  title: &str,
                  body: &str,
                  url: &str,
                  stamp: &str|
     -> rusqlite::Result<usize> {
        tx.prepare_cached(ADD)?
            .execute(params![v, id, kind, title, body, url, stamp])
    };
    let date = s(&lib["updated"]).get(..10).unwrap_or("");
    let guides = extra.as_ref().filter(|g| {
        let version = s(&g["meta"]["version"]);
        !version.is_empty()
            && (v == version
                || v.strip_prefix(version).is_some_and(|suffix| {
                    suffix.len() == 1 && suffix.chars().all(|k| k.is_ascii_alphabetic())
                }))
            && !list(&g["comps"]).is_empty()
    });
    tx.execute(
        "DELETE FROM facts WHERE version != ?1 OR kind!='铲研所' OR ?2",
        params![v, guides.is_some()],
    )?;
    let tempo = Regex::new(
        r"(?i)([2-6])[-－]([1-7])(?:左右|前后|阶段|回合|时|直升|直接|提前|再|可以|正常|就|拉|升|上|人口|到|,|，| |push to |go |level |to ){1,10}([4-9])(?:级|人口|[^\d]|$)",
    )?;
    for c in list(&lib["comps"]) {
        let id = s(&c["compId"]);
        if !valid_id(id) {
            continue;
        }
        let url = format!("https://www.dataj.cc/comp/{id}");
        let name = s(&c["name"]);
        let roster = names(&c["heroes"], "heroName");
        let carry = list(&c["heroes"]).iter().find(|h| h["isCarry"] == true);
        let main = carry.map(|h| s(&h["heroName"])).unwrap_or("");
        let mut targets = vec![];
        for eq in list(&c["equips"]) {
            if carry.is_some_and(|h| eq["heroId"] == h["heroId"]) {
                if let Some(it) = list(&lib["items"])
                    .iter()
                    .find(|it| eq["equipId"] == it["id"])
                {
                    targets.push(s(&it["name"]));
                }
            }
        }
        let aug = list(&c["augments"])
            .iter()
            .filter_map(V::as_str)
            .take(4)
            .collect::<Vec<_>>();
        insert(
            id,
            "DataJ",
            name,
            &format!(
                "主力 {main}　推荐装备 {}。常见强化 {}。统计样本 {}，前四率 {}%。",
                targets.join("、"),
                aug.join("、"),
                c["sampleCount"],
                c["top4Rate"]
            ),
            &url,
            date,
        )?;
        for stage in list(&c["steps"]) {
            let level = stage["peopleNum"].as_u64().unwrap_or(0);
            for b in list(&stage["builds"]) {
                let units = list(&b["heroes"])
                    .iter()
                    .filter_map(|h| {
                        list(&lib["heroes"])
                            .iter()
                            .find(|x| x["id"] == h["heroBaseId"])
                            .map(|x| s(&x["name"]))
                    })
                    .collect::<Vec<_>>();
                if !units.is_empty() {
                    insert(
                        id,
                        "过渡样本",
                        &format!("{name} · {level} 人口"),
                        &format!(
                            "{}。样本 {}，均排 {}。",
                            units.join("、"),
                            b["sampleCount"],
                            b["avgPlacement"]
                        ),
                        &url,
                        date,
                    )?;
                }
            }
        }
        if set == 19 && v == "19.2d" {
            if roster.iter().any(|x| x == "内瑟斯" || x == "艾希") {
                insert(id,"版本公告","19.2d 改动","艾希和内瑟斯在本次更新中被削弱。考虑围绕他们追三时，优先检查当前版本表现、来牌和同行。","https://www.taptap.cn/moment/885107342218104714","2026-12-24")?;
            }
            if name == "五杀摇滚" {
                insert(id,"社区攻略","五杀乐队 · 节奏参考","主力装备优先给凯尔。顺风时可在 4-2 附近考虑升 8，前排扛不住时先补坦装与两星，按实际经济决定升 9 时机。","https://community-cn.honor.com/cngm/game/topicdetail/topicid-3770883055648769","S19")?;
            }
        }
        if let Some(g) = guides {
            let best = list(&g["comps"])
                .iter()
                .filter_map(|p| {
                    let team = names(&p["units"], "name");
                    let n = team.iter().filter(|x| roster.contains(x)).count();
                    let denom = team.len().max(roster.len()).max(1);
                    if n * 100 < 68 * denom || n < 5 || !team.iter().any(|x| x == main) {
                        return None;
                    }
                    Some((n * 100 / denom, p))
                })
                .max_by_key(|(n, _)| *n);
            if let Some((overlap, p)) = best {
                let strategy = &p["strategy"];
                let early = names(&strategy["earlyUnits"], "name");
                let chase = list(&strategy["finalUnits"])
                    .iter()
                    .filter(|x| x["isThreeStar"] == true)
                    .map(|x| s(&x["name"]))
                    .collect::<Vec<_>>();
                let mut summary = vec![];
                if !early.is_empty() {
                    summary.push(format!("过渡可用 {}", early.join("、")));
                }
                if !chase.is_empty() {
                    summary.push(format!("可追三 {}", chase.join("、")));
                }
                let mut stages = BTreeSet::new();
                for key in ["earlyDesc", "midDesc", "finalDesc"] {
                    for cap in tempo.captures_iter(s(&strategy[key])) {
                        stages.insert(format!("{}-{} 考虑升 {}", &cap[1], &cap[2], &cap[3]));
                    }
                }
                if !stages.is_empty() {
                    summary.push(stages.into_iter().take(4).collect::<Vec<_>>().join("，"));
                }
                if !summary.is_empty() {
                    insert(id,"铲研所",&format!("相近打法 · {} · 重合 {}%",s(&p["name"]),overlap),
                      &(summary.join("。")+"。以当前来牌为准。"),&format!("https://github.com/sereinibex/jcc-lab/blob/main/public/data/s{set}-meta.json"),
                      s(&g["meta"]["updatedAt"]).get(..10).unwrap_or(""))?;
                }
            }
        }
    }
    for (key, kind) in [("augments", "强化"), ("items", "装备"), ("heroes", "弈子")] {
        for item in list(&lib[key]) {
            let body = if key == "heroes" {
                format!(
                    "{} 费　{}　{}",
                    item["price"],
                    list(&item["traits"])
                        .iter()
                        .filter_map(V::as_str)
                        .collect::<Vec<_>>()
                        .join("、"),
                    s(&item["unlock"])
                )
            } else {
                format!("{} {}", s(&item["basicDesc"]), s(&item["descText"]))
            };
            insert(
                "",
                kind,
                s(&item["name"]),
                body.trim(),
                "https://www.dataj.cc/comp",
                date,
            )?;
        }
    }
    tx.commit()?;
    let _ = db.execute_batch("PRAGMA optimize;");
    Ok(db.query_row("SELECT count(*) FROM facts", [], |r| r.get(0))?)
}
pub fn sync(dir: &Path, db: &V) -> Result<usize> {
    build(dir, db, fetch(db["set"].as_u64().unwrap_or(0)).ok())
}
pub fn summary(dir: &Path, lib: &V) -> Result<V> {
    let version = s(&lib["version"]);
    let db = open(dir)?;
    let count = db.query_row(
        "SELECT count(1) FROM facts WHERE version=?1",
        [version],
        |r| r.get::<_, usize>(0),
    )?;
    let count = if count == 0 {
        build(dir, lib, None)?
    } else {
        count
    };
    let mut stmt=db.prepare("SELECT comp,kind,heading,body,url,stamp FROM facts WHERE version=?1 AND kind IN ('DataJ','铲研所','社区攻略','版本公告') ORDER BY CASE kind WHEN '版本公告' THEN 1 WHEN '社区攻略' THEN 2 WHEN '铲研所' THEN 3 ELSE 4 END")?;
    let mut records = vec![];
    for row in stmt.query_map([version],|r|Ok(json!({"id":r.get::<_,String>(0)?,"source":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"body":r.get::<_,String>(3)?,"url":r.get::<_,String>(4)?,"date":r.get::<_,String>(5)?})))?{records.push(row?);}
    Ok(json!({"version":version,"count":count,"entries":records}))
}
pub fn search(dir: &Path, v: &str, query: &str) -> Result<V> {
    let db = open(dir)?;
    let mut stmt=db.prepare("SELECT comp,kind,heading,body,url,stamp FROM facts WHERE version=?1 AND (instr(heading,?2)>0 OR instr(body,?2)>0) ORDER BY instr(heading,?2)>0 DESC,kind!='过渡样本' DESC LIMIT 48")?;
    let mut rows = vec![];
    for row in stmt.query_map(params![v,query],|r|Ok(json!({"id":r.get::<_,String>(0)?,"source":r.get::<_,String>(1)?,"title":r.get::<_,String>(2)?,"body":r.get::<_,String>(3)?,"url":r.get::<_,String>(4)?,"date":r.get::<_,String>(5)?})))?{rows.push(row?);}
    Ok(json!(rows))
}
#[test]
#[ignore = "public dataset integration"]
fn generate() -> Result<()> {
    let dir = Path::new("../.work/sync-test");
    let lib = crate::data::load(dir).unwrap();
    let n = sync(dir, &lib)?;
    let head = summary(dir, &lib)?;
    println!(
        "facts {n}, guides {}",
        list(&head["entries"])
            .iter()
            .filter(|r| r["source"] == "铲研所")
            .count()
    );
    ensure!(
        !list(&search(dir, s(&lib["version"]), "凯尔")?).is_empty(),
        "知识检索失败"
    );
    ensure!(n > 1000, "知识库未构建");
    Ok(())
}
