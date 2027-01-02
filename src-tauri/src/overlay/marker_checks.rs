//! Exercise the same request-bound path used by desktop dispatch, including
//! compositor visibility. No game process, audio or provider is needed.
use super::*;
use crate::reader::{pieces::Piece, Frame};
use serde_json::json;
fn pieces() -> Frame {
    let unit = |id: &str, slot, x, y| Piece {
        name: Some(id.into()),
        slot,
        x,
        y,
        star: 1,
        confidence: 98,
        preview: String::new(),
        feature: vec![],
        recovered: false,
        contour_only: false,
        overlap: false,
    };
    let mut frame = Frame {
        matched: true,
        round: Some("4-2".into()),
        units: vec!["4558".into(), "4568".into()],
        pieces: vec![
            unit("4558", None, 453, 382),
            unit("4568", Some(2), 378, 645),
        ],
        items: vec!["2046".into()],
        ..Default::default()
    };
    frame.economy.level = Some(2);
    frame.economy.timer = Some(20);
    frame
}
fn database() -> Value {
    json!({"set":19,"heroes":[{"id":"4558","name":"凯尔","price":4},{"id":"4568","name":"永恩","price":4}],
        "items":[{"id":"2046","name":"巨人捕手"}],"hex":{"30186":"1个霸符，2个霸符","30665":"甜点","30655":"棱彩命运+","30811":"1个霸符，2个霸符"}})
}
fn choices() -> Frame {
    Frame {
        matched: true,
        round: Some("4-2".into()),
        choices: vec!["30665".into(), String::new(), "30186".into()],
        choice_centers: Some([277, 500, 723]),
        ..Default::default()
    }
}
fn scene(frame: &Frame) -> (Hub, u64) {
    let hub = Hub::default();
    hub.configure(&json!({"enabled":true}));
    let serial = hub.publish((1, 2), (2560, 1440), frame.strip.clone(), false, 2500);
    let serial = hub.prime(serial, frame, None);
    (hub, serial)
}
fn decision(serial: u64, kind: &str) -> (Value, Value) {
    let mut p = json!({"serial":serial,"markRequest":42,"fieldMarks":true,"manual":false,
        "season":19,"round":"4-2","title":"本局阵容","heading":"4-2 · 备战","ai":"先留钱，不刷新","markName":"凯尔"});
    let (tool, action, mark) = match kind {
        "augment" => {
            p["ai"] = json!("选第 3 项 · 1个霸符，2个霸符");
            (
                "mark_augment",
                "augment",
                json!({"kind":"augment","id":"30186","slot":3}),
            )
        }
        "bench" => {
            p["markName"] = json!("永恩");
            ("mark_bench", "hold", json!({"kind":"bench","id":"4568"}))
        }
        "position" => (
            "mark_board",
            "hold",
            json!({"kind":"position","id":"4558","row":4,"col":6}),
        ),
        "equip" => {
            p["hud"] = json!({"gear":[{"to":"4558","mode":"give","item":"2046"}]});
            (
                "mark_board",
                "hold",
                json!({"kind":"equip","id":"4558","item":"2046"}),
            )
        }
        "deploy" | "swap" => {
            let off = if kind == "deploy" { "" } else { "4558" };
            p["markName"] = json!("永恩");
            p["ai"] = if off.is_empty() {
                json!("有空位上永恩")
            } else {
                json!("下凯尔，上永恩")
            };
            p["hud"] = json!({"change":{"add":"4568","off":off,"slot":3}});
            if off.is_empty() {
                p["deployCell"] = json!({"id":"4568","slot":3,"star":1,"row":2,"col":5});
            }
            (
                "mark_board",
                "deploy",
                json!({"kind":"deploy","id":"4568","off":off}),
            )
        }
        "shop" => {
            p["ai"] = json!("拿下凯尔 · 4 金");
            p["targets"] =
                json!([{"id":"4558","name":"凯尔","price":4,"priority":true,"recruit":true}]);
            p["shopHero"] = json!("4558");
            ("mark_shop", "buy", json!({"kind":"shop","id":"4558"}))
        }
        _ => unreachable!(),
    };
    p["mark"] = mark.clone();
    let data = json!({"request":42,"tools":[tool,"validate_action"],"review":{"action":action,"marker":"model"},"mark":mark});
    (p, data)
}
fn current(h: &Hub) -> View {
    h.state.lock().unwrap().view.clone()
}
fn checked(h: &Hub, serial: u64, kind: &str) -> View {
    let (p, data) = decision(serial, kind);
    h.accept_review(serial, 42, &data);
    h.receive_targets(&p, &database());
    let v = current(h);
    assert_eq!(
        markers::receipt(&v, serial),
        Some(json!({"serial":serial,"request":42,"mark":p["mark"]})),
        "{kind} {:?}",
        v.plan
    );
    v
}

