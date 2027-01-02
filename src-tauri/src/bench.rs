use super::{capture::Pixels, reader::Reader};
use std::{path::Path, time::Instant};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
#[path = "bench_more.rs"]
mod more;
mod resolutions;

#[test]
#[ignore = "requires native PC and replay fixtures, S19 models, and Chinese OCR"]
fn pc_resolutions() -> anyhow::Result<()> {
    resolutions::run()
}

fn px(im: &image::RgbaImage) -> Pixels<'_> {
    Pixels {
        data: im.as_raw(),
        width: im.width() as usize,
        height: im.height() as usize,
        stride: im.width() as usize * 4,
        bgra: false,
    }
}

// Two readers, identical pixels and alternating execution order. Keep the
// sessions warm but discard exact identity matches before each forced read.
// Times cover the whole reader, not file decoding, game capture or rendering.
#[test]
#[ignore = "requires an identity trial, local 2K fixtures and Windows Chinese OCR"]
fn compare_board_latency() -> anyhow::Result<()> {
    use anyhow::{ensure, Context};
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let root = Path::new("../.work");
    ensure!(!root.join("profile").try_exists()?);
    ensure!(std::env::var_os("BUDDY_IDENTITY_TRIAL").is_some());
    let dir = root.join("sync-test");
    let db = crate::data::load(&dir).context("missing S19 library")?;
    let icons = dir.join("img");
    let mut readers = [Reader::new(&db, &icons)?, Reader::new(&db, &icons)?];
    readers[0].verify_replay_baseline()?;
    readers[1].select_replay_identity()?;
    let fixtures = [
        "pc-reference-1",
        "pc-reference-2",
        "pc-reference-3",
        "pc_replay/s22-after",
        "pc_replay/s26",
        "pc_replay/s27",
        "pc_replay/s35",
        "pc_replay/s36",
    ];
    let images = fixtures
        .iter()
        .map(|name| image::open(root.join(format!("{name}.png"))).map(|im| im.to_rgba8()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut timings = [Vec::new(), Vec::new()];
    let mut sums = [0; 2];
    for pass in 0..=10 {
        for (index, img) in images.iter().enumerate() {
            let mut pair = Vec::new();
            for step in 0..2 {
                let k = (pass + index + step) % 2;
                let reader = &mut readers[k];
                reader.clear_replay_previews()?;
                let start = Instant::now();
                let frame = reader.scan(px(img), true)?;
                let micros = start.elapsed().as_micros();
                ensure!(frame.matched && !frame.scout && !frame.combat);
                ensure!(frame.replay == fixtures[index].starts_with("pc_replay/"));
                if pass != 0 {
                    timings[k].push(micros);
                    sums[k] += frame.pieces.iter().filter(|p| p.confidence == 86).count();
                }
                pair.push(frame);
            }
            let (a, b) = (&pair[0], &pair[1]);
            assert_eq!(a.strip, b.strip);
            assert_eq!(a.pieces.len(), b.pieces.len());
            for (p, q) in a.pieces.iter().zip(&b.pieces) {
                assert_eq!((p.slot, p.x, p.y, p.star), (q.slot, q.x, q.y, q.star));
            }
        }
    }
    for (k, times) in timings.iter_mut().enumerate() {
        times.sort_unstable();
        let n = times.len();
        println!(
            "board reader {k} n={n} p50_us={} p95_us={} model_labels={}",
            times[n / 2 - 1],
            times[(95 * n).div_ceil(100) - 1],
            sums[k]
        );
        ensure!(sums[k] > 0, "no accepted model predictions");
    }
    Ok(())
}

#[test]
#[ignore = "requires private 2K in-game formation screenshots on D and Windows Chinese OCR"]
fn archive_target() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = serde_json::from_slice(&std::fs::read(dir.join("library.json"))?)?;
    let mut r = Reader::new(&db, &dir.join("img"))?;
    for i in [1, 0, 2] {
        let img = image::open(format!("../.work/pick-pc-{i}.png"))?.to_rgba8();
        let cover = r.scan_game(px(&img), true, None, false)?;
        assert!(!cover.matched && cover.lineup_page == Some("covered"));
        for j in 0..3 {
            let f = r.scan_game(px(&img), false, Some(&db), true)?;
            assert!(!f.matched && f.lineup_page.is_some());
            let record = r.archive.take();
            if j != 1 {
                assert!(record.is_none());
                continue;
            }
            let a = serde_json::to_value(record.expect("two identical frames must confirm"))?;
            match i {
                1 => {
                    assert_eq!(a["folded"], true);
                    assert_eq!(
                        a["ids"],
                        serde_json::json!([
                            "5564", "5567", "1551", "4554", "5565", "1550", "1562", "2550", "2555",
                            "2556"
                        ])
                    );
                }
                0 => {
                    assert_eq!(a["stage"]["index"], 0);
                    assert_eq!(
                        a["ids"],
                        serde_json::json!(["2550", "2555", "1550", "3552", "1562", "1563"])
                    );
                }
                _ => {
                    let stage = &a["stage"];
                    assert_eq!(stage["index"], 2);
                    assert_eq!(stage["population"], 17);
                    assert_eq!(
                        stage["temporary"],
                        serde_json::json!([
                            "1550", "2550", "2555", "3552", "4561", "1562", "2558", "3554"
                        ])
                    );
                    assert_eq!(
                        a["ids"],
                        serde_json::json!([
                            "4569", "3566", "3558", "2556", "4554", "1551", "5565", "5567", "5564"
                        ])
                    );
                    assert!(a["notes"]["前期过渡"].as_str().unwrap().contains("成型"));
                    assert_eq!(
                        stage["slots"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|s| s["items"].as_array().unwrap().len())
                            .sum::<usize>(),
                        6
                    );
                }
            }
        }
    }
    // Keep the gold ribbon and title but replace the button with another
    // row's "Apply". A highlighted row alone is insufficient.
    let mut row = image::open("../.work/pick-pc-1.png")?.to_rgba8();
    let apply = image::imageops::crop_imm(&row, 2278, 437, 172, 51).to_image();
    image::imageops::replace(&mut row, &apply, 2278, 137);
    for n in 0..2 {
        let f = r.scan_game(px(&row), n == 0, Some(&db), true)?;
        assert!(!f.matched && r.archive.take().is_none());
    }
    // A full single row without an expand arrow can be selected directly.
    let mut row = image::open("../.work/pick-pc-1.png")?.to_rgba8();
    let fill = image::RgbaImage::from_pixel(50, 60, image::Rgba([76, 67, 57, 255]));
    image::imageops::replace(&mut row, &fill, 2450, 256);
    for n in 0..2 {
        r.scan_game(px(&row), n == 0, Some(&db), true)?;
    }
    assert_eq!(serde_json::to_value(r.archive.take())?["folded"], false);
    let board = image::open("../.work/test-2560-1.png")?.to_rgba8();
    for n in 0..2 {
        let f = r.scan_game(px(&board), n == 0, Some(&db), true)?;
        assert!(f.matched && f.lineup_page.is_none() && r.archive.take().is_none());
    }
    Ok(())
}

#[test]
#[ignore = "requires private PC detail panels on D and Windows Chinese OCR"]
fn archive_pc() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = serde_json::from_slice(&std::fs::read(dir.join("library.json"))?)?;
    let mut r = Reader::new(&db, &dir.join("img"))?;
    let mut panels = vec![];
    for i in 0..4 {
        let img = image::open(format!("../.work/roster-pc-{i}.png"))?.to_rgba8();
        for j in 0..3 {
            let f = r.scan_game(px(&img), i == 0 && j == 0, Some(&db), false)?;
            assert!(!f.matched);
            let record = r.archive.take();
            if j != 1 {
                assert!(record.is_none());
                continue;
            }
            let a = serde_json::to_value(record.unwrap())?;
            panels.push(a);
        }
    }
    for (i, a) in panels.iter().enumerate() {
        let stage = &a["stage"];
        assert_eq!(a["title"], "摇滚恶魔·薇恩");
        assert_eq!(stage["index"], i.min(2));
        assert_eq!(stage["population"], [4, 7, 9, 9][i]);
        assert_eq!(stage["slots"].as_array().unwrap().len(), [5, 8, 10, 10][i]);
        assert_eq!(
            stage["priority"],
            serde_json::json!(["2010", "2013", "2045"])
        );
        assert_eq!(
            a["ids"],
            match i {
                0 => serde_json::json!(["1558", "2552", "3563", "1561"]),
                1 => serde_json::json!(["1558", "2552", "3563", "4560", "4569", "1561", "4564"]),
                _ => serde_json::json!([
                    "4564", "1558", "2552", "3563", "4560", "4569", "5560", "1561", "5564"
                ]),
            }
        );
        if i < 2 {
            assert!(stage["slots"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["items"] == serde_json::json!([])));
        } else {
            assert_eq!(a["carry"], "4564");
            assert_eq!(stage["slots"][9]["stars"], 3);
            assert_eq!(stage["slots"][9]["items"], stage["priority"]);
            assert_eq!(
                stage["slots"][4]["items"],
                serde_json::json!(["2029", "2032", "2019"])
            );
            assert_eq!(
                stage["slots"][6]["items"],
                serde_json::json!(["2001", "2007", "2039"])
            );
            assert_eq!(stage["slots"][3]["items"], serde_json::json!(["2044"]));
        }
        if i < 3 {
            for (topic, word) in [
                ("前期过渡", "佛耶戈"),
                ("装备分析", "羊刀"),
                ("搜牌节奏", "85金币"),
            ] {
                assert!(a["notes"][topic].as_str().is_some_and(|s| s.contains(word)));
            }
        } else {
            assert!(a["tasks"]["5560"].as_str().unwrap().contains("85"));
            assert!(a["tasks"]["4564"].as_str().unwrap().contains("花式射手"));
        }
    }
    Ok(())
}
#[test]
#[ignore = "requires simulated roster fixtures and Windows Chinese OCR"]
fn archive_2k() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = serde_json::from_slice(&std::fs::read(dir.join("library.json"))?)?;
    let mut r = Reader::new(&db, &dir.join("img"))?;
    for sample in ["names", "faces", "other", "tips", "board"] {
        let filename = if sample == "board" {
            "../.work/test-2560-1.png".into()
        } else {
            format!("../.work/roster-{sample}.png")
        };
        let img = image::open(filename)?.to_rgba8();
        let begin = Instant::now();
        for i in 0..3 {
            let frame = r.scan_game(px(&img), i == 0, Some(&db), false)?;
            let rec = r.archive.take();
            println!(
                "{sample} {i}: {:?}, board={} pending={} {:?}",
                begin.elapsed(),
                frame.matched,
                r.archive.pending(),
                rec
            );
            if i == 1 && !matches!(sample, "other" | "board") {
                let v = serde_json::to_value(rec.unwrap())?;
                assert_eq!(
                    v["ids"],
                    serde_json::json!([
                        "4558", "1554", "1551", "1556", "3555", "4550", "4569", "5557"
                    ])
                );
                assert_eq!(v["title"], "爵士天使");
                assert_eq!(v["carry"], "4558");
                assert_eq!(v["portraits"], sample == "faces");
                assert!(v["notes"]["运营思路"].as_str().unwrap().contains("前排"));
                assert!(v["notes"]["搜牌节奏"].as_str().unwrap().contains("主力"));
                if sample == "tips" {
                    assert!(v["notes"]["站位分析"].is_string());
                }
            } else {
                assert!(rec.is_none());
            }
            if sample != "board" {
                assert!(!frame.matched);
            }
        }
    }
    Ok(())
}
#[test]
#[ignore = "requires .work/lineup-2k.png, S19 data and Windows Chinese OCR"]
fn lineup_2k() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let db = serde_json::from_slice(&std::fs::read("../.work/sync-test/library.json")?)?;
    let img = image::open("../.work/lineup-2k.png")?.to_rgba8();
    let ids = crate::reader::lineup::read(px(&img), &db, false)?;
    println!("lineup 2k {ids:?}");
    assert_eq!(ids, ["4558", "1554", "1551"]);
    let names = image::imageops::crop_imm(&img, 450, 635, 1160, 125).to_image();
    assert_eq!(crate::reader::lineup::read(px(&names), &db, true)?, ids);
    let board = image::open("../.work/test-2560-1.png")?.to_rgba8();
    assert!(crate::reader::lineup::read(px(&board), &db, true).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the 12 offline fixtures and Windows Chinese OCR"]
fn offline() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = serde_json::from_slice(&std::fs::read(dir.join("library.json"))?)?;
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    for w in [1280, 1920, 2560] {
        let images: Vec<_> = (0..4)
            .map(|i| {
                image::open(format!("../.work/test-{w}-{i}.png"))
                    .unwrap()
                    .to_rgba8()
            })
            .collect();
        for (i, img) in images.iter().enumerate() {
            let frame = reader.scan(px(img), true)?;
            println!("{}-{} {}", w, i, serde_json::to_string(&frame)?);
            std::fs::write(
                format!("../.work/rust-{w}-{i}.json"),
                serde_json::to_vec(&frame)?,
            )?;
            assert_eq!(frame.matched, i < 3);
            assert!(frame.missions.is_empty(), "false mission in {w}-{i}");
        }
        if w != 2560 {
            continue;
        }
        let measure = |reader: &mut Reader,
                       kind: &str,
                       frames: &[&image::RgbaImage],
                       loops: usize,
                       force: bool|
         -> anyhow::Result<()> {
            let mut times = Vec::new();
            let mut count = 0;
            for i in 0..(loops + frames.len()) {
                let img = frames[i % frames.len()];
                let from = reader.calls;
                let t = Instant::now();
                let out = reader.scan(px(img), force)?;
                let ms = t.elapsed().as_secs_f64() * 1000.;
                assert!(out.matched);
                if i >= frames.len() {
                    times.push(ms);
                    count += reader.calls - from;
                }
            }
            if kind == "same" {
                assert_eq!(count, 0);
            }
            if kind == "shop" {
                assert!(count <= 2 * loops);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{} n={} avg {:.3}ms median {:.3}ms min {:.3}ms max {:.3}ms calls {}",
                kind,
                loops,
                times.iter().sum::<f64>() / loops as f64,
                times[loops / 2],
                times[0],
                times[loops - 1],
                count
            );
            Ok(())
        };
        measure(
            &mut reader,
            "full",
            &[&images[0], &images[1], &images[2]],
            18,
            true,
        )?;
        measure(&mut reader, "same", &[&images[0]], 48, false)?;
        let mut alt = images[0].clone();
        let offset = alt.width() as usize * 4 * (alt.height() as usize * 935 / 1000);
        alt.as_mut()[offset..].copy_from_slice(&images[1].as_raw()[offset..]);
        let first = reader.scan(px(&images[0]), true)?;
        let second = reader.scan(px(&alt), false)?;
        assert_eq!(first.traits, second.traits);
        assert_ne!(first.shop, second.shop);
        measure(&mut reader, "shop", &[&images[0], &alt], 18, false)?;
        measure(
            &mut reader,
            "rotating",
            &[&images[0], &images[1], &images[2]],
            18,
            false,
        )?;
    }
    Ok(())
}

