//! Out-of-match roster studio. A draft is never a live action or a lock.
use super::{
    agent,
    formation::{Layout, CELLS},
    search, Config,
};
use crate::{data::list, post};
use anyhow::{ensure, Context, Result};
use futures::{
    channel::oneshot,
    future::{select, Either},
};
use serde_json::{json, Value};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

static ACTIVE: Mutex<Option<(u64, oneshot::Sender<()>)>> = Mutex::new(None);
const TOPICS: [&str; 8] = [
    "运营思路",
    "前期过渡",
    "中期运营",
    "后期运营",
    "搜牌节奏",
    "换人顺序",
    "装备分析",
    "强化符文",
];
pub(super) fn cancel(id: Option<u64>) {
    let mut slot = ACTIVE.lock().unwrap();
    if slot
        .as_ref()
        .is_some_and(|(n, _)| id.is_none_or(|v| v == *n))
    {
        if let Some((_, tx)) = slot.take() {
            let _ = tx.send(());
        }
    }
}
pub(super) fn open(_app: &tauri::AppHandle, s: &str) -> Result<()> {
    let url = search::source(s).context("仅能查看受支持的公开攻略")?;
    #[cfg(feature = "smoke")]
    post(_app, "smokeLink", url.as_str());
    #[cfg(not(feature = "smoke"))]
    std::process::Command::new("explorer.exe")
        .arg(url.as_str())
        .spawn()?;
    Ok(())
}
fn catalog<'a>(db: &'a Value, key: &str, id: &str) -> Option<&'a Value> {
    list(&db[key]).iter().find(|h| h["id"] == id)
}
fn ids(db: &Value, v: &Value) -> Result<Vec<String>> {
    let array = v.as_array().context("阵容名单格式错误")?;
    ensure!(array.len() <= CELLS, "阵容超出棋盘空位");
    let mut out = Vec::new();
    for id in array {
        let key = id.as_str().context("请核对弈子编号")?;
        ensure!(
            catalog(db, "heroes", key).is_some() && !out.iter().any(|s| s == key),
            "名单中有重复或非本季弈子"
        );
        out.push(key.to_owned());
    }
    Ok(out)
}
fn plain(v: &Value, max: usize) -> String {
    v.as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}
