use super::*;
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
            let root = Path::new("../.work/vision-test");
            let testdir = root.join("data");
            std::fs::create_dir_all(root.join("models"))?;
            std::fs::create_dir_all(&testdir)?;
            std::fs::copy(
                "../models/mobilenet.onnx",
                root.join("models/mobilenet.onnx"),
            )?;
            let p = &frame.pieces[0];
            crate::appearance::learn(&testdir, &db, None)?;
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
            let bought = r.scan(px(&after), false)?;
            assert_eq!(bought.shop.len(), 4);
            assert_eq!(bought.economy.gold, Some(48));
            assert!(bought
                .pieces
                .iter()
                .any(|p| p.slot == Some(1) && p.name.as_deref() == Some("4558")));
            assert!(bought.units.iter().any(|id| id == "4558"));
            assert_eq!((bought.learned, bought.inferred), (0, 1));
            let cards = image::open("../.work/full-cards.png")?.to_rgba8();
            let choice = r.scan(px(&cards), false)?;
            assert_eq!(choice.choices, ["2021", "3093", "20834"]);
            let resumed = r.scan(px(&img), false)?;
            assert!(resumed.choices.is_empty() && resumed.shop.len() == 5);
        }
    }
    Ok(())
}
