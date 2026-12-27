use super::*;
use std::sync::Arc;

#[test]
fn legacy_quota_does_not_disable_or_reconfigure_the_coach() -> Result<()> {
    let c: Config = serde_json::from_value(
        json!({"budget":1,"seconds":12,"enabled":true,"model":"test","token":[3,4]}),
    )?;
    assert!(c.enabled);
    assert_eq!(c.token, [3, 4]);
    assert_eq!(c.seconds, 12);
    assert!(public(&c).get("budget").is_none());
    assert!(serde_json::to_value(c)?.get("budget").is_none());
    Ok(())
}

fn board() -> Value {
    json!({"version":"test","round":"4-2","level":7,"gold":44,"hp":73,"xp":[24,48],"shop":["k"],
        "units":["s"],"traits":{"五杀乐队":4},"candidates":[
         {"id":"A","score":0.6,"rivals":2,"needs":0},{"id":"B","score":0.5,"rivals":0,"needs":0}],
         "preview":"NEVER_SEND","feature":[1234],"nickname":"NEVER_SEND"})
}
fn library() -> Arc<Value> {
    Arc::new(
        json!({"version":"test","heroes":[{"id":"k","name":"凯尔","price":4},{"id":"s","name":"斯维因","price":2}],
        "traits":[{"name":"五杀乐队"}],"hex":{"1":"飞升","2":"冲进舞池"},
        "comps":[{"compId":"A","name":"五杀摇滚","top4Rate":52,"heroes":[{"heroId":"k","heroName":"凯尔","isCarry":true}]},
        {"compId":"B","name":"护卫","top4Rate":60,"heroes":[{"heroId":"s","heroName":"斯维因","isCarry":true}]}]}),
    )
}

#[test]
fn import_validates_locked_ids_against_current_database() {
    let make = |ids: Value, lock: &str| {
        let mut input = board();
        input["lineup"] = ids;
        input["lock"] = json!(lock);
        input["candidates"][0]["id"] = json!("imported");
        tools::Tools::new(PathBuf::new(), library(), input, &tools::Trace::default())
    };
    let tools = make(json!(["k", "s"]), "imported").unwrap();
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(async {
            let ranked = tools.rank.run(json!({"goal":"safe"})).await.unwrap();
            let first = &ranked.as_json().unwrap()[0];
            assert_eq!(first["阵容"], "凯尔 · 自选");
            assert_eq!(first["主力"], "凯尔");
            assert!(first["前四率"].is_null());
            let state = tools.read.run(json!({})).await.unwrap();
            assert_eq!(
                state.as_json().unwrap()["棋盘"]["目标弈子"],
                json!(["凯尔", "斯维因"])
            );
        });
    for ids in [json!([]), json!(["s", "s"]), json!(["s", "unknown"])] {
        assert!(make(ids, "imported").is_err());
    }
    assert!(make(json!(["k", "s"]), "A").is_err());
}