// Only run on explicitly supplied PC samples. Never include source frames in git.
#[test]
#[ignore = "requires the local S19 augment model and native PC game samples"]
fn pc_augments() -> anyhow::Result<()> {
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut vision = crate::reader::vision::Local::open(&dir.join("img"), &db);
    let selected = [vec!["1002"], vec!["10810", "20810"], vec!["20857"]];
    for (source, expected_icons, expected_streak) in [
        ("pc-reference-1", selected.as_slice(), Some(1)),
        ("pc-reference-2", selected.as_slice(), Some(-1)),
        ("pc-reference-3", selected.as_slice(), Some(1)),
        ("pc-reference", &[], Some(14)),
        ("pc-public-0", &[], None),
        ("pc-public-1", &[vec![]], Some(-4)),
    ] {
        let img = image::open(format!("../.work/{source}.png"))?.to_rgba8();
        let input = px(&img);
        let icons = vision.augment_icons(&input);
        let streak = crate::reader::shop::rail::locate(&input)
            .and_then(|rail| crate::reader::readouts::streak(&input, rail));
        println!("{source} {icons:?} {streak:?}");
        assert_eq!(icons, expected_icons, "{source} selected augments");
        assert_eq!(streak, expected_streak, "{source} signed streak");
        assert_eq!(
            vision.augment_icons(&input),
            icons,
            "{source} repeated scan"
        );
        if source == "pc-reference-1" {
            let mut masked = img.clone();
            for y in 311..358 {
                for x in 806..853 {
                    masked.put_pixel(x, y, image::Rgba([30, 48, 96, 255]));
                }
            }
            assert_eq!(
                vision.augment_icons(&px(&masked)),
                [vec!["1002"], vec![], vec!["20857"]]
            );
            let rail = crate::reader::shop::rail::locate(&input).unwrap();
            for y in 1156..1199 {
                for x in 1487..1552 {
                    masked.put_pixel(x, y, image::Rgba([45, 45, 45, 255]));
                }
            }
            assert_eq!(crate::reader::readouts::streak(&px(&masked), rail), None);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires four private PC fixtures, Chinese OCR and the matching S19 model"]
fn pc_sample() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).unwrap();
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    for (source, stage, level, gold, hp, xp, timer, combat, ids, expected_top) in [
        (
            "pc-reference",
            "6-1",
            10,
            50,
            64,
            None,
            4,
            true,
            ["2553", "2561", "4554", "", "5561"],
            1245,
        ),
        (
            "pc-reference-1",
            "6-2",
            10,
            88,
            48,
            None,
            2,
            false,
            ["", "5564", "5564", "5564", "5564"],
            1222,
        ),
        (
            "pc-reference-2",
            "4-2",
            8,
            63,
            77,
            Some([28, 68]),
            42,
            false,
            ["2554", "2560", "3559", "4553", "5566"],
            1222,
        ),
        (
            "pc-reference-3",
            "6-2",
            10,
            109,
            48,
            None,
            17,
            false,
            ["1556", "4552", "4550", "5564", "5564"],
            1222,
        ),
    ] {
        let img = image::open(format!("../.work/{source}.png"))?.to_rgba8();
        let frame = reader.scan(px(&img), true)?;
        let rail = frame.strip.rail.expect("missing PC shop");
        assert!(frame.matched && frame.pc && !frame.scout);
        assert_eq!(frame.combat, combat);
        assert_eq!(
            frame.streak,
            match source {
                "pc-reference" => None,
                "pc-reference-2" => Some(-1),
                _ => Some(1),
            }
        );
        if combat {
            assert!(frame.augment_icons.is_empty());
        }
        assert_eq!(
            (frame.economy.hp, frame.economy.xp),
            (Some(hp), xp),
            "{source} hp and xp"
        );
        assert_eq!(frame.round.as_deref(), Some(stage));
        assert_eq!(frame.economy.timer, Some(timer), "{source} timer");
        assert_eq!(
            (frame.economy.level, frame.economy.gold),
            (Some(level), Some(gold))
        );
        assert!(rail.top.abs_diff(expected_top) <= 3);
        let expected = ids.map(|id| (!id.is_empty()).then(|| id.to_owned()));
        assert_eq!(frame.strip.ids, expected, "{source} full");
        let calls = reader.calls;
        let start = Instant::now();
        for _ in 0..30 {
            assert_eq!(reader.shop_frame(&px(&img), true)?, frame.strip);
        }
        let micros = start.elapsed().as_micros() / 30;
        assert_eq!(calls, reader.calls);
        reader.reset_fast_cache();
        let fresh = reader.shop_frame(&px(&img), true)?;
        assert_eq!(fresh, frame.strip, "{source} fast");
        let path = dir.parent().unwrap().join(format!("hud-{source}.png"));
        if xp.is_some() {
            // A desaturated XP label defeats cyan segmentation. Only the
            // local contrast pass and a matching gauge can recover it.
            let mut faded = img.clone();
            for y in 1164..1194 {
                for x in 660..758 {
                    let p = faded.get_pixel_mut(x, y);
                    *p = image::Rgba([p[1], p[1], p[1], 255]);
                }
            }
            let recovered = reader.scan(px(&faded), true)?;
            assert_eq!(
                (recovered.economy.level, recovered.economy.xp),
                (Some(level), xp)
            );
            // Remove only the local score and the blue XP gauge. Leave all seven
            // opponent scores and the XP text in place. Neither is enough on its own.
            let mut masked = img.clone();
            for (x, y, p) in masked.enumerate_pixels_mut() {
                if (2360..2445).contains(&x) && (426..475).contains(&y)
                    || (531..763).contains(&x) && (1195..1214).contains(&y)
                {
                    *p = image::Rgba([30, 34, 43, 255]);
                }
            }
            let hidden = reader.scan(px(&masked), false)?;
            assert!(hidden.matched && hidden.strip.rail.is_some());
            assert_eq!((hidden.economy.hp, hidden.economy.xp), (None, None));
        }
        crate::overlay::preview_pc(&frame, img, &path)?;
        eprintln!("PC {source} {stage} level {level} gold {gold} hp {hp} xp {xp:?} combat {combat} timer {timer} stable shop {micros} us");
    }
    Ok(())
}

#[test]
#[ignore = "requires a local PC replay at 1-2, matching season data and Windows Chinese OCR"]
fn pc_replay() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).expect("missing replay fixture library");
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    let replay = image::open("../.work/pc_replay/s12.png")?.to_rgba8();
    let live = image::open("../.work/pc-reference-2.png")?.to_rgba8();
    let before = reader.scan(px(&live), true)?;
    assert!(before.matched && !before.replay);
    for width in [2560, 1920, 1280] {
        let image = image::imageops::resize(
            &replay,
            width,
            width * 9 / 16,
            image::imageops::FilterType::Triangle,
        );
        let f = reader.scan(px(&image), false)?;
        println!("{width} {:?} {:?} {:?}", f.round, f.traits, f.economy);
        assert!(f.replay && f.pc && f.matched && !f.scout);
        assert!(f.augment_icons.is_empty() && f.streak.is_none());
        assert_eq!(f.round.as_deref(), Some("1-2"));
        assert_eq!(f.traits.len(), 2);
        assert_eq!(f.traits["花式射手"], 1);
        assert_eq!(f.traits["五杀乐队"], 1);
        assert!(f.shop.is_empty() && f.strip.ids.iter().all(Option::is_none));
        assert!(f.economy.gold.is_none() && f.economy.level.is_none());
        assert_eq!(f.economy.hp, Some(100));
        assert!(f.events.is_empty());
        let calls = reader.calls;
        assert_eq!(reader.scan(px(&image), false)?, f);
        assert_eq!(reader.calls, calls);
        assert!(reader.screenshot(px(&image))?.shop.is_empty());
    }
    let mut obscured = replay.clone();
    for y in obscured.height() * 9 / 10..obscured.height() {
        for x in 0..obscured.width() {
            obscured.put_pixel(x, y, image::Rgba([22, 29, 40, 255]));
        }
    }
    let f = reader.scan(px(&obscured), false)?;
    assert!(f.replay && f.shop.is_empty());
    // A resize or foreground restore requests fresh OCR. Cover both the
    // playback icon and toolbar, leaving the board and trait counts visible.
    let mut resized =
        image::imageops::resize(&obscured, 1366, 768, image::imageops::FilterType::Triangle);
    for y in resized.height() * 3 / 4..resized.height() {
        for x in 0..resized.width() {
            resized.put_pixel(x, y, image::Rgba([22, 29, 40, 255]));
        }
    }
    for _ in 0..2 {
        let held = reader.scan_game(px(&resized), true, None, false)?;
        assert!(held.replay);
        assert_eq!((held.width, held.height), (1366, 768));
        assert!(held.shop.is_empty() && held.strip.rail.is_none());
        assert!(held.augment_icons.is_empty() && held.streak.is_none() && held.events.is_empty());
    }
    let after = reader.scan(px(&live), false)?;
    assert!(!after.replay && after.matched);
    assert_eq!(before.shop, after.shop);
    assert_eq!(before.economy, after.economy);
    assert!(reader.scan(px(&replay), false)?.replay);
    assert!(!reader.screenshot(px(&resized))?.replay);
    Ok(())
}

