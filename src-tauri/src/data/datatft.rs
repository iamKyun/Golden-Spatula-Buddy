//! DataTFT's public JCC pages publish a season manifest, rank patch and an
//! unpaginated list. Never scrape the entire strategy detail index on launch.
use super::{as_id, atomic, catalog::Catalog, diagrams, lineup::strategy_id, list, strval, valid};
use anyhow::{bail, ensure, Context, Result};
use chrono::{Local, Utc};
use regex::Regex;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{json, Value as V};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};
pub const PROVIDER: &str = "datatft";
pub const SITE: &str = "https://jcc.datatft.com";
pub const RANK_URL: &str = "https://jcc.datatft.com/comps";
pub const DATABASE_URL: &str = "https://jcc.datatft.com/database";
const API: &str = "https://api.datatft.com";
const TIER: &str = "grandmaster";
const DAYS: u64 = 7;
const SIXTY_MIN: i64 = 3600;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(22);
const SYNC_TIMEOUT: Duration = Duration::from_secs(45);

pub fn comp_url(id: &str) -> String {
    if strategy_id(id) {
        format!("{SITE}/comps/tier/{id}")
    } else {
        RANK_URL.into()
    }
}

pub fn allowed_url(url: &str) -> bool {
    matches!(url, RANK_URL | DATABASE_URL)
        || url
            .strip_prefix("https://jcc.datatft.com/comps/tier/")
            .is_some_and(strategy_id)
}

fn page_manifest(html: &str) -> Result<(u64, String)> {
    static SEASON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)\bvar\s+defaultSeason\s*=\s*["']([1-9]\d{0,2})["']\s*;"#).unwrap()
    });
    let season = SEASON.captures(html).context("未找到当前赛季")?[1].parse::<u64>()?;
    let file = Regex::new(&format!(
        r#"["']{season}["']\s*:\s*["'](/assets/h5-data-cn-{season}-[A-Za-z0-9_-]{{1,64}}\.json)["']"#
    ))?;
    let path = file.captures(html).context("未找到本季中文图鉴")?[1].to_string();
    Ok((season, path))
}

fn patch_for(set: u64, rank: &V) -> Result<&str> {
    static PATCH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([1-9][0-9]{0,2})\.[0-9]{1,3}[a-z]?$").unwrap());
    let patch = strval(&rank["version"]);
    ensure!(
        PATCH
            .captures(patch)
            .is_some_and(|c| c[1].parse::<u64>().ok() == Some(set)),
        "排行榜与当前赛季不同"
    );
    Ok(patch)
}

pub(super) fn valid_snapshot(db: &V) -> bool {
    let Some(set) = db["set"].as_u64() else {
        return false;
    };
    let asset = strval(&db["catalogAsset"]);
    patch_for(set, db).is_ok()
        && asset.starts_with(&format!("/assets/h5-data-cn-{set}-"))
        && catalog_file(Path::new("."), asset).is_ok()
        && db["tier"] == TIER
        && db["days"] == DAYS
        && db["asOf"].as_i64().is_some_and(|n| n > 0)
        && list(&db["comps"]).iter().any(|r| r["kind"] == "guide")
}

fn count(v: &V) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| (1..=1_000_000_000).contains(n))
}

fn list_request(set: u64, version: &str) -> V {
    // Without this flag the site omits both roster groups AND the snapshot
    // that establishes the patch, tier and time range of their statistics.
    json!({"season":set.to_string(),"version":format!("jcc_{version}"),"tier":TIER,
        "time":DAYS,"includeRosterGroups":true})
}