#[test]
fn temporary_nine_is_checked_separately_from_the_locked_team() -> Result<()> {
    let db: Value = serde_json::from_str(include_str!("../../../tests/smeech.json"))?;
    let mut input = board();
    input["lock"] = json!("imported");
    input["candidates"][0]["id"] = json!("imported");
    input["lineup"] =
        json!(["5564", "4569", "3566", "3558", "2556", "4554", "1551", "5565", "5567"]);
    input["smeech"] =
        json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554", "3558"]);
    input["units"] = json!(["1550", "3558"]);
    input["pieces"] = json!([["1550", false, 1], ["3558", true, 1]]);
    input["level"] = json!(9);
    input["gold"] = json!(70);
    input["shop"] = json!(["1562", "2553"]);
    input["buyable"] = input["shop"].clone();
    let make = |data: Value, i: Value| {
        tools::Tools::new(PathBuf::new(), Arc::new(data), i, &tools::Trace::default())
    };
    let mut wrong = input.clone();
    wrong["smeech"][8] = json!("5564");
    assert!(make(db.clone(), wrong).is_err());
    let mut wrong = db.clone();
    wrong["traits"][5]["numList"] = json!("1");
    assert!(make(wrong, input.clone()).is_err());
    let mut wrong = db.clone();
    wrong["set"] = json!(16);
    assert!(make(wrong, input.clone()).is_err());
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let buy = r#"{"action":"buy","target":"芸阿娜","reason":"补解锁组"}"#;
            let mut alt = input.clone();
            alt["smeech"][8] = json!("1559");
            alt["shop"] = json!(["1559"]);
            alt["buyable"] = alt["shop"].clone();
            alt["units"] = json!([]);
            alt["pieces"] = json!([]);
            let sett = r#"{"action":"buy","target":"瑟提","reason":"临时补心之钢"}"#;
            for level in [4, 7, 8] {
                alt["level"] = json!(level);
                assert!(make(db.clone(), alt.clone())?.finish(sett).await.is_err());
            }
            let mut almost = alt.clone();
            almost["units"] = json!(["1550", "2550", "2555", "3552", "4561", "1562", "2558"]);
            assert!(make(db.clone(), almost)?
                .finish(sett)
                .await?
                .contains("瑟提"));
            alt["level"] = json!(9);
            assert!(make(db.clone(), alt)?.finish(sett).await?.contains("瑟提"));
            let tools = make(db.clone(), input.clone())?;
            let s = tools.read.run(json!({})).await?;
            let state = &s.as_json().unwrap()["棋盘"];
            let plan = &state["史密奇专项"];
            assert_eq!(plan["凑齐后预计羁绊"].as_array().unwrap().len(), 9);
            assert_eq!(plan["临时九人"][0][1], "场上");
            assert_ne!(plan["临时九人"][8][1], "场上");
            assert!(!state["目标弈子"]
                .as_array()
                .unwrap()
                .contains(&json!("芸阿娜")));
            assert!(tools.finish(buy).await?.contains("芸阿娜"));
            assert!(tools
                .finish(r#"{"action":"buy","target":"伊泽瑞尔","reason":"其他备选"}"#)
                .await
                .is_err());
            input["readings"] = json!([{"id":"7552","current":9,"total":9,"done":false}]);
            let pending = make(db.clone(), input.clone())?;
            assert!(pending
                .finish(r#"{"action":"roll","amount":1,"reason":"搜史密奇"}"#)
                .await
                .is_err());
            input["gold"] = Value::Null;
            assert!(make(db.clone(), input.clone())?.finish(buy).await.is_err());
            input["gold"] = json!(5);
            input["readings"][0]["done"] = json!(true);
            let ready = make(db.clone(), input.clone())?;
            assert!(ready.finish(buy).await.is_err());
            let deploy = r#"{"action":"deploy","reason":"核对星级和装备再调换"}"#;
            let mut swap = input.clone();
            swap["units"] = json!(["1550", "4569"]);
            swap["pieces"] = json!([["1550", false, 1], ["4569", true, 2]]);
            swap["deployment"] = json!(["4569", "1550"]);
            let advice = make(db.clone(), swap.clone())?.finish(deploy).await?;
            assert!(advice.starts_with("下伊莉丝，上约里克"));
            swap["pieces"][1][1] = json!(false);
            assert!(make(db.clone(), swap.clone())?
                .finish(deploy)
                .await
                .is_err());
            swap["pieces"][1][1] = json!(true);
            swap["pieces"][0][2] = json!(3);
            assert!(make(db.clone(), swap.clone())?
                .finish(deploy)
                .await
                .is_err());
            swap["pieces"][0][2] = json!(1);
            swap["units"] = json!(["1550"]);
            swap["shop"] = json!(["4569"]);
            assert!(make(db.clone(), swap)?.finish(deploy).await.is_err());
            input["shop"] = json!(["7552"]);
            input["buyable"] = input["shop"].clone();
            assert!(make(db, input)?
                .finish(r#"{"action":"buy","target":"史密奇","reason":"已解锁，商店来牌"}"#)
                .await?
                .contains("5 金"));
            Ok(())
        })
}

#[test]
fn cancelled_snapshot_never_calls_model() {
    let (tx, rx) = futures::channel::oneshot::channel();
    let mut meter = agent::Meter {
        cancel: Some(rx),
        ..Default::default()
    };
    tx.send(()).unwrap();
    let error = agent::run(
        &Config::default(),
        PathBuf::new(),
        library(),
        board(),
        3,
        false,
        &mut meter,
    )
    .unwrap_err();
    assert!(error.to_string().contains("取消"));
    assert_eq!(meter.used(), 0);
    assert!(meter.trace.names().is_empty());
}

#[test]
fn locked_routes_and_augment_slots() -> Result<()> {
    let mut input = board();
    input["lock"] = json!("A");
    input["choices"] = json!(["", "2", "1"]);
    let tools = tools::Tools::new(
        PathBuf::new(),
        library(),
        input.clone(),
        &tools::Trace::default(),
    )?;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let alt = tools.rank.run(json!({"goal":"uncontested"})).await?;
            assert_eq!(alt.as_json().unwrap()[0]["阵容"], "五杀摇滚");
            assert!(tools.route.run(json!({})).await?.as_json().unwrap()["未锁定时备选"].is_null());
            let answer = tools
                .finish(r#"{"action":"augment","target":"飞升","reason":"补战力"}"#)
                .await?;
            assert!(answer.starts_with("选第 3 项 · 飞升"));
            assert!(tools
                .finish(r#"{"action":"buy","target":"凯尔","reason":"等强化结束"}"#)
                .await
                .is_err());
            input["choices"] = json!([]);
            let locked = tools::Tools::new(
                PathBuf::new(),
                library(),
                input.clone(),
                &tools::Trace::default(),
            )?;
            assert!(locked
                .finish(r#"{"action":"pivot","target":"护卫","reason":"已锁定"}"#)
                .await
                .is_err());
            input["swap"] = json!("B");
            input["shop"] = json!(["k", "s"]);
            input["buyable"] = json!(["k", "s"]);
            let make =
                |b| tools::Tools::new(PathBuf::new(), library(), b, &tools::Trace::default());
            let choice = make(input.clone())?;
            let change = r#"{"action":"pivot","target":"护卫","reason":"同行多，保留斯维因"}"#;
            assert_eq!(
                choice.route.run(json!({})).await?.as_json().unwrap()["锁定后可建议转向"],
                "护卫"
            );
            assert!(choice.finish(change).await?.contains("考虑转向"));
            assert!(choice
                .finish(r#"{"action":"buy","target":"斯维因","reason":"不是目标"}"#)
                .await
                .is_err());
            assert!(choice
                .finish(r#"{"action":"buy","target":"凯尔","reason":"补主力"}"#)
                .await
                .is_ok());
            input["candidates"][0]["rivals"] = json!(0);
            assert!(make(input.clone())?.finish(change).await.is_err());
            input["candidates"][0]["rivals"] = json!(2);
            input["candidates"][1]["needs"] = json!(1);
            assert!(make(input.clone())?.finish(change).await.is_err());
            input["version"] = json!("other");
            assert!(
                tools::Tools::new(PathBuf::new(), library(), input, &tools::Trace::default())
                    .is_err()
            );
            Ok(())
        })
}

#[test]
fn local_tool_results_and_validation() -> Result<()> {
    let dir = PathBuf::from("../.work/temp").join(format!("coach-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let db = rusqlite::Connection::open(dir.join("knowledge.sqlite3"))?;
    db.execute_batch("DROP TABLE IF EXISTS facts; CREATE TABLE facts(version TEXT, comp TEXT, kind TEXT, heading TEXT, body TEXT,url TEXT,stamp TEXT);
      INSERT INTO facts VALUES ('old','A','DataJ','五杀摇滚','旧攻略','',''),('test','A','DataJ','五杀摇滚','本赛季','','');")?;
    drop(db);
    let events = Arc::new(Mutex::new(Vec::new()));
    let out = events.clone();
    let trace =
        tools::Trace::observe(move |stage, details| out.lock().unwrap().push((stage, details)));
    let tools = tools::Tools::new(dir.clone(), library(), board(), &trace)?;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let read = tools.read.run(json!({})).await?;
            let snapshot = read.as_json().unwrap();
            assert_eq!(snapshot["三回合规划"]["下轮复核"]["估算升级费用"], 24);
            assert_eq!(snapshot["三回合规划"]["未锁定时备选"], "护卫");
            assert_eq!(
                snapshot["三回合规划"]["下轮复核"]["保留主力费用后可刷新"],
                0
            );
            assert_eq!(snapshot["知识库"][0]["摘要"], "本赛季");
            assert_eq!(snapshot["知识库"].as_array().unwrap().len(), 1);
            assert!(!snapshot.to_string().contains("NEVER_SEND"));
            assert_eq!(snapshot["阵容"][0]["阵容"], "五杀摇滚");
            let alt = tools.rank.run(json!({"goal":"uncontested"})).await?;
            assert_eq!(alt.as_json().unwrap()[0]["阵容"], "护卫");
            let spent = tools.money.run(json!({"buy":"凯尔"})).await?;
            assert_eq!(spent.as_json().unwrap()["剩余"], 40);
            {
                let records = events.lock().unwrap();
                assert_eq!(records.len(), 2);
                assert_eq!(records[0].0, "compared");
                assert_eq!(records[0].1["count"], 2);
                assert_eq!(records[0].1["facts"], 1);
                assert_eq!(records[1].0, "purchase");
                assert_eq!(records[1].1["left"], 40);
                assert!(!json!(&*records).to_string().contains("NEVER_SEND"));
            }
            assert_eq!(spent.as_json().unwrap()["保留预算后最多刷新次数"], 0);
            assert!(tools
                .finish(r#"{"action":"buy","target":"凯尔","reason":"买后留40金"}"#)
                .await?
                .starts_with("拿下凯尔"));
            for bad in [
                r#"{"action":"buy","target":"斯维因","reason":"商店没有这张"}"#,
                r#"{"action":"roll","amount":3,"reason":"超支"}"#,
                r#"{"action":"click","reason":"禁止"}"#,
                r#"{"action":"augment","target":"飞升","reason":"无三选一"}"#,
                r#"{"action":"level","target":"7","reason":"同级"}"#,
                "先不刷新，等下回合再升8",
            ] {
                assert!(tools.finish(bad).await.is_err());
            }
            Ok::<_, anyhow::Error>(())
        })?;
    std::fs::remove_file(dir.join("knowledge.sqlite3"))?;
    std::fs::remove_dir(dir)?;
    Ok(())
}

#[test]
#[ignore = "explicitly run with the user's existing AI configuration and synthetic board"]
fn provider_probe() -> Result<()> {
    ensure!(
        std::env::var("GOLDEN_SPATULA_BUDDY_LIVE_PROVIDER_TEST").as_deref() == Ok("1"),
        "Set GOLDEN_SPATULA_BUDDY_LIVE_PROVIDER_TEST=1 to run a billable provider test"
    );
    let dir = Path::new("../GoldenSpatulaBuddy/data");
    let config = load(dir);
    ensure!(config.enabled, "请先配置");
    let db = Arc::new(data::load(dir).context("缺少数据")?);
    let comp = data::list(&db["comps"])
        .iter()
        .find(|c| c["name"] == "五杀摇滚")
        .context("缺少测试阵容")?;
    let input = json!({"version":db["version"],"round":"4-2","level":7,"gold":44,"hp":73,"xp":[24,48],
        "units":["2557","2550"],"shop":["4558","4569"],"traits":{"五杀乐队":4},
        "candidates":[{"id":comp["compId"],"score":0.82,"rivals":0,"needs":0}],
        "local":"商店可拿凯尔，保留40金币，不刷新。"});
    let mut meter = agent::Meter::default();
    let t = Instant::now();
    let result = agent::run(&config, dir.into(), db, input, 3, false, &mut meter);
    println!(
        "provider ms={} requests={} managed={} tools={:?}",
        t.elapsed().as_millis(),
        meter.used(),
        meter.managed,
        meter.trace.names()
    );
    let answer = result?;
    println!("action={}", answer.lines().next().unwrap_or_default());
    ensure!(meter.trace.names().contains(&"validate_action"), "缺少校验");
    Ok(())
}

#[test]
fn rig_rounds_and_compatibility() -> Result<()> {
    use std::{net::TcpListener, time::Duration};
    for (limit, mode, expected) in [
        (3, "native", 3),
        (2, "native", 2),
        (3, "unsupported", 2),
        (1, "managed", 1),
        (3, "unauthorized", 1),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}/v1/chat/completions", listener.local_addr()?);
        listener.set_nonblocking(true)?;
        let server = thread::spawn(move || -> Result<Vec<Value>> {
            let mut seen = vec![];
            let wait = Instant::now();
            while seen.len() < expected {
                let Ok((socket, _)) = listener.accept() else {
                    ensure!(
                        wait.elapsed() < Duration::from_secs(4),
                        "incomplete request flow"
                    );
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                socket.set_nonblocking(false)?;
                let p = mock::request(&socket)?;
                let i = seen.len();
                seen.push(p);
                if mode == "unauthorized" || i == 0 && mode == "unsupported" {
                    mock::respond(
                        &socket,
                        if mode == "unauthorized" { 401 } else { 400 },
                        &json!({"error":{"message":"MOCK_ONLY","type":"invalid_request_error"}}),
                    )?;
                    continue;
                }
                let call = |id: &str, name: &str, args: Value| json!({"type":"function","id":id,"function":{"name":name,"arguments":args.to_string()}});
                let message = if mode == "native" && i == 0 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("state","read_state",json!({}))]})
                } else if mode == "native" && i == 1 && limit == 3 {
                    json!({"role":"assistant","content":null,"tool_calls":[call("cost","economy_plan",json!({"buy":"凯尔"})),call("alt","rank_comps",json!({"goal":"safe"})),call("check","validate_action",json!({"action":"hold","reason":"等来牌"}))]})
                } else {
                    json!({"role":"assistant","content":json!({"action":"hold","reason":"等来牌"}).to_string()})
                };
                let finish = if message["tool_calls"].is_array() {
                    "tool_calls"
                } else {
                    "stop"
                };
                mock::respond(
                    &socket,
                    200,
                    &json!({"id":"test","model":"test","choices":[{"index":0,"message":message,"finish_reason":finish}]}),
                )?;
            }
            Ok(seen)
        });
        let c = Config {
            base,
            model: "test".into(),
            ..Default::default()
        };
        let mut meter = agent::Meter::default();
        let answer = agent::run(
            &c,
            PathBuf::from("../.work/no_test_data/missing"),
            library(),
            board(),
            limit,
            false,
            &mut meter,
        );
        let requests = server.join().unwrap()?;
        assert_eq!(meter.used(), expected, "{mode}");
        if mode == "unauthorized" {
            assert!(!answer.unwrap_err().to_string().contains("MOCK_ONLY"));
            continue;
        }
        assert_eq!(answer?, "先留钱，不刷新\n等来牌");
        let last = requests.last().unwrap();
        if mode == "native" {
            assert_eq!(requests[0]["tool_choice"], "required");
            assert_eq!(last["tool_choice"], "none");
            let ids = data::list(&last["messages"])
                .iter()
                .filter(|m| m["role"] == "tool")
                .filter_map(|m| m["tool_call_id"].as_str())
                .collect::<Vec<_>>();
            if limit == 3 {
                assert_eq!(ids, ["state", "cost", "alt", "check"])
            } else {
                assert_eq!(ids, ["state"])
            }
        } else {
            assert!(data::list(&last["tools"]).is_empty());
        }
        assert_eq!(meter.managed, mode != "native");
        assert!(last["messages"].to_string().contains("凯尔"));
    }
    Ok(())
}

#[test]
fn unlock_gates_and_special_traits_reach_agent() -> Result<()> {
    let mut lib = library();
    let db = Arc::make_mut(&mut lib);
    db["set"] = json!(19);
    db["heroes"][0]["unlock"] = json!("7级起;4个不同的【五杀乐队】或【迅击鼓手】弈子。");
    db["comps"][0]["traits"] = json!([{"name":"五杀乐队"}]);
    db["traits"][0]["rule"] = json!("战斗机制");
    db["augments"] = json!([{"id":"3","descText":"获得五杀乐队棱彩任务","name":"棱彩巡演"}]);
    let mut b = board();
    b["shop"] = json!([]);
    b["progress"] = json!({"k":"4/4 人"});
    b["augments"] = json!(["3"]);
    let create = |input: &Value| {
        tools::Tools::new(
            std::env::temp_dir().join("buddy-no-database"),
            lib.clone(),
            input.clone(),
            &tools::Trace::default(),
        )
    };
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let t = create(&b)?;
            let state = t.read.run(json!({})).await?;
            let info = &state.as_json().unwrap()["棋盘"]["赛季机制"];
            assert_eq!(info["解锁任务"][0]["状态"], "解锁未确认");
            assert_eq!(info["解锁任务"][0]["当前估计"], "4/4 人");
            assert_eq!(info["羁绊"][0]["机制"], "战斗机制");
            assert_eq!(info["已选棱彩任务"][0]["强化"], "棱彩巡演");
            let roll = r#"{"action":"roll","amount":1,"reason":"搜凯尔"}"#;
            assert!(t.finish(roll).await.is_err());
            b["readings"] = json!([{"id":"k","current":3,"total":4,"stale":true}]);
            let panel = create(&b)?.read.run(json!({})).await?;
            let goal = &panel.as_json().unwrap()["棋盘"]["赛季机制"]["解锁任务"][0]["任务栏"];
            assert_eq!(goal["当前"], 3);
            assert_eq!(goal["上次读数"], true);
            for row in [
                json!({"id":"k","current":4,"total":4}),
                json!({"id":"k","current":3,"total":4,"done":true}),
                json!({"id":"k","current":9,"total":9,"done":true}),
            ] {
                b["readings"] = json!([row]);
                assert!(create(&b)?.finish(roll).await.is_err());
            }
            b["readings"] = json!([{"id":"k","done":true}]);
            assert!(create(&b)?.finish(roll).await.is_ok());
            b["readings"] = json!([]);
            b["confirmed"] = json!(["k"]);
            assert!(create(&b)?.finish(roll).await.is_ok());
            b["confirmed"] = json!([]);
            b["shop"] = json!(["k"]);
            b["choices"] = json!(["3"]);
            b["augments"] = json!([]);
            let seen = create(&b)?.read.run(json!({})).await?;
            let info = &seen.as_json().unwrap()["棋盘"]["赛季机制"];
            assert_eq!(info["解锁任务"][0]["状态"], "在商店，尚未持有");
            assert_eq!(info["候选未选"][0]["强化"], "棱彩巡演");
            assert_eq!(info["已选棱彩任务"], json!([]));
            Ok::<_, anyhow::Error>(())
        })?;
    Ok(())
}