#[test]
fn markers_bind_the_rig_request_to_its_live_board() {
    let mut f = pieces();
    let (h, s) = scene(&f);
    let (mut p, data) = decision(s, "bench");
    let reject = |p: &Value| {
        h.receive_targets(p, &database());
        let v = current(&h);
        assert!(v.plan.board_mark.is_none() && markers::receipt(&v, s).is_none());
    };
    reject(&p);
    for (key, wrong) in [
        ("tools", json!(["mark_board"])),
        ("review", json!({"action":"buy","marker":"model"})),
        ("review", json!({"action":"hold"})),
        ("request", json!(1)),
        ("test", json!(true)),
        ("error", json!("stale")),
    ] {
        let mut d = data.clone();
        d[key] = wrong;
        h.accept_review(s, 42, &d);
        reject(&p);
    }
    h.accept_review(s, 42, &data);
    for (key, wrong) in [
        ("markRequest", json!(1)),
        ("manual", json!(true)),
        ("fieldMarks", json!(false)),
        ("rolling", json!(true)),
        ("markName", json!("凯尔")),
        ("season", json!(18)),
        ("ai", json!("")),
        ("mark", json!({"kind":"bench","id":"4568","slot":1})),
        (
            "mark",
            json!({"kind":"position","id":"4558","row":1,"col":4}),
        ),
        ("hints", json!([{"x":378,"y":754,"label":"可卖"}])),
    ] {
        let mut q = p.clone();
        q[key] = wrong;
        reject(&q);
    }
    let v = checked(&h, s, "bench");
    assert_eq!(v.plan.hints[0].label, "留 3");
    assert_eq!(v.plan.hints[0].x, 378);
    f.pieces[1].slot = Some(3);
    let changed = h.prime(s, &f, None);
    assert_ne!(s, changed);
    reject(&p);
    p["serial"] = json!(changed);
    h.accept_review(s, 42, &data);
    reject(&p);
    f.pieces[1].star = 0;
    let next = h.prime(changed, &f, None);
    h.accept_review(next, 42, &data);
    p["serial"] = json!(next);
    reject(&p);
}

#[test]
fn overlapping_bench_bars_revoke_markers_and_restore_on_the_next_clean_board() {
    for kind in ["bench", "deploy", "swap"] {
        let mut f = pieces();
        if kind == "swap" {
            f.economy.level = Some(1);
        }
        let (h, s) = scene(&f);
        checked(&h, s, kind);
        // Even a stale identity and star cannot authorize a mark here.
        f.pieces[1].overlap = true;
        let blocked = h.prime(s, &f, None);
        assert_ne!(blocked, s);
        assert_eq!(tactics::Board::read(&f).bench[0].0, "");
        assert!(current(&h).plan.board_mark.is_none());
        let (plan, review) = decision(blocked, kind);
        h.accept_review(blocked, 42, &review);
        h.receive_targets(&plan, &database());
        assert!(markers::receipt(&current(&h), blocked).is_none());
        f.pieces[1].overlap = false;
        let clean = h.prime(blocked, &f, None);
        assert_ne!(clean, blocked);
        checked(&h, clean, kind);
    }
}

#[test]
fn augment_preserves_a_missing_middle_slot_and_expires_on_refresh() {
    let mut f = choices();
    let (h, s) = scene(&f);
    let v = checked(&h, s, "augment");
    assert_eq!(v.plan.hints.len(), 1);
    assert_eq!((v.plan.hints[0].x, v.plan.hints[0].y), (723, 295));
    f.choices.swap(0, 2);
    let next = h.prime(s, &f, None);
    assert_ne!(next, s);
    assert!(current(&h).plan.board_mark.is_none());
    h.receive_targets(&decision(s, "augment").0, &database());
    assert!(markers::receipt(&current(&h), next).is_none());
    for i in 0..7 {
        let mut f = choices();
        match i {
            0 => f.choices[1] = "30811".into(), // 同名
            1 => f.choices[0] = String::new(),
            2 => f.choice_centers = None,
            3 => f.draft = true,
            4 => f.combat = true,
            5 => f.economy.timer = Some(1),
            _ => f.choices.swap(1, 2),
        }
        let (h, s) = scene(&f);
        let (p, data) = decision(s, "augment");
        h.accept_review(s, 42, &data);
        h.receive_targets(&p, &database());
        assert!(current(&h).plan.board_mark.is_none(), "case {i}");
    }
}

