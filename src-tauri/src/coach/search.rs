//! Public guide search for the opt-in builder only. No chat credentials, game
//! observations or saved player notes enter this client.
use anyhow::{ensure, Result};
use regex::Regex;
use reqwest::{Client, Url};
use rig_agent::tool::{DynamicTool, ToolOutput};
use rig_core::message::ToolName;
use serde_json::{json, Value};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

const HOSTS: &[&str] = &[
    "www.9game.cn",
    "www.18183.com",
    "m.18183.com",
    "m.ali213.net",
    "app.ali213.net",
    "shouyou.3dmgame.com",
    "www.gamersky.com",
    "www.yxss.com",
    "www.taptap.cn",
    "www.bilibili.com",
    "m.52pk.com",
    "jcc.qq.com",
    "lol.qq.com",
    "www.gao7.com",
    "www.doyo.cn",
    "www.ali213.net",
    "www.3dmgame.com",
    "www.87g.com",
    "www.duote.com",
    "www.wywyx.com",
    "www.gamekee.com",
    "www.17173.com",
    "jcc.datatft.com",
];

pub(super) fn source(s: &str) -> Option<Url> {
    let u = Url::parse(s).ok()?;
    (s.len() <= 420
        && u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && HOSTS.contains(&u.host_str()?)
        && u.path().len() > 1
        && !s.chars().any(char::is_control))
    .then_some(u)
}
fn clean(raw: &str, tags: &Regex, max: usize) -> String {
    tags.replace_all(raw, "")
        .replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("\\n", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}
fn parse(page: &str, second: bool, set: u64) -> Vec<Value> {
    let link = Regex::new(if second {
        r#"\bdata-url="(https://[^"]{1,420})""#
    } else {
        r#"\bmu="(https://[^"]{1,420})""#
    })
    .unwrap();
    let tags =
        Regex::new(r"(?is)<(?:style|script)\b.*?</(?:style|script)>|<!--.*?-->|<[^>]*>").unwrap();
    let heading = Regex::new(r"(?is)<h3\b[^>]*>(.*?)</h3>").unwrap();
    let seasons = Regex::new(r"(?i)(?:^|[^a-z])s(\d{1,2})").unwrap();
    let allowed = |label: &str| {
        seasons.captures_iter(label).all(|m| {
            m.get(1)
                .is_some_and(|n| n.as_str().parse::<u64>() == Ok(set))
        })
    };
    let mut rows = Vec::new();
    let blocks = if second {
        page.split("<h3")
            .skip(1)
            .map(|v| format!("<h3{v}"))
            .collect::<Vec<_>>()
    } else {
        page.split("mu=\"")
            .skip(1)
            .map(|v| format!("mu=\"{v}"))
            .collect()
    };
    for block in blocks.iter().take(55) {
        let Some(url) = link
            .captures(block)
            .and_then(|m| source(&m[1].replace("&amp;", "&")))
        else {
            continue;
        };
        let Some(h) = heading.captures(block) else {
            continue;
        };
        let title = clean(&h[1], &tags, 90);
        if !allowed(&title) || title.contains("下载") || title.contains("模拟器") {
            continue;
        }
        let tail = &block[h.get(0).unwrap().end()..];
        let summary = clean(
            tail.get(..tail.floor_char_boundary(7000)).unwrap_or(tail),
            &tags,
            245,
        );
        if title.is_empty()
            || summary.chars().count() < 8
            || !(title.contains("铲铲") || summary.contains("铲铲"))
        {
            continue;
        }
        if !allowed(&summary) {
            continue;
        }
        if rows
            .iter()
            .any(|r: &Value| r["title"] == title || r["url"] == url.as_str())
        {
            continue;
        }
        rows.push(json!({"title":title,"url":url.as_str(),"summary":summary}));
        if rows.len() == 5 {
            break;
        }
    }
    rows
}
async fn page(client: &Client, query: &str, second: bool, set: u64) -> Vec<Value> {
    let (endpoint, param) = if second {
        ("https://www.sogou.com/web", "query")
    } else {
        ("https://www.baidu.com/s", "wd")
    };
    let Ok(mut response) = client.get(endpoint).query(&[(param, query)]).send().await else {
        return vec![];
    };
    if !response.status().is_success() {
        return vec![];
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(bytes)) if bytes.len() + body.len() <= 3_000_000 => {
                body.extend_from_slice(&bytes)
            }
            Ok(None) => break,
            _ => return vec![],
        }
    }
    parse(&String::from_utf8_lossy(&body), second, set)
}