#[test]
#[ignore = "requires the private playing replay fixtures, Chinese OCR and S19 data"]
fn pc_replay_playing() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).expect("missing replay fixture library");
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    let sample =
        |key: &str| image::open(format!("../.work/pc_replay/{key}.png")).map(|im| im.to_rgba8());
    // The icon is the only replay control in all six images.
    for (key, round, field, bench, silvers) in [
        ("s22-before", "2-2", 4, 1, 1),
        ("s22-after", "2-2", 4, 2, 1),
        ("s26", "2-6", 4, 5, 2),
        ("s27", "2-7", 5, 5, 2),
        ("s35", "3-5", 7, 2, 1),
        ("s36", "3-6", 7, 5, 1),
    ] {
        let img = sample(key)?;
        let f = reader.scan(px(&img), false)?;
        assert!(
            f.replay && f.matched && f.pc && !f.combat && !f.scout,
            "{key}"
        );
        assert_eq!(f.round.as_deref(), Some(round), "{key}");
        assert_eq!(f.pieces.len(), field + bench, "{key}");
        assert_eq!(
            f.pieces.iter().filter(|p| p.slot.is_some()).count(),
            bench,
            "{key}"
        );
        assert_eq!(
            f.pieces.iter().filter(|p| p.star == 2).count(),
            silvers,
            "{key}"
        );
        assert!(
            f.pieces
                .iter()
                .all(|p| p.star == 1 || p.slot.is_none() && p.star == 2),
            "{key}"
        );
        assert!(f.events.is_empty() && f.inferred == 0 && f.strip.rail.is_some());
        if round == "2-2" {
            let purchased = key.ends_with("after");
            assert_eq!(f.economy.gold, Some(if purchased { 14 } else { 15 }));
            assert_eq!(f.strip.ids[2].as_deref(), (!purchased).then_some("1560"));
            assert_eq!(f.pieces.iter().any(|p| p.slot == Some(0)), purchased);
        }
    }
    let covered = reader.scan(px(&sample("s12")?), false)?;
    assert!(covered.replay && covered.shop.is_empty() && covered.strip.rail.is_none());
    assert_eq!((covered.economy.level, covered.economy.gold), (None, None));
    let open = reader.scan(px(&sample("s22-before")?), false)?;
    assert!(open.replay && open.shop.len() == 5 && open.economy.gold == Some(15));
    let live = image::open("../.work/pc-reference-2.png")?.to_rgba8();
    let game = reader.scan(px(&live), false)?;
    assert!(!game.replay && game.matched && game.economy.gold == Some(63));
    Ok(())
}

