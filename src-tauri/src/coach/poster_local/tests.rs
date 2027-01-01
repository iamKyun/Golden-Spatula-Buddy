use super::*;
use std::path::PathBuf;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

#[test]
fn plain_images_do_not_require_catalogue_files() {
    let blank = RgbImage::new(720, 450);
    assert!(recognize(&Value::Null, Path::new(""), &blank)
        .unwrap_err()
        .to_string()
        .contains("四排棋盘"));
}

#[test]
fn only_unique_complete_equipped_match_can_suggest_name_and_carry() {
    let mut db = json!({"comps":[{"name":"护卫青竹","heroes":[
        {"heroType":0,"heroId":"11","isCarry":true},
        {"heroType":0,"heroId":"12","isCarry":false},
        {"heroType":1,"heroId":"19","isCarry":false}
    ]}]});
    let mut board = Layout {
        index: 2,
        level: 2,
        carry: None,
        slots: vec![
            ("12".into(), 2, 5, 0, vec![]),
            ("11".into(), 3, 4, 0, vec![]),
        ],
    };
    assert_eq!(suggestion(&db, &board), None);
    board.slots[1].4.push("38".into());
    assert_eq!(suggestion(&db, &board), Some(("护卫青竹", "11")));
    db["comps"][0]["heroes"][1]["heroId"] = json!("13");
    assert_eq!(suggestion(&db, &board), None);
    db["comps"][0]["heroes"][1]["heroId"] = json!("12");
    db["comps"][0]["heroes"][1]["isCarry"] = json!(true);
    assert_eq!(suggestion(&db, &board), None);
    db["comps"][0]["heroes"][1]["isCarry"] = json!(false);
    let other = db["comps"][0].clone();
    db["comps"].as_array_mut().unwrap().push(other);
    assert_eq!(suggestion(&db, &board), None);
}

#[test]
#[ignore = "needs a private guide manifest, matching season art and Chinese OCR"]
fn known_examples() -> Result<()> {
    let fixtures = PathBuf::from(std::env::var("BUDDY_POSTER_FIXTURES")?);
    let data = PathBuf::from(std::env::var("BUDDY_POSTER_DATA")?);
    ensure!(fixtures.is_absolute() && data.is_absolute());
    let expected: Value = serde_json::from_slice(&std::fs::read(fixtures.join("cases.json"))?)?;
    let db: Value = serde_json::from_slice(&std::fs::read(data.join("library.json"))?)?;
    for key in ["set", "version"] {
        assert_eq!(expected[key], db[key]);
    }
    ensure!(!list(&expected["cases"]).is_empty());
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    let _apartment = Apartment;
    for (n, case) in list(&expected["cases"]).iter().enumerate() {
        let file = case["file"].as_str().unwrap();
        ensure!(Path::new(file).file_name().is_some_and(|name| name == file));
        let img = image::open(fixtures.join(file))?.to_rgb8();
        let time = std::time::Instant::now();
        let result = recognize(&db, &data.join("img"), &img)?;
        println!("guide {} {:?} {}", n + 1, time.elapsed(), result);
        let [board] = list(&result["boards"]) else {
            anyhow::bail!("expected one board")
        };
        assert_eq!(board["index"], 2);
        for field in ["level", "slots", "carry"] {
            assert_eq!(board[field], case[field], "case {} {field}", n + 1);
        }
        // Optional real OCR check on a labelled cell, using the detected pitch.
        // Do not encode a particular season, filename or pixel coordinates here.
        if let Some(id) = case["confirmName"].as_str() {
            let g = grid::detect(&img)[0];
            let slots = list(&board["slots"]);
            let col = slots
                .iter()
                .find(|s| s[0] == id)
                .context("missing OCR sample")?;
            let y = col[1].as_u64().unwrap() - 1;
            let mut row: Vec<_> = slots.iter().filter(|s| s[1] == col[1]).collect();
            row.sort_by_key(|s| s[0] != id);
            let centers = row
                .iter()
                .map(|s| {
                    let x = s[2].as_u64().unwrap() - 1;
                    (
                        g.x + (x as f32 + (y % 2) as f32 * 0.5) * g.dx,
                        g.y + y as f32 * g.dy,
                    )
                })
                .collect::<Vec<_>>();
            for group in [&centers[..1], &centers[..]] {
                let actual = poster_labels::labels(&db, &img, group, g.dx);
                assert_eq!(actual[0].as_deref(), Some(id));
                for (v, slot) in actual.into_iter().zip(&row) {
                    assert!(v.is_none_or(|seen| slot[0] == seen));
                }
            }
        }
        if let Some(title) = case.get("title") {
            assert_eq!(&result["title"], title, "case {} title", n + 1);
        }
        for field in ["lineups", "extras"] {
            assert_eq!(result[field], case[field], "case {} {field}", n + 1);
        }
    }
    Ok(())
}
