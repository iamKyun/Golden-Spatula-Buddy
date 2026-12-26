//! Positive scene markers only. These strings live inside the OCR pass; never persist OCR text.
use super::Line;

#[derive(Clone, Default)]
pub(super) struct Cues {
    pub scout: bool,
    pub draft: bool,
    pub result: bool,
    pub place: Option<u8>,
    pub picked: Vec<String>,
}
impl Cues {
    pub fn read(lines: &[Line], augments: &[(String, String)]) -> Self {
        let mut cues = Self::default();
        let mut has_augments = false;
        let mut placements = 0u16;
        for row in lines {
            let s = &row.s;
            let any = |keys: &[&str]| keys.iter().any(|t| s.contains(t));
            cues.scout |= any(&[
                "返回己方",
                "返回我的棋盘",
                "回到我的棋盘",
                "回到己方",
                "返回自己",
                "返回我方",
                "回到自己",
                "回到我方",
                "返回主场",
                "正在观战",
                "查看对手",
                "对手棋盘",
                "返回棋盘视角",
            ]);
            cues.draft |= any(&[
                "选秀阶段",
                "选秀环节",
                "共享选秀",
                "选秀回合",
                "抢装备阶段",
                "共享征召",
                "选秀倒计时",
            ]);
            cues.result |= any(&[
                "对局结算",
                "本局排名",
                "最终排名",
                "本局名次",
                "结算详情",
                "再来一局",
                "本局结算",
            ]);
            has_augments |= any(&["已选强化", "我的强化", "已选海克斯", "已获得强化"]);
            // OCR sometimes confuses both 名 glyphs with the same character.
            // Accept that shape only in a complete, explicitly ranked headline.
            let numbered = s.split_once('第').and_then(|(prefix, rank)| {
                let mut chars = rank.chars();
                let n = chars.next()?.to_digit(10)?;
                let suffix = chars.next()?;
                let repeated = prefix.chars().count() == 4
                    && (prefix.starts_with("本局排") || prefix.starts_with("最终排"))
                    && prefix.ends_with(suffix)
                    && !suffix.is_ascii()
                    && chars.next().is_none();
                cues.result |= repeated;
                (suffix == '名' || repeated).then_some(n)
            });
            let direct = ["本局排名", "最终排名", "本局名次"]
                .iter()
                .find_map(|prefix| s.strip_prefix(prefix)?.parse::<u32>().ok());
            if let Some(n @ 1..=8) = numbered.or(direct) {
                placements |= 1 << n;
            }
        }
        if placements.count_ones() == 1 {
            cues.place = Some(placements.trailing_zeros() as u8);
        }
        if has_augments {
            cues.picked = lines
                .iter()
                .filter_map(|l| {
                    augments
                        .iter()
                        .find(|(label, _)| label == &l.s && label.chars().count() >= 2)
                        .map(|(_, id)| id.clone())
                })
                .take(3)
                .collect();
        }
        cues
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn read(s: &[&str]) -> Cues {
        let lines = s
            .iter()
            .map(|s| Line {
                s: s.to_string(),
                x: 1.,
                y: 1.,
                h: 12.,
            })
            .collect::<Vec<_>>();
        Cues::read(&lines, &[("飞升".into(), "2021".into())])
    }
    #[test]
    fn scene_is_not_inferred_from_an_ordinary_task_or_candidate() {
        let a = read(&["飞升", "选秀前刷新", "第2名"]);
        assert!(!a.draft && !a.result && !a.scout && a.picked.is_empty());
        assert!(read(&["返回我的棋盘"]).scout);
        assert!(read(&["选秀阶段"]).draft);
        assert_eq!(read(&["本局排徭第3徭"]).place, Some(3));
        assert!(!read(&["本局排位第3回合"]).result);
        assert_eq!(read(&["对局结算", "第4名", "第2名"]).place, None);
        let result = read(&["本局排名", "第4名"]);
        assert!(result.result);
        assert_eq!(result.place, Some(4));
        assert_eq!(read(&["我的强化", "飞升"]).picked, vec!["2021"]);
    }
}
