use super::{atomic, datatft::client, list, strval, valid_id};
use anyhow::{ensure, Context, Result};
use image::ImageFormat;
use reqwest::blocking::Client;
use serde_json::Value as V;
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
    time::Duration,
};

// No requests for arbitrary URLs from catalog fields or a local cache.
fn official(url: &str) -> bool {
    const ROOTS: [&str; 3] = [
        "https://static.datatft.com/images/heros/default/",
        "https://static.datatft.com/images/equips/",
        "https://game.gtimg.cn/images/lol/act/jkzlk/",
    ];
    ROOTS.iter().any(|root| {
        url.strip_prefix(root).is_some_and(|s| {
            s.len() < 180
                && !s.contains("..")
                && (s.ends_with(".png") || s.ends_with(".jpg"))
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
        })
    })
}

fn png(bytes: &[u8]) -> Result<Vec<u8>> {
    let kind = image::guess_format(bytes)?;
    ensure!(matches!(kind, ImageFormat::Jpeg | ImageFormat::Png));
    let mut decoder = image::ImageReader::with_format(Cursor::new(bytes), kind);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1200);
    limits.max_image_height = Some(1200);
    limits.max_alloc = Some(16_000_000);
    decoder.limits(limits);
    let image = decoder.decode()?;
    ensure!(image.width() >= 16 && image.height() >= 16);
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}
fn get(client: &Client, url: &str) -> Result<Option<Vec<u8>>> {
    ensure!(official(url));
    let r = client
        .get(url)
        .header("Referer", "https://jcc.datatft.com/")
        .timeout(Duration::from_secs(5))
        .send()?;
    if matches!(r.status().as_u16(), 429 | 403) {
        return Ok(None);
    }
    ensure!(r.status().is_success());
    let mut bytes = vec![];
    r.take(2_000_001).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 2_000_000);
    Ok(Some(png(&bytes)?))
}

/// Artwork follows the committed library, so a bad thumbnail cannot block
/// the first board read, erase a working icon or roll back an entire season.
pub fn icons(dir: &Path, db: &V, status: impl Fn(String) + Sync) -> Result<()> {
    let set = db["set"].as_u64().context("无效赛季")?;
    let folder = dir.join("img");
    fs::create_dir_all(&folder)?;
    let mut queue = vec![];
    for (key, prefix) in [("heroes", "h"), ("items", "i"), ("traits", "t")] {
        for row in list(&db[key]) {
            let id = strval(&row["id"]);
            let url = strval(&row["picture"]);
            if !valid_id(id) || !official(url) {
                continue;
            }
            let target = folder.join(format!("{set}-{prefix}{id}.png"));
            if target.metadata().is_ok_and(|m| m.len() > 64) {
                continue;
            }
            queue.push((target, url));
        }
    }
    if queue.is_empty() {
        return Ok(());
    }
    let client = client()?;
    let mut failures = 0;
    status(format!("补充图标 0/{}", queue.len()));
    for (i, (file, url)) in queue.iter().enumerate() {
        match get(&client, url) {
            Ok(Some(bytes)) => {
                atomic(file, &bytes)?;
                failures = 0;
            }
            Ok(None) => break,
            Err(_) => {
                failures += 1;
                if failures >= 6 {
                    break;
                }
            }
        }
        if (i + 1) % 24 == 0 {
            status(format!("补充图标 {}/{}", i + 1, queue.len()))
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn data_images_are_bounded_and_decoded() {
        assert!(!official("https://example.org/1.png"));
        assert!(!official(
            "https://static.datatft.com/images/equips/../1.jpg"
        ));
        assert!(official(
            "https://static.datatft.com/images/heros/default/919003.jpg"
        ));
        assert!(png(b"not an icon").is_err());
        let mut raw = Cursor::new(vec![]);
        image::DynamicImage::new_rgb8(32, 32)
            .write_to(&mut raw, ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(
            image::guess_format(&png(raw.get_ref()).unwrap()).unwrap(),
            ImageFormat::Png
        );
    }
}
