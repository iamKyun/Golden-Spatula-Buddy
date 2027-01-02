use super::{atomic, datatft::client, list, strval, valid_id};
use anyhow::{ensure, Context, Result};
use chrono::Utc;
use image::ImageFormat;
use reqwest::blocking::Client;
use serde_json::Value as V;
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
    time::{Duration, Instant},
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
const LIMIT: u64 = 2_000_000;
const COOLDOWN: &str = "artwork-next.txt";

fn get(client: &Client, url: &str, dir: &Path) -> Result<Option<Vec<u8>>> {
    ensure!(official(url));
    let r = client
        .get(url)
        .header("Referer", "https://jcc.datatft.com/")
        .timeout(Duration::from_secs(5))
        .send()?;
    if matches!(r.status().as_u16(), 429 | 403) {
        let delay = r
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(7200)
            .clamp(60, 86400);
        let until = Utc::now().timestamp() + delay;
        let _ = atomic(&dir.join(COOLDOWN), until.to_string().as_bytes());
        return Ok(None);
    }
    ensure!(r.status().is_success());
    let mut bytes = vec![];
    r.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT);
    Ok(Some(png(&bytes)?))
}

fn usable(path: &Path) -> bool {
    if !path
        .metadata()
        .is_ok_and(|m| m.is_file() && (65..=8_000_000).contains(&m.len()))
    {
        return false;
    }
    // A previous download can have a plausible length and still be HTML,
    // a partial image or an old error placeholder.
    let Ok(data) = fs::read(path) else {
        return false;
    };
    data.starts_with(b"\x89PNG\r\n\x1a\n")
        && data.ends_with(b"IEND\xaeB\x60\x82")
        && image::ImageReader::with_format(Cursor::new(&data), ImageFormat::Png)
            .into_dimensions()
            .is_ok_and(|(w, h)| (16..=1200).contains(&w) && (16..=1200).contains(&h))
}

#[derive(Default, Debug)]
pub struct Changes {
    pub added: usize,
    pub missing: usize,
}

fn pending<'a>(folder: &Path, db: &'a V, set: u64) -> Vec<(String, &'a str)> {
    let mut queue = vec![];
    for (key, prefix) in [("heroes", "h"), ("items", "i"), ("traits", "t")] {
        for row in list(&db[key]) {
            let id = strval(&row["id"]);
            let url = strval(&row["picture"]);
            if !valid_id(id) || !official(url) {
                continue;
            }
            let name = format!("{set}-{prefix}{id}.png");
            if !usable(&folder.join(&name)) {
                queue.push((name, url));
            }
        }
    }
    queue
}

fn fill(
    folder: &Path,
    queue: &[(String, &str)],
    mut fetch: impl FnMut(&str) -> Result<Option<Vec<u8>>>,
    mut notify: impl FnMut(usize, usize, &[&str]),
) -> Changes {
    if queue.is_empty() {
        return Changes::default();
    }
    let mut failed = 0;
    let mut added = 0;
    let mut batch = Vec::new();
    let mut processed = 0;
    notify(0, queue.len(), &[]);
    let mut last = Instant::now();
    for (i, (name, url)) in queue.iter().enumerate() {
        let bytes = match fetch(url) {
            Ok(None) => break,
            Ok(Some(bytes)) => Some(bytes),
            Err(_) => None,
        };
        processed += 1;
        if bytes.is_some_and(|b| atomic(&folder.join(name), &b).is_ok()) {
            failed = 0;
            added += 1;
            batch.push(name.as_str());
        } else {
            failed += 1;
            if failed >= 6 {
                break;
            }
        }
        if (i + 1) % 24 == 0 || i + 1 == queue.len() || last.elapsed() >= Duration::from_secs(2) {
            notify(i + 1, queue.len(), &batch);
            batch.clear();
            last = Instant::now();
        }
    }
    if !batch.is_empty() {
        notify(processed, queue.len(), &batch);
    }
    Changes {
        added,
        missing: queue.len() - added,
    }
}

/// Artwork follows the committed library, so a bad thumbnail cannot block
/// the first board read, erase a working icon or roll back an entire season.
pub fn icons(
    dir: &Path,
    db: &V,
    current: impl Fn() -> bool,
    status: impl FnMut(usize, usize, &[&str]),
) -> Result<Changes> {
    let set = db["set"].as_u64().context("无效赛季")?;
    let folder = dir.join("img");
    fs::create_dir_all(&folder)?;
    let queue = pending(&folder, db, set);
    if queue.is_empty() {
        return Ok(Changes::default());
    }
    if fs::read_to_string(dir.join(COOLDOWN))
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        .is_some_and(|time| (1..=86400).contains(&(time - Utc::now().timestamp())))
    {
        return Ok(Changes {
            added: 0,
            missing: queue.len(),
        });
    }
    let client = client()?;
    Ok(fill(
        &folder,
        &queue,
        |url| {
            if !current() {
                return Ok(None);
            }
            let bytes = get(&client, url, dir)?;
            Ok(bytes.filter(|_| current()))
        },
        status,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resume_an_interrupted_download_without_replacing_working_icons() {
        let root = std::env::temp_dir().join(format!(
            "buddy-art-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir_all(&root).unwrap();
        let db = serde_json::json!({"heroes":[
            {"id":"1","picture":"https://static.datatft.com/images/heros/default/101.jpg"},
            {"id":"2","picture":"https://static.datatft.com/images/heros/default/102.jpg"},
            {"id":"3","picture":"https://static.datatft.com/images/heros/default/103.jpg"},
            {"id":"4","picture":"https://example.com/104.jpg"}]});
        let mut raw = Cursor::new(vec![]);
        image::DynamicImage::new_rgb8(48, 48)
            .write_to(&mut raw, ImageFormat::Png)
            .unwrap();
        let good = raw.into_inner();
        fs::write(root.join("19-h1.png"), &good).unwrap();
        fs::write(root.join("19-h2.png"), vec![0; 1000]).unwrap();
        let queue = pending(&root, &db, 19);
        assert_eq!(queue.len(), 2);
        let mut published = vec![];
        let changes = fill(
            &root,
            &queue,
            |url| Ok(url.ends_with("102.jpg").then(|| good.clone())),
            |_, _, names| published.extend(names.iter().map(|s| s.to_string())),
        );
        assert_eq!((changes.added, changes.missing), (1, 1));
        assert_eq!(published, ["19-h2.png"]);
        let todo = pending(&root, &db, 19);
        assert_eq!(todo.len(), 1);
        assert_eq!(todo[0].0, "19-h3.png");
        fill(&root, &todo, |_| Ok(Some(good.clone())), |_, _, _| {});
        assert!(pending(&root, &db, 19).is_empty());
        assert_eq!(fs::read(root.join("19-h1.png")).unwrap(), good);
        fs::remove_dir_all(root).unwrap();
    }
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
