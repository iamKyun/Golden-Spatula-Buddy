//! Only observed positions may be proposed. A validated decision publishes
//! zero or one marker, and no tool confirms a choice or changes ownership.
use super::*;

pub(super) const PICK: &str =
    r#"{"action":"augment","target":"飞升","reason":"前排够硬，后半段补伤害"}"#;
pub(super) const HOLD: &str = r#"{"action":"hold","reason":"留凯尔，等下一张补两星"}"#;
const BUY: &str = r#"{"action":"buy","target":"凯尔","reason":"本店补一张主力"}"#;

pub(super) fn offered() -> Value {
    let mut b = board();
    b["choices"] = json!(["2", "", "1"]);
    b["marks"] = json!([
        {"kind":"augment","id":"1","slot":3},
        {"kind":"augment","id":"2","slot":1},
        {"kind":"shop","id":"k"}
    ]);
    b
}

pub(super) fn waiting() -> Value {
    let mut b = board();
    b["units"] = json!(["s", "k"]);
    b["pieces"] = json!([["s", false, 2], ["k", true, 1]]);
    b["marks"] = json!([{"kind":"bench","id":"k"},{"kind":"shop","id":"k"}]);
    b["bench_count"] = json!(1);
    b
}

#[test]
fn equip_options_spend_one_observed_copy_per_recipient_in_order() -> Result<()> {
    let mut db = library();
    Arc::make_mut(&mut db)["items"] = json!([
        {"id":"2010","name":"青龙刀","synthesis1":"1001","synthesis2":"1002"},
        {"id":"1001","name":"大剑"},{"id":"1002","name":"眼泪"}
    ]);
    let mut b = board();
    b["units"] = json!(["k", "s"]);
    b["pieces"] = json!([["k", false, 1], ["s", false, 1]]);
    b["marks"] = json!([
        {"kind":"equip","id":"s","item":"2010"},
        {"kind":"equip","id":"k","item":"2010"}
    ]);
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for copies in 0..=2 {
                let mut items = vec!["1001", "1002"];
                items.extend(vec!["2010"; copies]);
                b["items"] = json!(items);
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), db.clone(), b.clone(), &trace)?;
                let facts = t.read.run(json!({})).await?;
                let options = data::list(&facts.as_json().unwrap()["棋盘"]["棋盘标记"]["可选"]);
                assert_eq!(options.len(), copies);
                if copies > 0 {
                    assert_eq!(options[0]["hero"], "斯维因");
                }
                let args = json!({"kind":"equip","hero":"凯尔","item":"青龙刀"});
                let call = t.mark.run(args).await?;
                assert_eq!(call.as_json().unwrap()["valid"], copies == 2);
                t.finish(HOLD).await?;
                assert_eq!(trace.take_mark().is_some(), copies == 2);
            }
            Ok(())
        })
}

#[test]
fn augment_tool_preserves_holes_and_links_only_the_validated_choice() -> Result<()> {
    let trace = tools::Trace::default();
    let b = offered();
    let t = tools::Tools::new(PathBuf::new(), library(), b.clone(), &trace)?;
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let facts = t.read.run(json!({})).await?;
            let current = &facts.as_json().unwrap()["棋盘"];
            assert_eq!(current["三选一"], json!([[1, "冲进舞池"], [3, "飞升"]]));
            let options = data::list(&current["棋盘标记"]["可选"]);
            assert_eq!(options.len(), 2);
            assert_eq!(
                options[0],
                json!({"kind":"augment","augment":"飞升","原位":3,"工具":"mark_augment"})
            );
            let action = t.finish(PICK).await?;
            assert!(action.starts_with("选第 3 项 · 飞升"));
            assert_eq!(json!(trace.take_mark()), b["marks"][0]);
            assert_eq!(json!(trace.take_review())["marker"], "linked");
            assert!(trace
                .names()
                .ends_with(&["validate_action", "mark_augment"]));

            assert_eq!(
                t.augment
                    .run(json!({"augment":"飞升"}))
                    .await?
                    .as_json()
                    .unwrap()["valid"],
                true
            );
            assert!(trace.take_mark().is_none());
            t.finish(PICK).await?;
            assert_eq!(json!(trace.take_mark()), b["marks"][0]);
            assert_eq!(json!(trace.take_review())["marker"], "model");

            t.augment.run(json!({"augment":"冲进舞池"})).await?;
            t.finish(PICK).await?;
            assert!(trace.take_mark().is_none());
            assert!(json!(trace.take_review())["marker"].is_null());
            Ok(())
        })
}

