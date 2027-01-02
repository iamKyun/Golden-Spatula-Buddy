use super::*;
#[test]
#[ignore = "requires tools/game-2k.cjs and Windows Chinese OCR"]
fn season_boundary() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut r = Reader::new(&db, &dir.join("img"))?;
    let current = image::open("../.work/full-sim.png")?.to_rgba8();
    let other = image::open("../.work/full-s16.png")?.to_rgba8();
    assert!(r.scan(px(&current), true)?.matched);
    for force in [false, false, true] {
        let f = r.scan(px(&other), force)?;
        assert_eq!(f.season_mismatch, Some(16));
        assert!(!f.matched && f.shop.is_empty() && f.pieces.is_empty() && f.units.is_empty());
        assert_eq!(serde_json::to_value(&f)?["seasonMismatch"], 16);
    }
    let cards = image::open("../.work/full-cards.png")?.to_rgba8();
    let mut blank = cards;
    for (x, _, p) in blank.enumerate_pixels_mut() {
        if x < 540 {
            *p = image::Rgba([29, 54, 81, 255])
        }
    }
    let f = r.scan(px(&blank), true)?;
    assert!(f.choices.is_empty() && !f.matched && f.season_mismatch == Some(16));
    let f = r.scan(px(&current), false)?;
    assert!(f.matched && f.season_mismatch.is_none() && f.shop.len() == 5);
    Ok(())
}
#[test]
#[ignore = "requires the external public game fixtures"]
fn scenes() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut r = Reader::new(&db, &dir.join("img"))?;
    for name in [
        "board_ingame",
        "reward_balls",
        "bench_forge",
        "augment_choose",
        "sim",
        "sim2",
    ] {
        let file = format!("../.work/full-{name}.png");
        let img = image::open(file)?.to_rgba8();
        let t = Instant::now();
        let n = r.calls;
        let frame = r.scan(px(&img), true)?;
        assert!(frame.missions.is_empty(), "false mission in {name}");
        let e = &frame.economy;
        match name {
            "board_ingame" => {
                assert_eq!(
                    (e.gold, e.hp, e.level, e.xp),
                    (Some(103), Some(59), Some(5), Some([10, 18]))
                );
                assert_eq!(frame.pieces.iter().filter(|p| p.slot.is_none()).count(), 5);
                assert_eq!(
                    frame
                        .pieces
                        .iter()
                        .filter_map(|p| p.slot)
                        .collect::<Vec<_>>(),
                    vec![0, 3, 4]
                );
            }
            "bench_forge" => assert_eq!(
                (e.gold, e.hp, e.level, e.xp),
                (Some(33), Some(75), Some(6), Some([20, 36]))
            ),
            "reward_balls" => assert_eq!(
                (e.gold, e.hp, e.level, e.xp),
                (Some(41), Some(83), Some(4), Some([8, 10]))
            ),
            "augment_choose" => assert_eq!(frame.choices, ["30655", "30665", "30186"]),
            _ => {
                assert!(frame.matched && frame.pc);
                assert_eq!(
                    (e.gold, e.hp, e.level, e.xp, e.timer),
                    (Some(52), Some(73), Some(7), Some([24, 48]), Some(19))
                );
                assert_eq!(frame.pieces.len(), 3);
                assert_eq!(frame.traits["五杀乐队"], 5);
                assert_eq!(frame.shop.len(), 5);
                assert_eq!(frame.items, ["1003"]);
            }
        }
        let mut f = serde_json::to_value(&frame)?;
        for p in f["pieces"].as_array_mut().unwrap() {
            for k in ["feature", "preview"] {
                p.as_object_mut().unwrap().remove(k);
            }
        }
        println!(
            "{name} {:.1}ms n={} {f}",
            t.elapsed().as_secs_f64() * 1000.,
            r.calls - n
        );
        if name == "sim" {
            let start = Instant::now();
            let cards = r.shop_frame(&px(&img), true)?;
            println!(
                "2k shop changed {:.3}ms {:?}",
                start.elapsed().as_secs_f64() * 1000.,
                cards
            );
            assert_eq!(cards.names(), ["4569", "4558", "2557", "2550", "3552"]);
            assert_eq!(cards.gold, Some(52));
            let n = r.calls;
            let start = Instant::now();
            for _ in 0..100 {
                assert_eq!(r.shop_frame(&px(&img), true)?, cards);
            }
            println!(
                "2k shop unchanged avg {:.3}ms OCR calls {}",
                start.elapsed().as_secs_f64() * 10.,
                r.calls - n
            );
            assert_eq!(n, r.calls);
            // Refresh into previously seen labels, including a duplicate.
            let mut rolled = img.clone();
            for (i, j) in [1, 1, 4, 2, 0].into_iter().enumerate() {
                let band = image::imageops::crop_imm(&img, 748 + j * 271, 1374, 226, 61);
                image::imageops::replace(&mut rolled, &*band, 748 + i as i64 * 271, 1374);
            }
            let start = Instant::now();
            let refresh = r.shop_frame(&px(&rolled), true)?;
            println!(
                "2k repeated names after roll {:.3}ms OCR calls {}",
                start.elapsed().as_secs_f64() * 1000.,
                r.calls - n
            );
            assert_eq!(
                refresh.ids,
                ["4558", "4558", "3552", "2557", "4569"].map(|id| Some(id.into()))
            );
            assert_eq!(n, r.calls);
            for width in [1920, 1280] {
                let small = image::imageops::resize(
                    &img,
                    width,
                    width * 9 / 16,
                    image::imageops::FilterType::Triangle,
                );
                let strip = r.shop_frame(&px(&small), true)?;
                assert_eq!(strip.ids, cards.ids, "shop at {width}");
            }
            let sandbox = tempfile::tempdir()?;
            let root = sandbox.path();
            let testdir = root.join("data");
            std::fs::create_dir_all(root.join("models"))?;
            std::fs::create_dir_all(&testdir)?;
            std::fs::copy(
                "../models/mobilenet.onnx",
                root.join("models/mobilenet.onnx"),
            )?;
            let p = &frame.pieces[0];
            crate::appearance::learn(&testdir, &db, None)?;
            let mut transient = crate::appearance::Index::open(&db, &testdir.join("img"));
            let mut named = vec![p.clone()];
            named[0].name = Some("4558".into());
            named[0].confidence = 98;
            transient.observe_labels(&mut named);
            assert!(transient.entries.is_empty());
            transient.observe_labels(&mut named);
            assert_eq!(transient.entries.len(), 1);
            let mut no_name = vec![p.clone()];
            no_name[0].name = None;
            transient.classify(&mut no_name);
            assert_eq!(no_name[0].name.as_deref(), Some("4558"));
            transient.clear_transient();
            assert!(transient.entries.is_empty());
            let msg = serde_json::json!({"id":"4558","set":db["set"],"preview":p.preview,"feature":p.feature});
            crate::appearance::learn(&testdir, &db, Some(&msg))?;
            let mut idx = crate::appearance::Index::open(&db, &testdir.join("img"));
            let mut other = frame.pieces.clone();
            // Perturb every feature so the fast path cannot succeed.
            for c in &mut other[0].feature {
                *c = c.saturating_add(12);
            }
            idx.classify(&mut other);
            assert_eq!(idx.status(), "MobileNetV3");
            assert_eq!(other[0].name.as_deref(), Some("4558"));
            assert_eq!(other[2].name, None);
            let rows = std::fs::read_to_string(root.join("profile/bodies-19.json"))?;
            assert!(!rows.contains("preview") && !rows.contains(&p.preview));
            crate::appearance::learn(&testdir, &db, None)?;
            let alt = image::open("../.work/full-sim2.png")?.to_rgba8();
            let before = r.calls;
            let start = Instant::now();
            for i in 0..20 {
                r.scan(px(if i % 2 == 0 { &alt } else { &img }), false)?;
            }
            println!(
                "2k moving pieces avg {:.3}ms OCR calls {}",
                start.elapsed().as_secs_f64() * 50.,
                r.calls - before
            );
            assert_eq!(r.calls, before);
            let after = image::open("../.work/full-sim3.png")?.to_rgba8();
            let probe = r.shop_frame(&px(&after), true)?;
            assert_eq!(
                (probe.ids[1].clone(), probe.gold, probe.names().len()),
                (None, Some(48), 4)
            );
            // A debit plus one occupied slot is ambiguous without direct
            // identities. A same-star swap could have displaced a unit.
            let unknown = r.scan(px(&after), false)?;
            assert_eq!(unknown.shop.len(), 4);
            assert_eq!(unknown.economy.gold, Some(48));
            assert!(unknown.events.is_empty() && unknown.inferred == 0);
            assert!(unknown
                .pieces
                .iter()
                .any(|p| p.slot == Some(1) && p.name.is_none()));

            // Read the same pair with a known starting board in an isolated
            // profile. The newly purchased appearance is absent.
            assert_eq!(frame.pieces.len(), 3);
            for (piece, id) in frame.pieces.iter().zip(["4569", "2557", "2550"]) {
                let msg = serde_json::json!({
                    "id":id, "set":db["set"], "preview":piece.preview, "feature":piece.feature
                });
                crate::appearance::learn(&testdir, &db, Some(&msg))?;
            }
            let mut known = Reader::new(&db, &testdir.join("img"))?;
            let start = known.scan(px(&img), true)?;
            assert!(start
                .pieces
                .iter()
                .all(|p| p.name.is_some() && p.confidence >= 82));
            assert_eq!(start.learned, 3);
            let bought = known.scan(px(&after), false)?;
            assert_eq!(bought.shop.len(), 4);
            assert_eq!(serde_json::to_value(&bought.events)?[0]["kind"], "buy");
            assert!(known.scan(px(&after), false)?.events.is_empty());
            assert_eq!(bought.economy.gold, Some(48));
            assert!(bought
                .pieces
                .iter()
                .any(|p| p.slot == Some(1) && p.name.as_deref() == Some("4558")));
            assert!(bought.units.iter().any(|id| id == "4558"));
            assert_eq!((bought.learned, bought.inferred), (3, 1));
            let cards = image::open("../.work/full-cards.png")?.to_rgba8();
            let choice = r.scan(px(&cards), false)?;
            assert_eq!(choice.choices, ["2021", "3093", "20834"]);
            let resumed = r.scan(px(&img), false)?;
            assert!(resumed.choices.is_empty() && resumed.shop.len() == 5);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires tools/task-fixtures.ps1 and Windows Chinese OCR"]
fn mission_panels() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    let mut frames = Vec::new();
    for name in ["right", "left", "center", "noise", "small"] {
        let img = image::open(format!("../.work/task-{name}.png"))?.to_rgba8();
        let f = reader.scan(px(&img), true)?;
        println!("{name} tasks={:?} units={:?}", f.missions, f.units);
        assert!(f.matched);
        let calls = reader.calls;
        let same = reader.scan(px(&img), false)?;
        assert_eq!(calls, reader.calls, "unchanged panel should not re-run OCR");
        assert_eq!(f.missions, same.missions);
        frames.push(f);
    }
    let row = |i: usize, id: &str| frames[i].missions.iter().find(|m| m.id == id).unwrap();
    assert_eq!(row(0, "4558").current, Some(3));
    assert_eq!(row(0, "7553").current, Some(12));
    assert_eq!(row(0, "7554").current, Some(728));
    assert!(row(1, "4558").done);
    assert_eq!(row(1, "4557").current, Some(2));
    assert_eq!(row(1, "5560").current, Some(78));
    assert!(!row(2, "4558").done);
    assert_eq!(row(2, "4558").current, Some(4));
    assert!(row(2, "7553").done);
    assert!(!frames[2]
        .units
        .iter()
        .any(|id| id == "7553" || id == "7554"));
    assert!(frames[3].missions.is_empty());
    assert_eq!(row(4, "4558").current, Some(3));
    assert_eq!(row(4, "7553").current, Some(8));
    let read = |name: &str| image::open(format!("../.work/{name}.png")).map(|im| im.to_rgba8());
    let covered = read("task-covered")?;
    let mask = reader.scan(px(&covered), true)?;
    assert!(mask.missions.is_empty());
    assert!(!mask
        .units
        .iter()
        .any(|id| matches!(id.as_str(), "4558" | "7553" | "7554")));
    let right = read("task-right")?;
    let next = read("task-changed")?;
    let board = read("full-sim")?;
    assert!(reader.scan(px(&board), true)?.missions.is_empty());
    let first = reader.scan(px(&right), false)?;
    assert!(first
        .missions
        .iter()
        .any(|m| m.id == "4558" && m.current == Some(3)));
    let updated = reader.scan(px(&next), false)?;
    assert!(updated
        .missions
        .iter()
        .any(|m| m.id == "4558" && m.current == Some(4) && !m.done));
    assert!(updated
        .missions
        .iter()
        .any(|m| m.id == "7553" && m.current == Some(13)));
    assert!(reader.scan(px(&board), false)?.missions.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires the synthetic scene markers and Windows Chinese OCR"]
fn scene_markers() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    for name in ["scout", "draft", "placement", "augment"] {
        let img = image::open(format!("../.work/task-{name}.png"))?.to_rgba8();
        let f = reader.scan(px(&img), true)?;
        println!(
            "cue {name} scout={} draft={} finished={} place={:?} picked={:?}",
            f.scout, f.draft, f.finished, f.place, f.picked
        );
        assert_eq!(f.scout, name == "scout");
        assert_eq!(f.draft, name == "draft");
        assert_eq!(f.finished, name == "placement");
        if f.finished {
            assert_eq!(f.place, Some(3));
        }
        if name == "augment" {
            assert_eq!(f.picked, ["2021"]);
        }
        let own = image::open("../.work/full-sim.png")?.to_rgba8();
        let clear = reader.scan(px(&own), false)?;
        assert!(
            clear.matched
                && !clear.scout
                && !clear.draft
                && !clear.finished
                && clear.picked.is_empty()
        );
    }
    Ok(())
}
