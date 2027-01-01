//! A heading can name an imported board. It never designates a carry.
use super::{
    h, imageops, list, valid_id, Language, Line, OcrEngine, Pixels, Reader, Region, RgbImage, Value,
};
use crate::synergy::{active, Field};
use std::collections::BTreeMap;

// Keys are a complete line with spaces removed. Values are reconstructed
// exclusively from the season catalogue. A collision makes a key unusable.
type Titles = BTreeMap<String, Option<String>>;

fn name(row: &Value) -> Option<&str> {
    let s = row["name"].as_str()?;
    ((2..=12).contains(&s.chars().count())
        && s.chars()
            .all(|c| matches!(c, '\u{4e00}'..='\u{9fff}' | '·') || c.is_ascii_alphanumeric()))
    .then_some(s)
}

fn candidates(db: &Value, ids: &[String]) -> Option<Titles> {
    if !(2..=10).contains(&ids.len()) || db["set"].as_u64()? == 0 {
        return None;
    }
    let heroes = list(&db["heroes"]);
    let mut field = Field::new();
    let mut cards = Vec::new();
    for id in ids {
        // No star or extra-counter evidence is available in this API.
        if !valid_id(id) || field.insert(id, 0).is_some() {
            return None;
        }
        let mut matches = heroes.iter().filter(|h| h["id"] == *id);
        cards.push(matches.next()?);
        if matches.next().is_some() {
            return None;
        }
    }
    let mut titles = Titles::new();
    let traits = list(&db["traits"]);
    for (tag, tier) in active(db, &field)? {
        let mut matching = traits.iter().filter(|t| t["name"] == tag);
        if tier < 2 || matching.next().and_then(name) != Some(tag) || matching.next().is_some() {
            continue;
        }
        let holders: Vec<_> = cards
            .iter()
            .filter(|c| list(&c["traits"]).iter().any(|t| t == tag))
            .collect();
        if holders.len() != tier as usize {
            continue;
        }
        for card in holders {
            let Some(unit) = name(card) else { continue };
            if heroes.iter().filter(|h| h["name"] == unit).count() != 1 {
                continue;
            }
            titles
                .entry(format!("{tier}{tag}{unit}"))
                .and_modify(|v| *v = None)
                .or_insert_with(|| Some(format!("{tier} {tag}{unit}")));
        }
    }
    (!titles.is_empty()).then_some(titles)
}

fn from_lines<'a>(titles: &'a Titles, lines: &[Line], width: usize) -> Result<Option<&'a str>, ()> {
    // Never concatenate nearby labels or look for a phrase inside guide prose.
    let mut prominent = lines
        .iter()
        .filter(|l| (0.022..=0.052).contains(&(l.h / width as f32)));
    let Some(line) = prominent.next() else {
        return Ok(None);
    };
    if prominent.next().is_some() || titles.get(&line.s).is_some_and(Option::is_none) {
        return Err(());
    }
    Ok(titles.get(&line.s).and_then(Option::as_deref))
}

pub(crate) fn title(
    db: &Value,
    img: &RgbImage,
    origin: (f32, f32),
    dx: f32,
    ids: &[String],
) -> Option<String> {
    let (x, y) = origin;
    if !(32.0..=1024.0).contains(&dx)
        || !x.is_finite()
        || !y.is_finite()
        || x < 0.
        || y < dx * 1.35
        || x + 6.5 * dx > img.width() as f32
        || y > img.height() as f32
    {
        return None;
    }
    let titles = candidates(db, ids)?;
    // A single short horizontal band immediately above the first hex row.
    let left = (x - 0.5 * dx).round().max(0.) as u32;
    let right = (x + 7. * dx).round().min(img.width() as f32) as u32;
    let top = (y - 1.42 * dx).round().max(0.) as u32;
    let bottom = (y - 0.58 * dx).round() as u32;
    let band = imageops::crop_imm(img, left, top, right - left, bottom - top);
    let engine =
        OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(h!("zh-Hans-CN")).ok()?).ok()?;
    let mut matched = None;
    for width in [720, 960] {
        let height = (width as f32 * (bottom - top) as f32 / (right - left) as f32).round() as u32;
        let normalized = imageops::resize(&*band, width, height, imageops::FilterType::CatmullRom);
        let sharp = imageops::unsharpen(&normalized, 1.8, 1);
        let bytes: Vec<_> = sharp
            .pixels()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect();
        let pixels = Pixels {
            data: &bytes,
            width: width as usize,
            height: height as usize,
            stride: width as usize * 4,
            bgra: false,
        };
        let lines = Reader::ocr_text(
            &engine,
            &pixels,
            Region(0, 0, 1000, 1000),
            pixels.width,
            false,
            true,
        )
        .ok()?;
        if let Some(title) = from_lines(&titles, &lines, pixels.width).ok()? {
            if matched.is_some_and(|prior| prior != title) {
                return None;
            }
            matched = Some(title);
        }
    }
    matched.map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn db() -> Value {
        json!({"set":31,"heroes":[
            {"id":"1","name":"青竹","traits":["护卫"]},{"id":"2","name":"白羽","traits":["护卫"]},
            {"id":"3","name":"晓风","traits":[]},{"id":"4","name":"晨曦","traits":["护卫"]}],
            "traits":[{"name":"护卫","numList":"2|4"}]})
    }
    fn line(s: &str) -> Line {
        Line {
            s: s.into(),
            x: 120.,
            y: 30.,
            h: 32.,
        }
    }
    #[test]
    fn headings_require_an_exact_active_count_and_an_unambiguous_participant() {
        let mut data = db();
        let ids = ["1", "2", "3"].map(str::to_owned);
        let titles = candidates(&data, &ids).unwrap();
        assert_eq!(
            from_lines(&titles, &[line("2护卫青竹")], 1000),
            Ok(Some("2 护卫青竹"))
        );
        for s in [
            "2护卫晓风",
            "2护卫晨曦",
            "4护卫青竹",
            "2护青竹",
            "2护卫青",
            "2护卫青竹出装",
            "先拿2护卫青竹",
            "02护卫青竹",
        ] {
            assert_eq!(from_lines(&titles, &[line(s)], 1000), Ok(None));
        }
        assert!(from_lines(&titles, &[line("2护卫青竹"), line("2护卫白羽")], 1000).is_err());
        assert!(candidates(&data, &["1", "2", "4"].map(str::to_owned)).is_none());
        assert!(candidates(&data, &["1", "1"].map(str::to_owned)).is_none());
        assert!(candidates(&data, &["1", "2", "9"].map(str::to_owned)).is_none());
        data["heroes"][3]["name"] = json!("青竹");
        assert!(!candidates(&data, &ids).unwrap().contains_key("2护卫青竹"));
    }
}