#[derive(Clone, Default)]
pub(super) struct Sources(Arc<Mutex<Collection>>);
#[derive(Default)]
struct Collection {
    requests: Vec<String>,
    rows: Vec<Value>,
}
impl Sources {
    pub fn rows(&self) -> Vec<Value> {
        self.0.lock().unwrap().rows.clone()
    }
    pub fn tool(&self, set: u64, terms: String) -> Result<DynamicTool> {
        let client=Client::builder().redirect(reqwest::redirect::Policy::none())
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36")
            .connect_timeout(Duration::from_secs(4)).timeout(Duration::from_secs(8)).build()?;
        ensure!(terms.chars().count() <= 48, "搜索关键词太长");
        let saved = self.clone();
        Ok(DynamicTool::new(
            ToolName::new("search_strategy")?,
            "搜索当前赛季金铲铲攻略。关键词由玩家指定，可再选一个不同角度补查一次。摘要仅为参考。",
            json!({"type":"object","properties":{"focus":{"type":"string","enum":["阵容运营","前期过渡","装备搭配","后期变阵","搜牌节奏"]}},"required":["focus"],"additionalProperties":false}),
            move |args| {
                let client = client.clone();
                let saved = saved.clone();
                let terms = terms.clone();
                Box::pin(async move {
                    let focus = args["focus"].as_str().unwrap_or_default();
                    if !["阵容运营", "前期过渡", "装备搭配", "后期变阵", "搜牌节奏"]
                        .contains(&focus)
                    {
                        return Ok(ToolOutput::json(json!({"error":"请选择已有的攻略分类"})));
                    }
                    {
                        let mut store = saved.0.lock().unwrap();
                        if store.requests.len() >= 2 || store.requests.iter().any(|k| k == focus) {
                            return Ok(ToolOutput::json(
                                json!({"results":store.rows,"status":"已查过或已达上限"}),
                            ));
                        }
                        store.requests.push(focus.to_owned());
                    }
                    let q = format!("金铲铲之战 S{set} {terms} {focus}");
                    let mut rows = page(&client, &q, false, set).await;
                    if rows.len() < 3 {
                        rows.extend(page(&client, &q, true, set).await);
                    }
                    let mut store = saved.0.lock().unwrap();
                    for mut row in rows {
                        if store.rows.len() >= 8 {
                            break;
                        }
                        if store
                            .rows
                            .iter()
                            .any(|r| r["url"] == row["url"] || r["title"] == row["title"])
                        {
                            continue;
                        }
                        row["id"] = json!(store.rows.len() + 1);
                        store.rows.push(row);
                    }
                    Ok(ToolOutput::json(json!({"results":store.rows})))
                })
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn untrusted_search_pages() {
        let html = r#"<article mu="https://www.9game.cn/g/1.html"><h3>金铲铲 S19 运营</h3><script>private</script>先升八级，再找成型阵容</article>
        <a mu="https://www.9game.cn/g/2.html"><h3>金铲铲 S18 旧阵容</h3>上一赛季不能参与本次推荐</a>"#;
        let rows = parse(html, false, 19);
        assert_eq!(rows.len(), 1);
        assert!(!rows[0]["summary"].as_str().unwrap().contains("private"));
        for u in [
            "http://www.9game.cn/test",
            "https://example.net/test",
            "https://www.9game.cn@127.0.0.1/x",
        ] {
            assert!(source(u).is_none());
        }
        let alt = r#"<h3>金铲铲 S19 攻略</h3>第三阶段的过渡阵容<div data-url="https://www.18183.com/gl/1.html">"#;
        assert_eq!(parse(alt, true, 19).len(), 1);
    }
    #[test]
    #[ignore = "public web only, does not contact a model"]
    fn public_search() -> Result<()> {
        let store = Sources::default();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async {
            store
                .tool(19, "".into())?
                .run(json!({"focus":"阵容运营"}))
                .await?;
            Ok::<_, anyhow::Error>(())
        })?;
        let rows = store.rows();
        ensure!(!rows.is_empty(), "未取得公开攻略");
        eprintln!("攻略 {} 篇，首条 {}", rows.len(), rows[0]["title"]);
        Ok(())
    }
}
