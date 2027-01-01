//! Reject a known cross-season mismatch before interpreting the shop or training on a board.
//! Uses the existing trait OCR only. A blank rail is not evidence of a different season.
use super::Line;
use std::collections::BTreeMap;

// Previously reviewed set 16 traits, compared with set 19. Do not include 护卫、主宰、法师.
// One regional or distinctive name plus a second, different name is required.
const DISTINCT: &[&str] = &[
    "巨神峰",
    "祖安",
    "诺克萨斯",
    "暗影岛",
    "艾欧尼亚",
    "恕瑞玛",
    "约德尔人",
    "海克斯机甲",
    "皮尔特沃夫",
    "弗雷尔卓德",
    "德玛西亚",
    "以绪塔尔",
    "比尔吉沃特",
    "虚空",
    "暗裔",
];
const OTHER: &[&str] = &[
    "征服者",
    "裁决战士",
    "神盾使",
    "迅击战士",
    "枪手",
    "斗士",
    "耀光使",
    "狙神",
    "神谕者",
];

#[derive(Default)]
pub(super) struct Evidence(u32);
impl Evidence {
    pub fn add(&mut self, lines: &[Line]) {
        for line in lines {
            let name = line
                .s
                .trim_matches(|c: char| c.is_ascii_digit() || "/()（）".contains(c));
            if let Some(index) = DISTINCT.iter().chain(OTHER).position(|&k| name == k) {
                self.0 |= 1 << index;
            }
        }
    }
    pub fn suspect(
        &self,
        library: u64,
        previous: Option<u64>,
        traits: &BTreeMap<String, u8>,
    ) -> Option<u64> {
        if library != 19 {
            return None;
        }
        let current = traits
            .keys()
            .filter(|s| !matches!(s.as_str(), "护卫" | "主宰" | "法师"))
            .take(2)
            .count();
        if self.0.count_ones() >= 2 && self.0 & ((1 << DISTINCT.len()) - 1) != 0 && current < 2 {
            Some(16)
        } else if current == 2 && self.0 == 0 {
            None
        } else {
            previous
        }
    }
}

#[test]
fn requires_distinct_evidence_and_recovers_only_on_current_traits() {
    let mut evidence = Evidence::default();
    let lines = |s: &str| {
        [Line {
            s: s.into(),
            x: 0.,
            y: 0.,
            h: 0.,
        }]
    };
    let shared = BTreeMap::from([("法师".to_string(), 1), ("主宰".to_string(), 2)]);
    evidence.add(&lines("德玛西亚3/5"));
    evidence.add(&lines("3德玛西亚"));
    evidence.add(&lines("法师"));
    evidence.add(&lines("解锁神盾使"));
    assert_eq!(evidence.suspect(19, None, &shared), None);
    evidence.add(&lines("神盾使"));
    assert_eq!(evidence.suspect(19, None, &shared), Some(16));
    assert_eq!(evidence.suspect(16, None, &shared), None);
    assert_eq!(evidence.suspect(20, None, &shared), None);
    let blank = Evidence::default();
    assert_eq!(blank.suspect(19, Some(16), &shared), Some(16));
    let current = BTreeMap::from([("五杀乐队".to_string(), 3), ("摇滚恶魔".to_string(), 1)]);
    assert_eq!(blank.suspect(19, Some(16), &current), None);
}