#[test]
fn malformed_or_conflicting_marks_never_trigger_a_fallback() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for args in [
                json!({"augment":"飞升","slot":3}),
                json!({"augment":"飞升","x":750}),
                json!({"hero":"飞升"}),
                json!({"augment":"飞"}),
                json!({"augment":1}),
                json!({"augment":"不在候选"}),
            ] {
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), library(), offered(), &trace)?;
                assert_eq!(
                    t.augment.run(args).await?.as_json().unwrap()["valid"],
                    false
                );
                t.finish(PICK).await?;
                assert!(trace.take_mark().is_none());
                assert_eq!(trace.names(), ["mark_augment", "validate_action"]);
            }
            let trace = tools::Trace::default();
            let t = tools::Tools::new(PathBuf::new(), library(), offered(), &trace)?;
            t.augment.run(json!({"augment":"冲进舞池"})).await?;
            let second = t.augment.run(json!({"augment":"飞升"})).await?;
            assert_eq!(second.as_json().unwrap()["valid"], false);
            t.finish(PICK).await?;
            assert!(trace.take_mark().is_none());
            assert_eq!(
                t.shop.run(json!({"hero":"凯尔"})).await?.as_json().unwrap()["valid"],
                false
            );
            t.finish(PICK).await?;
            assert!(trace.take_mark().is_none());
            t.augment.run(json!({"augment":"飞升"})).await?;
            assert!(t.finish(HOLD).await.is_err());
            assert!(trace.take_mark().is_none() && trace.take_review().is_none());
            Ok(())
        })
}

#[test]
fn augment_requires_unique_original_slot_and_the_exact_whitelisted_id() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for (key, value) in [
                ("marks", json!([])),
                ("marks", json!([{"kind":"augment","id":"1","slot":2}])),
                ("marks", json!([{"kind":"augment","id":"2","slot":3}])),
                ("marks", json!([{"kind":"augment","id":"1","slot":0}])),
                ("marks", json!([{"kind":"augment","id":"1","slot":4}])),
                ("choices", json!(["", "", "1"])),
                ("choices", json!(["0", "", "1"])),
                ("choices", json!(["2", "1", ""])),
                ("round", json!("")),
                ("swap", json!("B")),
            ] {
                let mut b = offered();
                b[key] = value;
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), library(), b.clone(), &trace)?;
                t.finish(PICK).await?;
                assert!(trace.take_mark().is_none(), "{b}");
                assert_eq!(trace.names(), ["validate_action"]);
            }
            for choices in [
                json!(["1", "2", "1"]),
                json!(["3", "", "1"]),
                json!(["2", "", "1", ""]),
                json!([]),
            ] {
                let mut b = offered();
                b["choices"] = choices;
                let mut db = library();
                Arc::make_mut(&mut db)["hex"]["3"] = json!("飞升");
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), db, b.clone(), &trace)?;
                assert_eq!(
                    t.augment
                        .run(json!({"augment":"飞升"}))
                        .await?
                        .as_json()
                        .unwrap()["valid"],
                    false
                );
                assert!(t.finish(PICK).await.is_err(), "{b}");
                assert!(trace.take_mark().is_none());
            }
            Ok(())
        })
}