fn assemble(set: u64, path: &str, cat: &Catalog, rank: &V, data: &V, old: &V) -> Result<V> {
    let patch = patch_for(set, rank)?;
    let snapshot = &data["rosterSnapshot"];
    ensure!(
        snapshot["version"] == format!("jcc_{patch}")
            && snapshot["tier"] == TIER
            && snapshot["days"] == DAYS,
        "数据榜单与本赛季版本、分段或天数不一致"
    );
    let total = count(&data["count"]).context("缺少榜单统计局数")?;
    let at = snapshot["asOf"]
        .as_i64()
        .filter(|v| *v > 0)
        .context("缺少统计日期")?;
    let same = old["provider"] == PROVIDER && old["set"] == set && old["version"] == patch;
    if same {
        ensure!(
            old["asOf"].as_i64().is_none_or(|prev| prev <= at),
            "服务端样本早于本机，继续使用已同步的阵容"
        );
    }
    let indexed = list(&rank["list"]);
    let mut ids = BTreeSet::new();
    ensure!(
        !indexed.is_empty()
            && indexed.len() <= 1000
            && indexed.iter().all(|r| {
                let id = as_id(&r["id"]);
                strategy_id(&id) && ids.insert(id)
            }),
        "排行榜为空或编号重复"
    );
    let mut seen = BTreeSet::new();
    let mut comps = Vec::new();
    ensure!(
        !list(&data["list"]).is_empty() && list(&data["list"]).len() <= 1500,
        "榜单数量异常"
    );
    for row in list(&data["list"]) {
        let id = as_id(&row["id"]);
        ensure!(seen.insert(id.clone()), "阵容重复");
        let mut comp = cat.comp(row).with_context(|| {
            format!(
                "阵容「{}」与图鉴不一致",
                strval(&row["title"]).chars().take(40).collect::<String>()
            )
        })?;
        if comp["kind"] == "guide" {
            let entry = indexed
                .iter()
                .find(|e| as_id(&e["id"]) == id)
                .context("阵容未列入当前排行")?;
            ensure!(
                entry["title"] == row["title"] && as_id(&entry["heroId"]) == as_id(&row["heroId"]),
                "榜单主力已变化"
            );
            let spec = diagrams::snapshot(set, patch, &id);
            let attached = diagrams::apply(&mut comp, spec, cat);
            ensure!(
                attached || spec.get("requires").is_none(),
                "专属强化与当前阵容不符"
            );
            if same && old["catalogAsset"] == path {
                if let Some(prior) = list(&old["comps"]).iter().find(|c| {
                    c["compId"] == id
                        && c["name"] == comp["name"]
                        && c["gameCode"] == comp["gameCode"]
                        && c["diagram"].is_object()
                }) {
                    if diagrams::apply(&mut comp, &prior["diagram"], cat) {
                        comp["diagram"] = prior["diagram"].clone();
                    }
                }
            }
        }
        comps.push(comp);
    }
    ensure!(ids.is_subset(&seen), "榜单缺少已发布阵容");
    let units: Vec<_> = cat.units.values().collect();
    let db = json!({"provider":PROVIDER,"catalogAsset":path,"set":set,"version":patch,"battles":total,
        "asOf":at,"days":DAYS,"tier":TIER,"updated":Local::now().to_rfc3339(),"comps":comps,"heroes":units,
        "items":cat.items,"traits":cat.traits,"hex":cat.hex,"augments":cat.augments,"heroStats":{}});
    ensure!(valid(&db), "资料不完整，已保留本机缓存");
    Ok(db)
}

pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Golden-Spatula-Buddy/", env!("BUDDY_APP_VERSION")))
        .build()?)
}

fn gate_path(dir: &Path) -> PathBuf {
    dir.join("datatft-next.txt")
}

fn backoff(dir: &Path, until: i64) -> Result<()> {
    let left = until.saturating_sub(Utc::now().timestamp());
    if left > 0 && left <= 86400 {
        let _ = atomic(&gate_path(dir), until.to_string().as_bytes());
        bail!(
            "DataTFT 暂时限制访问，约 {} 分钟后可再同步",
            (left + 59) / 60
        );
    }
    Ok(())
}

// Both the network guard and the retry button use the same deadline.
// Expired, malformed and implausibly distant timestamps never block a retry.
pub fn retry_at(dir: &Path) -> Option<i64> {
    let time = fs::read_to_string(gate_path(dir))
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()?;
    (1..=86400)
        .contains(&time.saturating_sub(Utc::now().timestamp()))
        .then_some(time)
}

fn guard(dir: &Path) -> Result<()> {
    if let Some(time) = retry_at(dir) {
        let left = time - Utc::now().timestamp();
        bail!(
            "DataTFT 暂时限制访问，约 {} 分钟后可再同步",
            (left.max(1) + 59) / 60
        );
    }
    Ok(())
}