#[test]
fn approved_hold_can_describe_its_savings_and_bind_a_real_marker() {
    let mut f = pieces();
    let (h, s) = scene(&f);
    for kind in ["position", "equip", "bench"] {
        let (mut p, data) = decision(s, kind);
        h.accept_review(s, 42, &data);
        p["ai"] = json!("投资++ · 存到 80 金");
        h.receive_targets(&p, &database());
        let v = current(&h);
        assert_eq!(markers::receipt(&v, s).unwrap()["mark"], p["mark"]);
        assert_eq!(
            v.plan.mark_line,
            match kind {
                "position" => "凯尔移到 4 排 6 列",
                "equip" => "巨人捕手给凯尔",
                _ => "备战席 3 · 留永恩",
            }
        );
        assert_eq!(
            markers::endpoints(&v.plan.hints).is_some(),
            kind == "position"
        );
    }
    f.replay = true;
    h.prime(s, &f, None);
    assert!(markers::receipt(&current(&h), s).is_none());
}

#[test]
fn equip_marks_and_cues_require_the_recipients_own_copy() {
    for copies in 0..=2 {
        let mut f = pieces();
        f.pieces[1].slot = None;
        f.pieces[1].y = 450;
        f.items = vec!["1001".into(), "1002".into()];
        f.items.extend(vec!["2046".to_owned(); copies]);
        let (h, s) = scene(&f);
        h.configure(&json!({"enabled":true,"cueSounds":true}));
        let (mut p, data) = decision(s, "equip");
        p["hud"]["gear"] = json!([
            {"to":"4568","mode":"loan","item":"2046"},
            {"to":"4558","mode":"give","item":"2046"}
        ]);
        h.accept_review(s, 42, &data);
        h.receive_targets(&p, &database());
        let v = current(&h);
        assert_eq!(v.plan.tactics.gear.len(), copies);
        if copies > 0 {
            assert_eq!(v.plan.tactics.gear[0].to, "4568");
        }
        let cue = h
            .state
            .lock()
            .unwrap()
            .take_cue(s, &v, true, Instant::now());
        if copies == 2 {
            assert_eq!(v.plan.mark_line, "巨人捕手给凯尔");
            assert_eq!(markers::receipt(&v, s).unwrap()["mark"], p["mark"]);
            assert_eq!(cue, Some(crate::sound::Cue::Equip));
        } else {
            assert!(v.plan.mark_line.is_empty() && v.plan.hints.is_empty());
            assert!(v.plan.board_mark.is_none() && markers::receipt(&v, s).is_none());
            assert_eq!(cue, None);
        }
    }
}

#[test]
fn verified_empty_hex_and_swap_have_two_distinct_endpoints() {
    let mut f = pieces();
    let (h, s) = scene(&f);
    let v = checked(&h, s, "deploy");
    let (a, b) = markers::endpoints(&v.plan.hints).unwrap();
    assert_eq!((a.label.as_str(), b.label.as_str()), ("上场 3", "补位"));
    let (mut p, _) = decision(s, "deploy");
    p["deployCell"]["col"] = json!(3);
    h.receive_targets(&p, &database());
    let v = current(&h);
    assert_eq!(v.plan.hints.len(), 1);
    assert!(markers::endpoints(&v.plan.hints).is_none());
    f.economy.level = Some(1);
    let next = h.prime(s, &f, None);
    let v = checked(&h, next, "swap");
    let (a, b) = markers::endpoints(&v.plan.hints).unwrap();
    assert_eq!((a.label.as_str(), b.label.as_str()), ("上场 3", "换下"));
}

fn shop() -> Frame {
    let mut f = pieces();
    f.strip.gold = Some(31);
    f.economy.gold = f.strip.gold;
    f.strip.ids[2] = Some("4558".into());
    f.strip.pc = true;
    f
}

