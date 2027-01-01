use super::*;
use crate::data::list;

// Share the actual 6-1 and 5-2 fixtures with the local planner. Neither the
// tool nor its tests load player settings, screenshots or a live provider.
pub(super) fn round(case: &str) -> (Value, Value) {
    let sample: Value =
        serde_json::from_str(include_str!("../../../../tests/rounds.json")).unwrap();
    let heroes: Vec<_> = list(&sample["heroes"])
        .iter()
        .map(|h| json!({"id":h[0],"name":h[1],"price":h[2],"traits":h[4]}))
        .collect();
    let team: Vec<_> = heroes
        .iter()
        .take(9)
        .enumerate()
        .map(|(i, h)| json!({"heroId":h["id"],"heroName":h["name"],"isCarry":i==0}))
        .collect();
    let traits: Vec<_> = sample["tiers"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, tiers)| json!({"name":name,"numList":tiers}))
        .collect();
    let db = json!({"version":sample["version"],"set":sample["set"],"heroes":heroes,"traits":traits,
        "comps":[{"compId":"A","name":"五杀乐队","heroes":team}],"hex":{"30009":"投资++","20009":"投资+"}});
    let r = &sample["rounds"][case];
    let pieces: Vec<_> = ["field", "bench"]
        .into_iter()
        .flat_map(|group| {
            list(&r[group])
                .iter()
                .map(move |p| json!([p[0], group == "bench", p[1]]))
        })
        .collect();
    let units: Vec<_> = heroes.iter().take(9).map(|h| &h["id"]).collect();
    let mut b = json!({"version":sample["version"],"round":r["round"],"gold":r["gold"],"level":r["level"],
        "hp":r["hp"],"xp":r["xp"],"seconds_left":r["timer"],"shop_complete":true,"shop":[],
        "field_count":list(&r["field"]).len(),"bench_count":list(&r["bench"]).len(),
        "pieces":pieces,"units":units,"lock":"A","candidates":[{"id":"A","score":0.8,"needs":0,"rivals":0}]});
    if case == "pair" {
        b["timing"] = json!({"id":"4569","max":2,"keep":54,"level":false});
        b["plans"] = json!({"chosen":"roll","options":[{"key":"hold","cost":0,"left":58},
            {"key":"level","id":"5557","level":9,"cost":12,"left":46,"now":false,"gap":4,"floor":50},
            {"key":"roll","id":"4569","star":2,"max":2,"cost":4,"left":54}]});
    } else {
        b["timing"] = json!({"id":"","max":0,"keep":0,"level":true,"fill":"5557"});
        b["plans"] = json!({"chosen":"level","options":[{"key":"hold","cost":0,"left":48},
            {"key":"level","id":"5557","level":9,"cost":8,"left":40,"now":true,"gap":0,"floor":40},
            {"key":"roll","id":"5557","star":0,"max":1,"cost":2,"left":46}]});
    }
    (db, b)
}

fn make(db: &Value, b: Value) -> Result<tools::Tools> {
    tools::Tools::new(
        PathBuf::new(),
        Arc::new(db.clone()),
        b,
        &tools::Trace::default(),
    )
}

