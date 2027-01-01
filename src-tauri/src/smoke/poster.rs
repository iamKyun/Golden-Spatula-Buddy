//! Draw the smoke fixture from the isolated season cache, never from a screenshot.
use crate::data::{is_icon, list};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{imageops, imageops::FilterType::Triangle, ImageFormat, Rgb, RgbImage};
use serde_json::Value;
use std::{io::Cursor, path::Path};

pub(super) fn guide(dir: &Path, db: &Value) -> Result<String> {
    let set = db["set"]
        .as_u64()
        .filter(|n| (1..=999).contains(n))
        .context("无效赛季")?;
    let icon = |id: &str, prefix: char, side: u32| -> Result<RgbImage> {
        let key = if prefix == 'h' { "heroes" } else { "items" };
        let file = format!("{set}-{prefix}{id}.png");
        ensure!(
            is_icon(&file) && list(&db[key]).iter().any(|v| v["id"] == id),
            "本季缺少 {id}"
        );
        let path = dir.join(file);
        let meta = path.symlink_metadata()?;
        ensure!(meta.is_file() && meta.len() <= 2_000_000, "无效图标 {id}");
        let (w, h) = image::image_dimensions(&path)?;
        ensure!(w.max(h) <= 1024, "图标过大 {id}");
        Ok(image::open(path)?
            .resize_exact(side, side, Triangle)
            .to_rgb8())
    };
    // Draw at 2x for smooth edges. Each row starts at its own leftmost cell.
    let units = [
        ["", "4569", "4560", "", "3563", "3557", "1558"],
        [""; 7],
        [""; 7],
        ["4558", "", "4561", "", "", "", "3554"],
    ];
    let mut board = RgbImage::from_pixel(1632, 860, Rgb([11, 22, 39]));
    for (row, cards) in units.into_iter().enumerate() {
        for (col, id) in cards.into_iter().enumerate() {
            let x = (166 + 200 * col + 100 * (row % 2)) as u32;
            let y = (172 + 172 * row) as u32;
            let face = (!id.is_empty()).then(|| icon(id, 'h', 208)).transpose()?;
            let edge = match id {
                "4558" => Rgb([251, 202, 104]),
                "" => Rgb([63, 93, 124]),
                _ => Rgb([116, 211, 237]),
            };
            for v in 0..208 {
                for u in 0..208 {
                    let a = (u as f32 - 103.5).abs();
                    let b = (v as f32 - 103.5).abs();
                    let d = a.max(0.5 * a + 0.866 * b);
                    if d > 90.0 {
                        continue;
                    }
                    let p = if d > 85.0 {
                        edge
                    } else {
                        face.as_ref()
                            .map_or(Rgb([27, 46, 70]), |f| *f.get_pixel(u, v))
                    };
                    board.put_pixel(x + u - 104, y + v - 104, p);
                }
            }
            if id == "4558" {
                for (i, item) in ["2016", "2038", "2010"].into_iter().enumerate() {
                    let badge = icon(item, 'i', 40)?;
                    let left = x as i64 + 44 * i as i64 - 64;
                    imageops::replace(&mut board, &badge, left, y as i64 + 46);
                }
            }
        }
    }
    let mut png = Cursor::new(Vec::new());
    imageops::resize(&board, 816, 430, Triangle).write_to(&mut png, ImageFormat::Png)?;
    let encoded = STANDARD.encode(png.into_inner());
    ensure!(encoded.len() < 500 * 1024, "攻略测试图过大");
    Ok(encoded)
}

// The isolated smoke app sends only its generated board to the loopback model.
pub(super) fn reply(request: &Value, db: &Value) -> Value {
    use serde_json::json;
    let parts = list(&request["messages"][1]["content"]);
    let frame = &request["messages"][1]["content"][1]["image_url"]["url"];
    assert_eq!(request["model"], "test");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["type"], "text");
    assert!(frame
        .as_str()
        .is_some_and(|s| s.starts_with("data:image/jpeg;base64,/9j/")));
    assert!(request.get("tools").is_none());
    let entry = |group: &str, id: &str| {
        let row = list(&db[group]).iter().find(|r| r["id"] == id).unwrap();
        json!([id, row["name"]])
    };
    let h = |id: &str| entry("heroes", id);
    let content = json!({"set":db["set"],"version":db["version"],"title":"凯尔",
        "boards":[
            {"index":0,"level":2,"slots":[[h("1558"),1,2,2,[]],[h("1551"),2,3,1,[]]]},
            {"index":2,"level":3,"carry":h("4558"),"slots":[
                [h("4558"),4,1,2,[entry("items","2010")]],
                [h("1558"),1,2,1,[]],[h("3554"),4,7,0,[]]]}
        ],"extras":[{"level":4,"ids":[h("4558"),h("1558"),h("3554"),h("4569")]}]});
    json!({"choices":[{"message":{"content":content.to_string()},"finish_reason":"stop"}]})
}
