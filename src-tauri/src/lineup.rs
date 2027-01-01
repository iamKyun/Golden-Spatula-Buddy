//! Game editor recognition. Only structured, validated fields leave the reader.
#[path = "lineup_watch.rs"]
mod watch;
use super::{normalize, Language, Line, OcrEngine, Pixels, Reader, Region};
use anyhow::{ensure, Context, Result};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;
pub(crate) use watch::Watch;
pub(super) use watch::{covered, hint};
use windows::core::h;

pub(crate) fn read(src: Pixels<'_>, db: &Value, cropped: bool) -> Result<Vec<String>> {
    ensure!(
        super::shop::rail::locate(&src).is_none(),
        "画面含商店，请只截取阵容详情的弈子名单"
    );
    let lang = Language::CreateLanguage(h!("zh-Hans-CN"))?;
    let engine = OcrEngine::TryCreateFromLanguage(&lang)
        .context("缺少简体中文 OCR，请安装 Windows 中文文字识别")?;
    let lines = Reader::ocr_text(&engine, &src, Region(0, 0, 1000, 1000), 2560, false, false)?;
    // Only a cropped list may omit the panel heading. A full PC screenshot
    // without one may contain five perfectly legible shop names.
    let full = src.width >= 960 && src.height >= 540 && src.width >= src.height * 3 / 2;
    let height = (2560. * src.height as f32 / src.width as f32).min(3600.);
    if full {
        let round = lines.iter().any(|l| {
            l.y < height * 0.105
                && (640.0..1920.0).contains(&l.x)
                && matches!(l.s.as_bytes(), [b'1'..=b'9', b'1'..=b'7'])
        });
        ensure!(!round, "画面含对局回合栏，请只截取阵容详情的弈子名单");
    }
    roster(&lines, db, cropped && !full)
}

// OCR may combine many adjacent labels in one line. Require a unique parse of
// the entire label, so a name inside a guide, title or description isn't a hit.
fn labels<'a>(text: &str, heroes: &[(String, &'a str)]) -> Option<Vec<&'a str>> {
    if text.is_empty() || text.len() > 240 {
        return None;
    }
    let mut paths = vec![None; text.len() + 1];
    paths[0] = Some(Vec::new());
    for (i, _) in text.char_indices() {
        let Some(path) = paths[i].clone() else {
            continue;
        };
        for (name, id) in heroes {
            if text[i..].starts_with(name) {
                let target = &mut paths[i + name.len()];
                if target.is_some() || path.len() >= 12 && i > 0 {
                    // Empty marks an ambiguous or oversized prefix.
                    *target = Some(Vec::new());
                } else {
                    let mut next = path.clone();
                    if i == 0 || !next.is_empty() {
                        next.push(*id);
                    }
                    *target = Some(next);
                }
            }
        }
    }
    paths.pop().flatten().filter(|p| !p.is_empty())
}

fn roster(lines: &[Line], db: &Value, cropped: bool) -> Result<Vec<String>> {
    static SEASON: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"S([0-9]{1,2})(?:[^0-9]|$)").unwrap());
    static PANEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            "阵容详情|阵容编辑|编辑阵容|阵容模拟|我的阵容|成型阵容|阵容码|导入阵容|",
            "弈子站位|阵容组成|阵容名称|保存阵容|阵容站位|阵容预览|阵容规划|阵容分享|阵容管理|新建阵容"
        )).unwrap()
    });
    let mut heroes = Vec::new();
    for h in crate::data::list(&db["heroes"]) {
        let Some(id) = h["id"].as_str() else { continue };
        for label in std::iter::once(&h["name"])
            .chain(crate::data::list(&h["formLabels"]))
            .filter_map(Value::as_str)
        {
            let name = normalize(label);
            if !name.is_empty() {
                heroes.push((name, id));
            }
        }
    }
    heroes.sort_unstable();
    heroes.dedup();
    let mut ids = Vec::new();
    let mut panel = false;
    for line in lines {
        let s = &line.s;
        for hit in SEASON.captures_iter(s) {
            ensure!(
                hit[1].parse::<u64>().ok() == db["set"].as_u64(),
                "图片赛季与当前 S{} 不符",
                db["set"]
            );
        }
        ensure!(
            !s.contains("刷新商店") && !s.contains("购买经验"),
            "请打开单套阵容详情，或复制名单区域截图"
        );
        panel |= PANEL.is_match(s);
        let text = s
            .trim_matches(['★', '☆', '⭐'])
            .replace(['、', '；', ';'], "");
        if let Some(row) = labels(&text, &heroes) {
            for id in row {
                if !ids.iter().any(|item| item == id) {
                    ids.push(id.to_owned());
                }
            }
        }
    }
    ensure!(
        cropped || panel,
        "请先在游戏打开阵容详情，或复制名单区域截图"
    );
    ensure!(ids.len() <= 12, "读到了多套阵容，请只截一套弈子名单");
    ensure!(
        ids.len() >= 2,
        "未读到足够的弈子名，请截取带名字的名单或手动补齐"
    );
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn printed_form_is_required_for_shared_names() {
        let db = json!({"set":19,"heroes":[
            {"id":"1","name":"青羽·晨","formLabels":["晨青羽","青羽（晨）"]},
            {"id":"2","name":"青羽·暮","formLabels":["暮青羽","青羽（暮）"]},
            {"id":"3","name":"远山"}
        ]});
        let scan = |name: &str| {
            roster(
                &[Line {
                    s: normalize(name),
                    x: 0.,
                    y: 0.,
                    h: 12.,
                }],
                &db,
                true,
            )
        };
        assert!(scan("青羽、远山").is_err());
        assert_eq!(scan("晨青羽、远山").unwrap(), ["1", "3"]);
        assert_eq!(scan("青羽（暮）、远山").unwrap(), ["2", "3"]);
        assert_eq!(scan("青羽·暮、远山").unwrap(), ["2", "3"]);
    }
    #[test]
    fn only_current_unambiguous_labels() {
        let db = json!({"set":19,"heroes":[{"name":"甲","id":"1"},{"name":"乙","id":"2"},{"name":"丙","id":"3"},{"name":"丙","id":"4"}]});
        let scan = |ss: &[&str], crop| {
            roster(
                &ss.iter()
                    .map(|s| Line {
                        s: normalize(s),
                        x: 0.,
                        y: 0.,
                        h: 12.,
                    })
                    .collect::<Vec<_>>(),
                &db,
                crop,
            )
        };
        assert_eq!(
            scan(&["S19阵容详情", "★乙 甲", "甲", "丙", "适合甲"], false).unwrap(),
            ["2", "1"]
        );
        assert!(scan(&["甲", "乙"], false).is_err());
        assert!(scan(&["甲", "适合乙", "丙"], true).is_err());
        assert!(scan(&["甲", "乙", "S16阵容详情"], true).is_err());
        assert!(scan(&["甲", "乙", "刷新商店"], true).is_err());
        assert_eq!(scan(&["甲、乙"], true).unwrap(), ["1", "2"]);
    }
}