#[test]
fn plan_numbers_price_a_real_bench_fill_without_permitting_a_marker() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let (db, mut b) = round("level");
            b["traits"] = json!({"五杀乐队":6});
            b["marks"] = json!([{"kind":"position","id":"4558","row":4,"col":7}]);
            let trace = tools::Trace::default();
            let t = tools::Tools::new(PathBuf::new(), Arc::new(db), b, &trace)?;
            assert!(t.has_plans() && t.compare_before_deciding());
            let state = t.read.run(json!({})).await?;
            assert_eq!(
                state.as_json().unwrap()["棋盘"]["方案"]["可选编号"],
                json!(["hold", "level", "roll"])
            );
            let result = t.plans.run(json!({})).await?;
            let level = &result.as_json().unwrap()["方案"][1];
            assert_eq!(level["升后补位"], "莫德凯撒");
            assert_eq!(level["花后余额"], 40);
            assert_eq!(level["经验缺口"], 8);
            assert_eq!(level["补位后试算"]["升档"], json!([["五杀乐队", 7]]));
            assert_eq!(level["补位后试算"]["失去"], json!([]));
            let mark = t
                .mark
                .run(json!({"kind":"position","hero":"凯尔","row":4,"col":7}))
                .await?;
            assert_eq!(mark.as_json().unwrap()["valid"], false);
            t.finish(r#"{"action":"hold","reason":"保留现阵，等新牌后复核。"}"#)
                .await?;
            assert!(trace.take_mark().is_none());
            let line = t
                .finish(r#"{"action":"level","reason":"升后核对莫德凯撒能否开七五杀。"}"#)
                .await?;
            assert!(line.starts_with("升到 9 级 · 约 8 金"));
            assert!(t
                .finish(r#"{"action":"deploy","plan":"level","reason":"提前补位。"}"#)
                .await
                .is_err());
            assert!(trace.take_mark().is_none());
            Ok(())
        })
}

#[test]
fn plan_rolls_have_their_own_budget_and_ids_but_only_one_action() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let (db, mut b) = round("pair");
            let t = make(&db, b.clone())?;
            assert!(t.has_plans());
            let all = t.plans.run(json!({"ids":["roll","level"]})).await?;
            let rows = &all.as_json().unwrap()["方案"];
            assert_eq!(rows[0]["命中可合星"], 2);
            assert_eq!(rows[0]["命中后另买一张最低余额"], 50);
            assert_eq!(rows[1]["还差金币"], 4);
            assert_eq!(rows[1]["本轮可执行"], false);
            for invalid in [
                json!({"ids":[]}),
                json!({"ids":["hold","hold"]}),
                json!({"ids":["switch"]}),
                json!({"ids":["level"],"cost":0}),
                json!({"ids":null}),
            ] {
                assert!(t.plans.run(invalid).await?.as_json().unwrap()["错误"].is_string());
            }
            for action in [
                json!({"action":"level","plan":"level","reason":"预演不等于能升。"}),
                json!({"action":"roll","plan":"level","amount":2,"reason":"拼接别的动作。"}),
                json!({"action":"roll","plan":"roll","amount":3,"reason":"超预算。"}),
                json!({"action":"hold","plan":"other","reason":"伪造编号。"}),
                json!({"action":"roll","plan":"roll","amount":1,"id":"5557","reason":"改目标。"}),
            ] {
                assert_eq!(
                    t.check.run(action).await?.as_json().unwrap()["valid"],
                    false
                );
            }
            let line = t
                .finish(r#"{"action":"roll","amount":2,"reason":"找约里克，见到即停。"}"#)
                .await?;
            assert!(line.starts_with("最多 D 2 次找约里克 · 54 金停"));

            b["plans"]["chosen"] = json!("hold");
            b["timing"] = json!({"level":false,"id":"","max":0,"keep":0,"fill":"5557"});
            let t = make(&db, b)?;
            assert!(t.has_plans());
            assert!(t
                .finish(r#"{"action":"roll","amount":1,"reason":"没有选择编号。"}"#)
                .await
                .is_err());
            let line = t
                .finish(r#"{"action":"roll","plan":"roll","amount":1,"reason":"只搜一次约里克。"}"#)
                .await?;
            assert!(line.starts_with("最多 D 1 次找约里克 · 56 金停"));
            Ok(())
        })
}