fn request(dir: &Path, q: RequestBuilder, max: u64, deadline: Instant) -> Result<Vec<u8>> {
    guard(dir)?;
    // Set a deadline on the request itself. The blocking client's default
    // timeout can restart on each read of a slowly trickling response.
    let remaining = deadline.saturating_duration_since(Instant::now());
    let (client, request) = q.timeout(remaining.min(REQUEST_TIMEOUT)).build_split();
    let request = request.context("无法准备 DataTFT 请求")?;
    let host = request.url().host_str().unwrap_or("DataTFT").to_owned();
    ensure!(!remaining.is_zero(), "同步超时，请稍后重试 · {host}");
    let response = client.execute(request).map_err(|err| {
        if err.is_timeout() {
            anyhow::anyhow!("连接超时，请检查网络后重试 · {host}")
        } else {
            anyhow::anyhow!("无法连接，请检查网络或代理设置 · {host}")
        }
    })?;
    if matches!(response.status().as_u16(), 403 | 429) {
        let wait = response
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(SIXTY_MIN * 2)
            .clamp(60, 86400);
        backoff(dir, Utc::now().timestamp() + wait)?;
    }
    ensure!(
        response.status().is_success(),
        "数据请求失败 · HTTP {} · {host}",
        response.status().as_u16()
    );
    let mut bytes = vec![];
    response
        .take(max + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("数据接收超时或中断，请稍后重试 · {host}"))?;
    ensure!(bytes.len() as u64 <= max, "数据过大");
    Ok(bytes)
}
fn api(dir: &Path, client: &Client, method: &str, payload: V, deadline: Instant) -> Result<V> {
    let q = client
        .post(format!("{API}/team/{method}"))
        .header("Origin", SITE)
        .header("Referer", format!("{SITE}/"))
        .header("Accept", "application/json")
        .json(&payload);
    let bytes = request(dir, q, 6_000_000, deadline)?;
    let mut raw: V = serde_json::from_slice(&bytes).context("DataTFT 没有返回有效数据")?;
    if raw["success"] != true || raw["code"] != 1 {
        let text = String::from_utf8_lossy(&bytes);
        if [
            "频繁",
            "限制访问",
            "两小时",
            "2小时",
            "请求过多",
            "访问受限",
            "稍后再试",
        ]
        .iter()
        .any(|key| text.contains(key))
        {
            backoff(dir, Utc::now().timestamp() + SIXTY_MIN * 2)?;
        }
        bail!("DataTFT 暂时没有可用的阵容资料")
    }
    Ok(raw["data"].take())
}