#[test]
#[ignore = "requires private 2K replay fixtures, reviewed targets.json and local identity model"]
fn identity_2k() -> anyhow::Result<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let dir = Path::new("../.work/sync-test");
    let db = crate::data::load(dir).expect("missing replay fixture library");
    let root = Path::new("../.work/pc_replay");
    let annotations: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("targets.json"))?)?;
    let mut reader = Reader::new(&db, &dir.join("img"))?;
    let mut baseline = if std::env::var_os("BUDDY_IDENTITY_TRIAL").is_some() {
        let mut original = Reader::new(&db, &dir.join("img"))?;
        original.verify_replay_baseline()?;
        Some(original)
    } else {
        None
    };
    reader.select_replay_identity()?;
    let mut totals = [[0; 4]; 2];
    let mut paired = [[0; 4]; 2];
    for (key, label) in [
        ("s22-after", "unit19"),
        ("s26", "game10"),
        ("s27", "game33"),
        ("s35", "game129"),
        ("s36", "game154"),
    ] {
        let im = image::open(root.join(format!("{key}.png")))?.to_rgba8();
        assert_eq!(im.dimensions(), (2560, 1440));
        let f = reader.scan(px(&im), false)?;
        assert!(f.replay && !f.combat && f.inferred == 0);
        let reference = baseline
            .as_mut()
            .map(|original| original.scan(px(&im), false))
            .transpose()?;
        if let Some(old) = &reference {
            assert!(old.replay && !old.combat && old.inferred == 0);
            assert_eq!(old.pieces.len(), f.pieces.len());
        }
        if key == "s22-after" {
            assert!(
                f.pieces.iter().any(|p| p.name.is_some()),
                "right task panel blocked the left board"
            );
        }
        let rows = annotations[label].as_array().unwrap();
        assert_eq!(f.pieces.len() + 1, rows.len());
        for row in &rows[1..] {
            let side = usize::from(row[4].is_number());
            let p = f
                .pieces
                .iter()
                .find(|p| {
                    p.slot.map(|s| s as u64) == row[4].as_u64()
                        && p.x.abs_diff(row[0].as_u64().unwrap() as u16) < 10
                        && p.y.abs_diff(row[1].as_u64().unwrap() as u16) < 20
                })
                .expect("missing bar");
            // Pair by the same bar and pixels, never by order or predicted name.
            if let Some(old) = &reference {
                let prior = old
                    .pieces
                    .iter()
                    .find(|q| (q.slot, q.x, q.y) == (p.slot, p.x, p.y))
                    .expect("identity trial changed detection");
                assert_eq!(prior.star, p.star);
                assert!(prior.preview == p.preview, "identity trial changed crop");
                let changes = &mut paired[side];
                if prior.name.is_some() {
                    changes[usize::from(prior.name != p.name)] += 1;
                } else if p.name.is_some() {
                    changes[if row[2].is_number() { 2 } else { 3 }] += 1;
                }
            }
            let n = &mut totals[side];
            if let Some(id) = row[2].as_u64() {
                n[0] += 1;
                if let Some(name) = &p.name {
                    if name == &id.to_string() {
                        n[1] += 1;
                    } else {
                        n[2] += 1;
                        println!("{key} at {} expected {id}, got {name}", p.x);
                    }
                }
            } else if p.name.is_some() {
                n[3] += 1;
            }
        }
    }
    println!("field / bench [known, correct, wrong, unverified] {totals:?}");
    if baseline.is_some() {
        println!("paired field / bench [preserved, changed or lost, added known, added unverified] {paired:?}");
        for [_, lost, _, _] in paired {
            assert_eq!(
                lost, 0,
                "identity trial changed or lost a previous identification"
            );
        }
    }
    for [_, correct, wrong, _] in totals {
        assert_eq!(wrong, 0);
        assert!(correct > 0);
    }
    Ok(())
}