#[test]
fn plan_choices_share_a_board_but_not_the_default_spend_permission() -> Result<()> {
    let (db, mut b) = round("pair");
    b["gold"] = json!(62);
    b["plans"]["options"][0]["left"] = json!(62);
    b["plans"]["options"][1] = json!({"key":"level","id":"5557","level":9,"cost":12,"left":50,"now":true,"gap":0,"floor":50});
    b["plans"]["options"][2] =
        json!({"key":"roll","id":"4569","star":2,"max":4,"cost":8,"left":54});
    b["timing"]["max"] = json!(4);
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let t = make(&db, b.clone())?;
            assert!(t.has_plans());
            assert!(t
                .finish(r#"{"action":"level","reason":"不能直接切方案。"}"#)
                .await
                .is_err());
            let line = t
                .finish(r#"{"action":"level","plan":"level","reason":"升九级后再核实莫德凯撒。"}"#)
                .await?;
            assert!(line.starts_with("升到 9 级 · 约 12 金"));
            let line = t
                .finish(r#"{"action":"roll","amount":2,"reason":"原方案只找约里克。"}"#)
                .await?;
            assert!(line.starts_with("最多 D 2 次找约里克 · 58 金停"));
            b["plans"]["options"].as_array_mut().unwrap().reverse();
            let reversed = make(&db, b)?;
            let level = json!({"ids":["level"]});
            assert_eq!(
                t.plans.run(level.clone()).await?.as_json(),
                reversed.plans.run(level).await?.as_json()
            );
            Ok(())
        })
}

#[test]
fn pressure_rolls_require_comparable_damage_and_the_same_confirmed_pair() -> Result<()> {
    let (db, mut b) = round("pair");
    b["plans"]["options"][2] =
        json!({"key":"roll","id":"4569","star":2,"max":3,"cost":6,"left":52,"stabilize":true});
    b["timing"] = json!({"id":"4569","max":3,"keep":52,"level":false,"stabilize":true});
    b["history"] = json!([{"round":"4-1","level":8,"hp":65}]);
    assert!(make(&db, b.clone())?.plans_invalid());
    b["history"][0]["round"] = json!("5-1");
    assert!(make(&db, b.clone())?.has_plans());
    b["pieces"][1][2] = json!(2);
    assert!(make(&db, b)?.plans_invalid());
    Ok(())
}

#[test]
fn a_personal_next_stage_cannot_bypass_investment_or_deploy_early() -> Result<()> {
    let (db, mut b) = round("level");
    b["round"] = json!("2-5");
    b["level"] = json!(5);
    b["gold"] = json!(84);
    b["xp"] = json!([16, 20]);
    b["field_count"] = json!(5);
    b["pieces"] = json!([
        ["4558", false, 1],
        ["4569", false, 1],
        ["3566", false, 1],
        ["2557", false, 1],
        ["4560", false, 1],
        ["5557", true, 1]
    ]);
    b["units"] = json!(["4558", "4569", "3566", "2557", "4560", "5557"]);
    b["lineup"] = json!(["4558", "4569", "3566", "2557", "4560"]);
    b["lock"] = json!("imported");
    b["candidates"][0]["id"] = json!("imported");
    b["augments"] = json!(["30009"]);
    b["plans"] = json!({"chosen":"level","options":[{"key":"hold","cost":0,"left":84},
        {"key":"level","id":"5557","level":6,"cost":4,"left":80,"now":true,"gap":0,"floor":80}],
        "fill_formation":{"index":1,"level":6,"slots":[["5557",1,2,1,[]]]}});
    let t = make(&db, b.clone())?;
    assert!(t.has_plans());
    let rt = tokio::runtime::Builder::new_current_thread().build()?;
    let output = rt.block_on(t.plans.run(json!({})))?;
    let priced = output.as_json().unwrap();
    assert_eq!(priced["当前局势"]["投资"]["保留金币"], 80);
    assert_eq!(priced["方案"][1]["花后余额"], 80);
    assert!(rt
        .block_on(t.finish(r#"{"action":"deploy","reason":"升前就上场。"}"#))
        .is_err());
    let mut invalid = b.clone();
    invalid["plans"]["fill_formation"]["index"] = json!(2);
    assert!(!make(&db, invalid)?.has_plans());
    b["gold"] = json!(82);
    b["plans"]["options"][0]["left"] = json!(82);
    b["plans"]["options"][1]["left"] = json!(78);
    b["plans"]["options"][1]["floor"] = json!(78);
    assert!(!make(&db, b)?.has_plans());
    Ok(())
}

#[test]
fn stale_shortlist_stops_before_read_state_or_a_provider_request() -> Result<()> {
    let (db, mut b) = round("pair");
    b["seconds_left"] = json!(8);
    assert!(make(&db, b.clone())?.plans_invalid());
    let mut meter = agent::Meter::default();
    let c = Config {
        base: "http://127.0.0.1:0/v1/chat/completions".into(),
        model: "test".into(),
        ..Default::default()
    };
    assert!(agent::run(
        &c,
        PathBuf::new(),
        Arc::new(db.clone()),
        b.clone(),
        3,
        false,
        &mut meter
    )
    .is_err());
    assert_eq!(meter.used(), 0);
    assert!(meter.trace.names().is_empty());
    b.as_object_mut().unwrap().remove("plans");
    let plain = make(&db, b)?;
    assert!(!plain.plans_invalid() && !plain.has_plans());
    // Older snapshots without a shortlist still use their single local
    // action. A *positively* held level, however, cannot authorize XP spend.
    let (_, mut held) = round("level");
    held.as_object_mut().unwrap().remove("plans");
    let rt = tokio::runtime::Builder::new_current_thread().build()?;
    let level = r#"{"action":"level","reason":"核对莫德凯撒后升级。"}"#;
    assert!(rt.block_on(make(&db, held.clone())?.finish(level)).is_ok());
    held["level_held"] = json!(true);
    assert!(rt.block_on(make(&db, held)?.finish(level)).is_err());
    Ok(())
}

#[test]
fn stale_unknown_or_mixed_plan_signatures_never_grant_a_spend() -> Result<()> {
    let (db, b) = round("pair");
    let mut preview = b.clone();
    preview["plans"]["options"].as_array_mut().unwrap().pop();
    preview["plans"]["chosen"] = json!("hold");
    preview["timing"] = json!({"id":"","level":false,"max":0,"keep":0,"fill":"5557"});
    assert!(!make(&db, preview)?.has_plans());
    for (path, value) in [
        ("/seconds_left", json!(8)),
        ("/seconds_left", Value::Null),
        ("/hp", Value::Null),
        ("/shop_complete", json!(false)),
        ("/shop", json!(["4558"])),
        ("/shop", json!(["4569"])),
        ("/xp", json!([68, 76])),
        ("/pieces/8/2", Value::Null),
        ("/pieces/9/2", json!(2)),
        ("/bench_count", json!(3)),
        ("/plans/options/1/floor", json!(40)),
        ("/plans/options/2/star", json!(0)),
        ("/plans/options/2/left", json!(52)),
        ("/plans/options/2/id", json!("2550")),
        ("/plans/options/1/id", json!("4569")),
        ("/plans/options/2", json!({"key":"hold","cost":0,"left":58})),
        ("/timing/keep", json!(52)),
        ("/plans/chosen", json!("level")),
    ] {
        let mut stale = b.clone();
        *stale.pointer_mut(path).unwrap() = value;
        assert!(!make(&db, stale)?.has_plans(), "{path}");
    }
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for (key, value) in [
                ("investment_group", json!(true)),
                ("augments", json!(["30009"])),
                ("traits", json!({"五杀乐队":7})),
                ("level_held", json!(true)),
                ("choices", json!(["30009"])),
                ("deployment", json!(["5557", null])),
            ] {
                let mut stale = b.clone();
                stale[key] = value;
                let t = make(&db, stale)?;
                assert!(!t.has_plans() && !t.compare_before_deciding(), "{key}");
                assert!(t.plans.run(json!({})).await?.as_json().unwrap()["错误"].is_string());
                assert!(t
                    .finish(r#"{"action":"roll","amount":1,"plan":"roll","reason":"过期动作。"}"#)
                    .await
                    .is_err());
            }
            let mut plain = b;
            plain.as_object_mut().unwrap().remove("plans");
            let t = make(&db, plain)?;
            assert!(t
                .finish(r#"{"action":"roll","amount":1,"plan":"roll","reason":"伪造方案。"}"#)
                .await
                .is_err());
            Ok(())
        })
}