fn catalog_file(dir: &Path, path: &str) -> Result<PathBuf> {
    let asset = path
        .strip_prefix("/assets/")
        .filter(|name| {
            name.starts_with("h5-data-cn-")
                && name.ends_with(".json")
                && name.len() < 128
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
        .context("图鉴文件名无效")?;
    Ok(dir.join("datatft").join(asset))
}

fn catalog(
    dir: &Path,
    client: &Client,
    set: u64,
    path: &str,
    deadline: Instant,
) -> Result<Catalog> {
    let target = catalog_file(dir, path)?;
    let parse =
        |bytes: &[u8]| -> Result<Catalog> { Catalog::parse(&serde_json::from_slice(bytes)?, set) };
    if let Some(data) = fs::read(&target)
        .ok()
        .filter(|b| b.len() <= 16_000_000)
        .and_then(|b| parse(&b).ok())
    {
        return Ok(data);
    }
    let bytes = request(
        dir,
        client.get(format!("{SITE}{path}")),
        16_000_000,
        deadline,
    )?;
    let c = parse(&bytes)?;
    fs::create_dir_all(target.parent().unwrap())
        .context("无法创建图鉴目录，请检查程序目录写入权限")?;
    atomic(&target, &bytes).context("无法保存图鉴，请检查磁盘空间和目录写入权限")?;
    Ok(c)
}

pub fn sync(dir: &Path, old: &V, status: impl Fn(String) + Sync) -> Result<V> {
    let deadline = Instant::now() + SYNC_TIMEOUT;
    status("正在核对赛季 · jcc.datatft.com".into());
    fs::create_dir_all(dir).context("无法创建数据目录，请检查程序目录写入权限")?;
    guard(dir)?;
    let client = client().context("无法启动 DataTFT 网络连接，请检查网络或代理设置")?;
    let bytes = request(dir, client.get(format!("{SITE}/")), 2_000_000, deadline)?;
    let (set, path) = page_manifest(std::str::from_utf8(&bytes)?)?;
    status(format!("正在读取 S{set} 图鉴 · jcc.datatft.com"));
    let cat = catalog(dir, &client, set, &path, deadline)?;
    status("正在获取阵容榜 · api.datatft.com".into());
    let rank = api(
        dir,
        &client,
        "rank",
        json!({"season":set.to_string()}),
        deadline,
    )?;
    let version = patch_for(set, &rank)?;
    status("正在获取对局统计 · api.datatft.com".into());
    let data = api(dir, &client, "list", list_request(set, version), deadline)?;
    status("正在核对并保存阵容…".into());
    let db = assemble(set, &path, &cat, &rank, &data, old)?;
    atomic(&dir.join("library.json"), &serde_json::to_vec(&db)?)
        .context("无法保存阵容，请检查磁盘空间和目录写入权限")?;
    Ok(db)
}

pub fn detail(dir: &Path, db: &V, id: &str) -> Result<V> {
    ensure!(
        db["provider"] == PROVIDER && strategy_id(id),
        "攻略编号无效"
    );
    let c = list(&db["comps"])
        .iter()
        .find(|c| c["compId"] == id && c["kind"] == "guide")
        .context("当前榜单没有此攻略")?;
    ensure!(
        list(&c["heroes"]).iter().all(|h| h["position"].is_null()),
        "该阵容已有站位"
    );
    let deadline = Instant::now() + SYNC_TIMEOUT;
    let client = client()?;
    let set = db["set"].as_u64().context("缺少赛季")?;
    let cat = catalog(dir, &client, set, strval(&db["catalogAsset"]), deadline)?;
    let raw = api(
        dir,
        &client,
        "strategy",
        json!({"id":id.parse::<u64>()?}),
        deadline,
    )?;
    let diagram = diagrams::parse(&raw, c, &cat, set)?;
    let mut item = c.clone();
    ensure!(diagrams::apply(&mut item, &diagram, &cat), "不能核对站位");
    item["diagram"] = diagram;
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_body_and_expired_budget_do_not_lock_out_a_retry() -> Result<()> {
        use std::{io::Write, net::TcpListener, thread};
        let dir = tempfile::tempdir()?;
        let client = Client::builder().no_proxy().build()?;
        let server = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/catalog?private=hidden", server.local_addr()?);
        let get = |deadline| request(dir.path(), client.get(&url), 100, deadline);
        // A later stage must not start another request once the shared budget is gone.
        assert!(get(Instant::now())
            .unwrap_err()
            .to_string()
            .contains("超时"));
        let worker = thread::spawn(move || -> std::io::Result<()> {
            let (mut socket, _) = server.accept()?;
            let mut buf = [0; 1024];
            assert!(socket.read(&mut buf)? > 0);
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 40\r\n\r\n")?;
            // Each read is quick, but the complete body takes much longer.
            for _ in 0..40 {
                if socket.write_all(b"a").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(35));
            }
            drop(socket);
            let (mut socket, _) = server.accept()?;
            assert!(socket.read(&mut buf)? > 0);
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
        });
        let error = get(Instant::now() + Duration::from_millis(350))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("超时") && error.contains("127.0.0.1"),
            "{error}"
        );
        assert!(!error.contains("hidden") && retry_at(dir.path()).is_none());
        assert_eq!(get(Instant::now() + Duration::from_secs(4))?, b"ok");
        worker.join().unwrap()?;
        Ok(())
    }

    #[test]
    fn rate_limit_is_distinct_from_an_http_error_and_preserves_the_library() -> Result<()> {
        use std::{io::Write, net::TcpListener, thread};
        let dir = tempfile::tempdir()?;
        let library = dir.path().join("library.json");
        fs::write(&library, b"prior")?;
        let client = Client::builder().no_proxy().build()?;
        for status in [503, 429] {
            let server = TcpListener::bind("127.0.0.1:0")?;
            let addr = server.local_addr()?;
            let worker = thread::spawn(move || -> std::io::Result<()> {
                let (mut socket, _) = server.accept()?;
                assert!(socket.read(&mut [0; 1024])? > 0);
                write!(
                    socket,
                    "HTTP/1.1 {status} Error\r\nRetry-After: 180\r\nContent-Length: 0\r\n\r\n"
                )
            });
            let error = request(
                dir.path(),
                client.get(format!("http://{addr}/")),
                100,
                Instant::now() + Duration::from_secs(4),
            )
            .unwrap_err()
            .to_string();
            worker.join().unwrap()?;
            if status == 503 {
                assert!(error.contains("503") && error.contains("127.0.0.1"));
                assert!(retry_at(dir.path()).is_none());
            } else {
                assert!(error.contains("限制访问"));
                assert!(
                    (175..=180).contains(&(retry_at(dir.path()).unwrap() - Utc::now().timestamp()))
                );
            }
        }
        assert!(sync(dir.path(), &V::Null, |_| {})
            .unwrap_err()
            .to_string()
            .contains("限制访问"));
        assert_eq!(fs::read(library)?, b"prior");
        Ok(())
    }

    #[test]
    fn manifest_pins_site_season_and_asset() {
        let html =
            r#"var urls = {"9":"/assets/h5-data-cn-9-Ab_123.json"};var defaultSeason = "9";"#;
        assert_eq!(
            page_manifest(html).unwrap(),
            (9, "/assets/h5-data-cn-9-Ab_123.json".into())
        );
        assert!(page_manifest(&html.replace("cn-9", "cn-8")).is_err());
        assert!(page_manifest(&html.replace("/assets/", "https://example.org/assets/")).is_err());
        assert!(catalog_file(Path::new("."), "/assets/h5-data-cn-19-../../secret.json").is_err());
        assert!(patch_for(19, &json!({"version":"19.2d"})).is_ok());
        assert!(patch_for(19, &json!({"version":"18.2d"})).is_err());
        assert!(!allowed_url("https://jcc.datatft.com/comps/tier/24/other"));
        assert!(allowed_url(&comp_url("1545")));
    }
    #[test]
    fn lineup_request_includes_the_verified_roster_sample() {
        assert_eq!(
            list_request(19, "19.2d"),
            json!({"season":"19","version":"jcc_19.2d",
            "tier":"grandmaster","time":7,"includeRosterGroups":true})
        );
    }
    #[test]
    fn cooldown_is_persistent_and_isolated() {
        let dir = tempfile::tempdir().unwrap();
        assert!(guard(dir.path()).is_ok());
        let until = Utc::now().timestamp() + 400;
        assert!(backoff(dir.path(), until).is_err());
        assert!(guard(dir.path()).is_err());
        assert_eq!(retry_at(dir.path()), Some(until));
        for bad in [
            "0",
            "not a timestamp",
            "-9223372036854775808",
            "9223372036854775807",
        ] {
            fs::write(gate_path(dir.path()), bad).unwrap();
            assert!(retry_at(dir.path()).is_none());
            assert!(guard(dir.path()).is_ok());
        }
    }
    #[test]
    #[ignore = "requires a local DataTFT catalog and guide snapshot"]
    fn cached_catalog() -> Result<()> {
        let root =
            PathBuf::from(std::env::var_os("BUDDY_DATATFT_FIXTURE").context("fixture root")?);
        let raw = |p: &str| -> Result<V> { Ok(serde_json::from_slice(&fs::read(root.join(p))?)?) };
        let (season, path) = page_manifest(&fs::read_to_string(root.join("index.html"))?)?;
        let source = raw("catalog.json")?;
        let cat = Catalog::parse(&source, season)?;
        // Check the separately reviewed local odds. Never take spending
        // thresholds or plan permissions directly from the incoming feed.
        let rules: V = serde_json::from_str(include_str!("../../season-rules.json"))?;
        let shop = &rules[season.to_string()]["shop"];
        assert_eq!(shop["copies"], source["quantitys19"]);
        let counts: Vec<usize> = (1..=5)
            .map(|p| {
                cat.units
                    .values()
                    .filter(|h| h["unlock"].is_null() && h["price"] == p)
                    .count()
            })
            .collect();
        assert_eq!(shop["types"], json!(counts));
        for n in 3..=10 {
            let at = (n - 2) * 5;
            let source_rate: Vec<_> = list(&source["rates19"])[at..at + 5]
                .iter()
                .map(|r| match strval(r) {
                    "-" => 0,
                    v => v.trim_end_matches('%').parse::<u64>().unwrap(),
                })
                .collect();
            assert_eq!(shop["rates"][n.to_string()], json!(source_rate));
        }
        let data = raw("public-team-list.json")?;
        let rank = raw("public-team-rank.json")?;
        let db = assemble(season, &path, &cat, &rank, &data, &V::Null)?;
        let mut partial = data.clone();
        partial.as_object_mut().unwrap().remove("rosterSnapshot");
        partial["list"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r.get("rosterGroup").is_none());
        assert!(assemble(season, &path, &cat, &rank, &partial, &db).is_err());
        assert_eq!(cat.units.len(), 94);
        assert_eq!(cat.units["5550"]["name"], "阿卡丽·K/DA");
        assert_eq!(cat.units["5551"]["name"], "阿卡丽·真实伤害");
        let labels = |id: &str| {
            list(&cat.units[id]["formLabels"])
                .iter()
                .map(strval)
                .collect::<Vec<_>>()
        };
        assert!(labels("5550").contains(&"KDA阿卡丽"));
        assert!(labels("5551").contains(&"阿卡丽（真实伤害）"));
        for id in ["5550", "5551"] {
            assert!(!labels(id).contains(&"5费阿卡丽") && !labels(id).contains(&"阿卡丽"));
        }
        assert_eq!(cat.units["7552"]["price"], 7);
        assert!(strval(&cat.units["7552"]["unlock"]).starts_with("9级起;"));
        assert!(list(&db["augments"]).iter().all(|a| a["icon"].is_string()));
        for (key, bad) in [
            ("version", json!("18.2d")),
            ("provider", json!("legacy")),
            ("days", json!(2)),
            ("catalogAsset", json!("/assets/h5-data-cn-19-../x.json")),
        ] {
            let mut broken = db.clone();
            broken[key] = bad;
            assert!(!valid(&broken), "{key}");
        }
        for (key, bad) in [
            ("heroId", json!("999999")),
            ("position", json!("4,8")),
            ("position", V::Null),
        ] {
            let mut broken = db.clone();
            broken["comps"][0]["heroes"][0][key] = bad;
            assert!(!valid(&broken), "hero {key}");
        }
        let comps = list(&db["comps"]);
        assert_eq!(comps.len(), 42);
        assert_eq!(
            comps
                .iter()
                .filter(|c| super::super::code(c).is_some())
                .count(),
            31
        );
        assert_eq!(comps.iter().filter(|c| c["kind"] == "roster").count(), 10);
        assert_eq!(
            comps
                .iter()
                .filter(|c| !list(&c["conditions"]).is_empty())
                .count(),
            6
        );
        for c in comps.iter().filter(|c| c["kind"] == "guide") {
            let id = strval(&c["compId"]);
            let detail = raw(&format!("strategies/{id}.json"))?;
            let parsed =
                diagrams::parse(&detail, c, &cat, season).with_context(|| id.to_string())?;
            for k in ["positions", "opening", "lead", "augments"] {
                assert_eq!(
                    parsed[k],
                    diagrams::snapshot(season, "19.2d", id)[k],
                    "{id} {k}"
                );
            }
        }
        println!(
            "{} 个弈子，{} 件装备，{} 个羁绊，{} 个强化，{} 套阵容",
            cat.units.len(),
            cat.items.len(),
            cat.traits.len(),
            cat.augments.len(),
            comps.len()
        );
        for (key, value) in [
            ("version", json!("jcc_19.2")),
            ("tier", json!("all")),
            ("days", json!(5)),
            ("asOf", json!(1)),
        ] {
            let mut wrong = data.clone();
            wrong["rosterSnapshot"][key] = value;
            assert!(assemble(season, &path, &cat, &rank, &wrong, &db).is_err());
        }
        let mut bad = data.clone();
        bad["list"].as_array_mut().unwrap().remove(0);
        assert!(assemble(season, &path, &cat, &rank, &bad, &db).is_err());
        let out = root.join("converted");
        fs::create_dir_all(&out)?;
        atomic(&out.join("library.json"), &serde_json::to_vec(&db)?)?;
        assert!(super::super::load(&out).is_some());
        crate::knowledge::sync(&out, &db)?;
        let summary = crate::knowledge::summary(&out, &db)?;
        assert_eq!(summary["counts"]["羁绊机制"], cat.traits.len());
        assert_eq!(summary["counts"]["阵容运营"], comps.len());
        assert!(cat
            .units
            .values()
            .all(|h| !strval(&h["skill"]).is_empty() && !strval(&h["skillText"]).is_empty()));
        assert!(cat.traits.iter().all(|t| !strval(&t["rule"]).is_empty()));
        atomic(&out.join("knowledge.json"), &serde_json::to_vec(&summary)?)?;
        Ok(())
    }
}