#[test]
fn bench_requires_a_unique_observed_piece_and_never_links_a_plain_hold() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            let trace = tools::Trace::default();
            let b = waiting();
            let t = tools::Tools::new(PathBuf::new(), library(), b.clone(), &trace)?;
            t.finish(HOLD).await?;
            assert!(trace.take_mark().is_none());
            assert_eq!(trace.names(), ["validate_action"]);
            let proposal = json!({"hero":"凯尔"});
            assert_eq!(
                t.bench.run(proposal.clone()).await?.as_json().unwrap()["valid"],
                true
            );
            assert!(trace.take_mark().is_none());
            t.finish(HOLD).await?;
            assert_eq!(json!(trace.take_mark()), b["marks"][0]);
            assert_eq!(json!(trace.take_review())["marker"], "model");
            t.bench.run(proposal.clone()).await?;
            t.finish(BUY).await?;
            assert!(trace.take_mark().is_none());
            assert_eq!(trace.names().last(), Some(&"validate_action"));
            t.bench.run(proposal.clone()).await?;
            assert_eq!(
                t.shop.run(proposal).await?.as_json().unwrap()["valid"],
                false
            );
            t.finish(BUY).await?;
            assert!(trace.take_mark().is_none());
            Ok(())
        })
}

#[test]
fn bench_rejects_unknowns_conflicts_and_cards_from_the_shop() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .build()?
        .block_on(async {
            for (key, value) in [
                ("marks", json!([])),
                ("units", json!(["s"])),
                ("pieces", json!([["s", false, 1]])),
                ("pieces", json!([["k", false, 1]])),
                ("pieces", json!([["k", true, null]])),
                ("pieces", json!([["k", true, 4]])),
                ("pieces", json!([["k", true, 2], ["k", false, 1]])),
                ("pieces", json!([["k", true, 1], ["k", true, 1]])),
                ("bench_count", json!(0)),
                ("bench_count", json!(10)),
                ("candidates", json!([])),
                ("swap", json!("B")),
                ("lock", json!("B")),
                ("choices", json!(["2", "", "1"])),
                ("deployment", json!(["k", "s"])),
                (
                    "timing",
                    json!({"id":"k","keep":30,"level":false,"max":1,"pair_reserve":"k"}),
                ),
            ] {
                let mut b = waiting();
                b[key] = value;
                let trace = tools::Trace::default();
                let t = tools::Tools::new(PathBuf::new(), library(), b.clone(), &trace)?;
                assert_eq!(
                    t.bench
                        .run(json!({"hero":"凯尔"}))
                        .await?
                        .as_json()
                        .unwrap()["valid"],
                    false,
                    "{b}"
                );
                assert!(trace.take_mark().is_none());
            }
            let mut b = waiting();
            b["lock"] = json!("B");
            let mut db = library();
            Arc::make_mut(&mut db)["comps"][1]["steps"] = json!([{
                "peopleNum":7,"builds":[{"sampleCount":8,"heroes":[{"heroBaseId":"k"}]}]
            }]);
            for (key, value) in [
                ("protected_ids", json!(["k"])),
                ("transition", json!(["k"])),
            ] {
                let trace = tools::Trace::default();
                let mut input = b.clone();
                input[key] = value;
                let t = tools::Tools::new(PathBuf::new(), db.clone(), input, &trace)?;
                for invalid in [
                    json!({"hero":"凯尔","slot":3}),
                    json!({"hero":"凯尔","x":1}),
                    json!({"hero":"凯"}),
                ] {
                    assert_eq!(
                        t.bench.run(invalid).await?.as_json().unwrap()["valid"],
                        false
                    );
                }
                assert_eq!(
                    t.bench
                        .run(json!({"hero":"凯尔"}))
                        .await?
                        .as_json()
                        .unwrap()["valid"],
                    true
                );
                t.finish(HOLD).await?;
                assert_eq!(json!(trace.take_mark()), b["marks"][0]);
            }
            Ok(())
        })
}