#[test]
fn disabling_the_field_removes_existing_shop_pixels_without_hiding_the_coach() -> anyhow::Result<()>
{
    let f = shop();
    let (h, s) = scene(&f);
    let v = checked(&h, s, "shop");
    assert_eq!(marks(&v).len(), 1);
    let mut windows = Windows::default();
    let pos = POINT {
        x: -30000,
        y: -30000,
    };
    windows.at(&v, pos, 2560, 1440)?;
    assert!(windows.mark_visible(&v));
    let (mut p, _) = decision(s, "shop");
    p["fieldMarks"] = json!(false);
    p["hints"] = json!([{"x":500,"y":500,"label":"上场"}]);
    h.receive_targets(&p, &database());
    let no_marks = current(&h);
    assert!(marks(&no_marks).is_empty() && no_marks.plan.hints.is_empty());
    assert!(markers::receipt(&no_marks, s).is_none());
    windows.at(&no_marks, pos, 2560, 1440)?;
    assert!(!unsafe { IsWindowVisible(windows.shop.hwnd) }.as_bool());
    assert!(windows.anchor.is_some());
    // Toggle without changing either the shop or target list.
    p["mark"] = Value::Null;
    p["hints"] = Value::Null;
    p["fieldMarks"] = json!(true);
    h.receive_targets(&p, &database());
    let local = current(&h);
    assert_eq!(marks(&local).len(), 1);
    assert!(!marks(&local)[0].selected);
    windows.at(&local, pos, 2560, 1440)?;
    assert!(unsafe { IsWindowVisible(windows.shop.hwnd) }.as_bool());
    assert!(markers::receipt(&local, s).is_none());
    p["fieldMarks"] = json!(false);
    h.receive_targets(&p, &database());
    windows.at(&current(&h), pos, 2560, 1440)?;
    assert!(!unsafe { IsWindowVisible(windows.shop.hwnd) }.as_bool());
    Ok(())
}

fn example(kind: &str) -> View {
    let mut f = match kind {
        "shop" => shop(),
        "augment" => choices(),
        _ => pieces(),
    };
    if kind == "swap" {
        f.economy.level = Some(1);
    }
    let (h, s) = scene(&f);
    checked(&h, s, kind)
}

const EXAMPLES: [&str; 7] = [
    "shop", "position", "bench", "deploy", "swap", "equip", "augment",
];

#[test]
fn each_checked_overlay_draws_only_on_its_own_surface() -> anyhow::Result<()> {
    let mut windows = Windows::default();
    let pos = POINT {
        x: -30000,
        y: -30000,
    };
    for kind in EXAMPLES {
        let mut v = example(kind);
        assert!(!windows.mark_visible(&v));
        for (w, h) in [(1280, 720), (2560, 1440), (3840, 2160)] {
            v.width = w as usize;
            v.height = h as usize;
            windows.at(&v, pos, w, h)?;
            assert!(windows.mark_visible(&v), "{kind} {w}");
            let layer = if kind == "shop" {
                &windows.shop
            } else {
                &windows.field
            };
            let image = layer.pixels.as_ref().unwrap();
            assert!(image.pixels().any(|p| p[3] > 180));
            assert!(image.pixels().any(|p| p[3] == 0));
            assert_eq!(markers::receipt(&v, 1).unwrap()["request"], 42);
        }
        v.combat = true;
        windows.at(&v, pos, 3840, 2160)?;
        assert!(!windows.mark_visible(&v));
        assert!(markers::receipt(&v, 1).is_none());
    }
    Ok(())
}

#[test]
#[ignore = "导出原生透明窗供离线检查"]
fn preview_mark_tools() -> anyhow::Result<()> {
    use image::{imageops::overlay, RgbaImage};
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work/temp/field-tools");
    std::fs::create_dir_all(&out)?;
    let icons = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work/sync-test/img");
    let mut windows = Windows::with_icons(icons);
    let pos = POINT {
        x: -30000,
        y: -30000,
    };
    for kind in EXAMPLES {
        let v = if kind == "augment" {
            let mut f = choices();
            f.choice_centers = Some([237, 500, 763]);
            let (h, s) = scene(&f);
            checked(&h, s, kind)
        } else {
            example(kind)
        };
        windows.at(&v, pos, 2560, 1440)?;
        let layer = if kind == "shop" {
            &windows.shop
        } else {
            &windows.field
        };
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(layer.hwnd, &mut rect)?;
        }
        let mut canvas = RgbaImage::new(2560, 1440);
        let crop = layer.pixels.as_ref().unwrap();
        overlay(
            &mut canvas,
            crop,
            (rect.left - pos.x).into(),
            (rect.top - pos.y).into(),
        );
        canvas.save(out.join(format!("{kind}.png")))?;
        crop.save(out.join(format!("{kind}-crop.png")))?;
        windows
            .top
            .pixels
            .as_ref()
            .unwrap()
            .save(out.join(format!("{kind}-coach.png")))?;
    }
    Ok(())
}