struct Draft {
    team: Vec<String>,
    idea: String,
    keywords: String,
    online: bool,
    keep: bool,
    gear: Value,
    boards: Option<[Layout; 3]>,
}
impl Draft {
    fn read(db: &Value, msg: &Value, only: bool) -> Result<Self> {
        ensure!(
            db["set"] == msg["set"]
                && db["version"] == msg["version"]
                && db["set"].as_u64().is_some(),
            "赛季资料已变，请重新打开构筑"
        );
        let team = ids(db, &msg["units"])?;
        let keywords = plain(&msg["keywords"], 48);
        ensure!(
            keywords
                .chars()
                .all(|c| c.is_alphanumeric() || " ·、/-+".contains(c)),
            "搜索词只填写游戏、英雄或羁绊名"
        );
        let idea = if only {
            String::new()
        } else {
            plain(&msg["idea"], 600)
        };
        let keep = msg["keep"] == true;
        ensure!(
            only || !keep || !team.is_empty(),
            "仅优化运营需要先摆好后期棋盘"
        );
        let mut gear = json!({});
        for id in &team {
            let items = list(&msg["gear"][id])
                .iter()
                .filter_map(Value::as_str)
                .take(3)
                .filter_map(|key| catalog(db, "items", key))
                .map(|i| i["name"].clone())
                .collect::<Vec<_>>();
            if !items.is_empty() {
                gear[id] = json!(items);
            }
        }
        let boards = if only || msg["boards"].is_null() {
            None
        } else {
            let boards = Layout::read_three(db, &msg["boards"], false)?;
            let last = &boards[2];
            ensure!(
                last.slots.len() == team.len()
                    && last.slots.iter().all(|p| team.contains(&p.0))
                    && last
                        .carry
                        .as_ref()
                        .is_none_or(|id| team.first() == Some(id)),
                "后期名单已变化，请核对草稿"
            );
            Some(boards)
        };
        Ok(Self {
            boards,
            team,
            idea,
            keywords,
            keep,
            gear,
            online: only || msg["online"] == true,
        })
    }
    fn prompt(&self, db: &Value, sources: &[Value]) -> String {
        let units = list(&db["heroes"])
            .iter()
            .map(|h| json!([h["id"], h["name"], h["price"], h["traits"], h["unlock"]]))
            .collect::<Vec<_>>();
        let items = list(&db["items"])
            .iter()
            .filter(|i| i["type"] == "成型装备")
            .map(|i| json!([i["id"], i["name"]]))
            .collect::<Vec<_>>();
        let mut comps = list(&db["comps"])
            .iter()
            .filter(|c| list(&c["conditions"]).is_empty())
            .collect::<Vec<_>>();
        comps.sort_by_key(|c| {
            std::cmp::Reverse(
                list(&c["heroes"])
                    .iter()
                    .filter(|h| self.team.iter().any(|k| h["heroId"] == *k))
                    .count(),
            )
        });
        let samples = comps
            .iter()
            .take(3)
            .map(|c| {
                json!([
                    c["name"],
                    list(&c["heroes"])
                        .iter()
                        .map(|u| &u["heroId"])
                        .collect::<Vec<_>>()
                ])
            })
            .collect::<Vec<_>>();
        let data = json!({"版本":db["version"],"赛季":db["set"],"玩家想法":self.idea,"主题":self.keywords,
            "已有后期弈子":self.team,"已有装备":self.gear,"现有三阶段棋盘":self.boards,"只改运营":self.keep,
            "本季弈子_编号名称费用羁绊解锁条件":units,"成装_编号名称":items,"版本阵容参考":samples,
            "外部搜索摘要":sources,"运营字段":TOPICS});
        format!(
            r#"仅返回一个 JSON 对象 {{"title":"短标题","boards":[{{"index":0,"level":2,"carry":"弈子编号","slots":[["弈子编号",1,4,2,["成装编号"]]]}}],"notes":{{"运营思路":"...","前期过渡":"...","中期运营":"...","后期运营":"...","搜牌节奏":"...","换人顺序":"...","装备分析":"...","强化符文":"..."}},"used":[]}}。
boards 示例只演示结构，实际必须按前中后期返回完整三张棋盘，index 依次为 0、1、2。level 是教练开始参考该阶段的等级，取 1 到 10 的整数并逐阶段递增，前期从低等级开始。每阶段按合理人口和费用构筑，按玩家的核心、站位和留牌偏好调整，尽量复用已有阵容。只改运营时省略 boards，按现有三张棋盘写运营，不调整名单、主 C、位置或装备。
每个 slot 固定五项 [本季弈子编号字符串,排,列,目标星级,成装编号字符串数组]。排为 1 到 4，1 为前排，4 为后排。列为 1 到 7，从左到右错位。每张棋盘内弈子和格子各不重复，星级 1 到 3。carry 必须是该棋盘的一员且配有装备，每人最多三件，空装用 []。前期合理安排打工牌，中期有承接，后期给出能上场的成型阵容。只有满足明确条件才安排解锁牌，解锁参考组不得混入后期目标。
运营每项不超过 140 字。分阶段写清主 C、装备交接、谁下谁上、何时换、未到牌时继续用谁、升人口和 D 牌停手条件。used 只填写实际参考的搜索结果序号，未参考则空数组并注明本地推演。必要时用 search_strategy 按主题补查。
{data}"#
        )
    }
    fn check(&self, db: &Value, raw: &str, rows: &[Value]) -> Result<Value> {
        ensure!(raw.len() <= 32000, "构筑内容太长，请重试");
        let raw = raw
            .trim()
            .trim_start_matches("\x60\x60\x60json")
            .trim_matches('\x60')
            .trim();
        let v: Value =
            serde_json::from_str(raw).context("模型未返回有效的构筑 JSON，原阵容保留")?;
        let mut gear = json!({});
        let (team, boards) = if self.keep {
            (self.team.clone(), Value::Null)
        } else {
            let boards = Layout::read_three(db, &v["boards"], true)?;
            let last = &boards[2];
            let mut team = Vec::new();
            for (id, _, _, _, items) in &last.slots {
                team.push(id.clone());
                if !items.is_empty() {
                    gear[id] = json!(items);
                }
            }
            team.sort_by_key(|id| last.carry.as_ref() != Some(id));
            (team, json!(boards))
        };
        let mut notes = json!({});
        for topic in TOPICS {
            let s = plain(&v["notes"][topic], 480);
            if !s.is_empty() {
                notes[topic] = json!(s);
            }
        }
        ensure!(
            TOPICS[..5].iter().all(|k| notes[*k].is_string()),
            "缺少分阶段运营或搜牌节奏，已保留原阵容"
        );
        let sources = rows
            .iter()
            .filter(|r| list(&v["used"]).contains(&r["id"]))
            .map(|r| json!({"url":r["url"],"title":r["title"]}))
            .collect::<Vec<_>>();
        Ok(
            json!({"boards":boards,"units":team,"title":plain(&v["title"],40),"keep":self.keep,"gear":gear,"notes":notes,"sources":sources}),
        )
    }
}
async fn generate(
    c: &Config,
    db: &Value,
    d: &Draft,
    only: bool,
    progress: impl Fn(&[Value]),
) -> Result<Value> {
    let store = search::Sources::default();
    let tool = if d.online {
        let tool = store.tool(db["set"].as_u64().unwrap_or_default(), d.keywords.clone())?;
        tool.run(json!({"focus":"阵容运营"})).await?;
        Some(tool)
    } else {
        None
    };
    let before = store.rows();
    if only {
        return Ok(json!({"rows":before}));
    }
    progress(&before);
    let answer = agent::compose(c, d.prompt(db, &before), tool).await?;
    let rows = store.rows();
    let plan = d.check(db, &answer, &rows)?;
    Ok(json!({"rows":rows,"plan":plan}))
}
pub(super) fn start(
    app: tauri::AppHandle,
    c: Config,
    db: Arc<Value>,
    msg: &Value,
    id: u64,
    only: bool,
) -> Result<()> {
    ensure!(
        only || (!c.model.is_empty() && !c.base.is_empty()),
        "请先在「设置 → AI 教练 → 大模型 API 设置」保存一个接口，也可以只搜索攻略"
    );
    let d = Draft::read(&db, msg, only)?;
    let (tx, rx) = oneshot::channel();
    let mut slot = ACTIVE.lock().unwrap();
    ensure!(slot.is_none(), "上一份构筑尚未完成");
    *slot = Some((id, tx));
    drop(slot);
    std::thread::spawn(move || {
        crate::low_priority();
        let output = (|| -> Result<Value> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(async {
                let compute = tokio::time::timeout(
                    Duration::from_secs(105),
                    generate(&c, &db, &d, only, |rows| {
                        post(&app, "builderProgress", json!({"request":id,"rows":rows}));
                    }),
                );
                match select(rx, Box::pin(compute)).await {
                    Either::Left(_) => anyhow::bail!("构筑已取消"),
                    Either::Right((v, _)) => v.context("搜索或构筑超时，原阵容保留")?,
                }
            })
        })();
        let mut slot = ACTIVE.lock().unwrap();
        if slot.as_ref().is_none_or(|(n, _)| *n != id) {
            return;
        }
        *slot = None;
        drop(slot);
        let mut result = output.unwrap_or_else(|e| json!({"error":e.to_string()}));
        result["request"] = json!(id);
        post(&app, "builderResult", result);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::mock;
    use std::{net::TcpListener, thread, time::Instant};
    fn data() -> Value {
        json!({"version":"19.2d","set":19,"heroes":[{"id":"a","name":"甲"},{"id":"b","name":"乙"}],
            "items":[{"id":"i","name":"弓","type":"成型装备"}],"comps":[]})
    }
    fn response() -> Value {
        json!({"title":"练习","boards":[
            {"index":0,"level":2,"carry":"b","slots":[["b",1,4,1,["i"]]]},
            {"index":1,"level":5,"carry":"a","slots":[["a",4,1,2,["i"]],["b",1,4,2,[]]]},
            {"index":2,"level":8,"carry":"a","slots":[["b",1,2,2,[]],["a",4,7,2,["i"]]]}
        ],"used":[1,2,500],
            "notes":{"运营思路":"稳场","前期过渡":"先留甲","中期运营":"带装备","后期运营":"看星级","搜牌节奏":"升八再搜","我的备注":"NEVER_SEND"}})
    }
    #[test]
    fn verified_draft_never_applies_foreign_cards_or_links() -> Result<()> {
        let db = data();
        let mut payload = json!({"set":19,"version":"19.2d","units":["b","a"],"keep":false,"keywords":"主唱","private":"NEVER_SEND"});
        let d = Draft::read(&db, &payload, false)?;
        let mut raw = response();
        let links = [json!({"id":1,"title":"公开内容","url":"https://www.9game.cn/test"})];
        let valid = d.check(&db, &raw.to_string(), &links)?;
        assert_eq!(list(&valid["sources"]).len(), 1);
        assert!(!valid.to_string().contains("NEVER_SEND"));
        assert!(!d.prompt(&db, &links).contains("NEVER_SEND"));
        assert_eq!(valid["units"], json!(["a", "b"]));
        assert_eq!(valid["gear"]["a"], json!(["i"]));
        assert_eq!(valid["boards"][0]["carry"], "b");
        for (path, bad) in [
            ("/boards/1/slots/1", json!(["b", 4, 1, 1, []])),
            ("/boards/1/slots/1/0", json!("a")),
            ("/boards/1/slots/1/0", json!("foreign")),
            ("/boards/1/slots/1/1", json!(5)),
            ("/boards/0/slots/0/4", json!(["fake"])),
            ("/boards/1/slots/0/4", json!(["i", "i", "i", "i"])),
            ("/boards/0/slots/0/4", json!([])),
            ("/boards/1/carry", json!("other")),
            ("/boards/2/level", json!(5)),
            ("/boards/0", Value::Null),
            ("/notes/中期运营", Value::Null),
        ] {
            raw = response();
            *raw.pointer_mut(path).unwrap() = bad;
            assert!(d.check(&db, &raw.to_string(), &links).is_err(), "{path}");
        }
        raw = response();
        raw["boards"] = Value::Null;
        assert!(d.check(&db, &raw.to_string(), &links).is_err());
        payload["keep"] = json!(true);
        let kept = Draft::read(&db, &payload, false)?.check(&db, &raw.to_string(), &links)?;
        assert_eq!(kept["units"], payload["units"]);
        assert_eq!(kept["gear"], json!({}));
        assert!(kept["boards"].is_null());
        payload["boards"] = response()["boards"].clone();
        payload["units"] = json!(["a", "b"]);
        let draft = Draft::read(&db, &payload, false)?;
        assert!(draft.prompt(&db, &[]).contains("现有三阶段棋盘"));
        payload["boards"][0]["text"] = json!("NEVER_SEND");
        assert!(Draft::read(&db, &payload, false).is_err());
        assert!(Draft::read(&db, &payload, true)?.boards.is_none());
        payload["set"] = json!(18);
        assert!(Draft::read(&db, &payload, false).is_err());
        Ok(())
    }
    #[test]
    fn builder_tool_and_compatibility() -> Result<()> {
        #[derive(Clone, Copy)]
        enum Reply {
            Reject(u16),
            Search,
            Finish,
        }
        use Reply::*;
        // The model can reject reasoning and still be perfectly able to search.
        let cases: &[(&str, bool, &[Reply])] = &[
            ("auto", true, &[Search, Finish]),
            ("high", true, &[Reject(422), Search, Finish]),
            ("high", true, &[Reject(400), Reject(422), Finish]),
            ("default", true, &[Reject(400), Finish]),
            ("high", false, &[Reject(400), Finish]),
            ("high", true, &[Search, Reject(400)]),
            ("high", true, &[Reject(429)]),
            ("high", true, &[Reject(401)]),
        ];
        for &(effort, online, replies) in cases {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            listener.set_nonblocking(true)?;
            let base = format!("http://{}/v1", listener.local_addr()?);
            let expected = replies.to_vec();
            let server = thread::spawn(move || -> Result<()> {
                let start = Instant::now();
                let mut level = match effort {
                    "auto" => Some("medium"),
                    "default" => None,
                    other => Some(other),
                };
                let mut tools = online;
                let mut searched = false;
                for (i, reply) in expected.into_iter().enumerate() {
                    let socket = loop {
                        if let Ok((socket, _)) = listener.accept() {
                            break socket;
                        }
                        ensure!(
                            start.elapsed() < Duration::from_secs(5),
                            "loopback timed out"
                        );
                        thread::sleep(Duration::from_millis(5));
                    };
                    // Windows can inherit nonblocking mode from the listener.
                    // The mock waits for the HTTP body with a bounded timeout.
                    socket.set_nonblocking(false)?;
                    let p = mock::request(&socket)?;
                    assert!(p["messages"].to_string().contains("阵容构筑教练"));
                    assert_eq!(p["reasoning_effort"].as_str(), level);
                    if tools {
                        assert_eq!(p["tools"][0]["function"]["name"], "search_strategy");
                    } else {
                        assert!(list(&p["tools"]).is_empty());
                    }
                    if searched {
                        assert!(list(&p["messages"]).iter().any(|m| m["role"] == "tool"
                            && m["content"].to_string().contains("搜索角度")));
                    }
                    if i == 2 && tools {
                        assert_eq!(p["tool_choice"], "none");
                    }
                    if let Reject(code) = reply {
                        mock::respond(
                            &socket,
                            code,
                            &json!({"error":{"message":"unsupported","type":"invalid_request_error"}}),
                        )?;
                        if level.take().is_none() {
                            tools = false;
                        }
                        continue;
                    }
                    let msg = if matches!(reply, Search) {
                        searched = true;
                        json!({"role":"assistant","content":null,"tool_calls":[{"id":"look","type":"function","function":{"name":"search_strategy","arguments":"{\"focus\":\"装备搭配\"}"}}]})
                    } else {
                        json!({"role":"assistant","content":response().to_string()})
                    };
                    mock::respond(
                        &socket,
                        200,
                        &json!({"id":"test","model":"test","choices":[{"index":0,"message":msg,"finish_reason":if matches!(reply, Search){"tool_calls"}else{"stop"}}]}),
                    )?;
                }
                Ok(())
            });
            let c = Config {
                base,
                model: "test".into(),
                reasoning: serde_json::from_value(json!({"reasoningEffort":effort}))?,
                ..Default::default()
            };
            let tool = rig_agent::tool::DynamicTool::new(
                rig_core::message::ToolName::new("search_strategy")?,
                "搜索",
                json!({"type":"object","properties":{"focus":{"type":"string"}}}),
                |args| {
                    Box::pin(async move {
                        Ok(rig_agent::tool::ToolOutput::json(
                            json!({"搜索角度":args["focus"]}),
                        ))
                    })
                },
            );
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let db = data();
            let draft = Draft::read(
                &db,
                &json!({"set":19,"version":"19.2d","units":[],"idea":"保血"}),
                false,
            )?;
            let answer = rt.block_on(agent::compose(
                &c,
                draft.prompt(&db, &[]),
                online.then_some(tool),
            ));
            server.join().unwrap()?;
            if let Some(Reject(code)) = replies.last() {
                let message = answer.unwrap_err().to_string();
                let hint = match code {
                    401 => "授权",
                    429 => "限流",
                    _ => "工具调用",
                };
                assert!(message.contains(hint), "{message}");
                continue;
            }
            let checked = draft.check(&db, &answer?, &[])?;
            assert_eq!(checked["boards"][2]["slots"][1][2], 7);
        }
        Ok(())
    }
}
