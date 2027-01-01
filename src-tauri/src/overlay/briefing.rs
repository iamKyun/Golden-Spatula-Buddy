//! Public, validated explanations only. The two action rows remain anchored
//! to the handle. The rest grows toward the free edge of the game window.
use super::{glass, wing::fit, Canvas, Ink, Plan};
use crate::board_mark::BoardMark;

const DIVIDER: f32 = glass::HEIGHT - 8.;
const FIRST: f32 = 58.;
const PITCH: f32 = 24.;
const GAP: f32 = 14.;
const LEFT: f32 = 54.;
const RIGHT: f32 = glass::WIDTH - 26.;
const MINT: Ink = 0x94f0d7;
const GOLD: Ink = 0xffd995;
const PRIMARY: Ink = 0xf6f7fa;
const SECONDARY: Ink = 0xc3cfde;

// Wrap at the logical width so the text scales with the panel. Keep units and
// punctuation with their preceding number, including a round such as 2-5.
fn lines(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        text = text.trim_start();
        if text.is_empty() {
            return None;
        }
        let mut width = 0.;
        let mut clause = 0;
        let mut balanced = 0;
        let mut boundary = 0;
        let mut end = text.len();
        let mut prev = ' ';
        for (i, ch) in text.char_indices() {
            let number = ch.is_ascii_digit() || ch == '-';
            let suffix = "，。！？、；：）】」…%".contains(ch)
                || (prev.is_ascii_digit() && ("金级血星张次家人局秒".contains(ch) || ch == ' '));
            if !(suffix || number && (prev.is_ascii_digit() || prev == '-')) {
                boundary = i;
                if width <= 14. {
                    balanced = i;
                }
            }
            width += match ch {
                ' ' => 0.32,
                '·' | ',' | '.' | '-' => 0.5,
                'A'..='Z' => 0.83,
                c if c.is_ascii() => 0.65,
                _ => 1.,
            };
            if width > 18.5 {
                let short_tail = text[i..].chars().take(6).count() < 5;
                end = if clause != 0 && (!short_tail || text[clause..].chars().take(5).count() >= 5)
                {
                    clause
                } else if short_tail && balanced != 0 {
                    balanced
                } else if boundary != 0 {
                    boundary
                } else {
                    i
                };
                break;
            }
            if width >= 10. && "，。！？、；".contains(ch) {
                clause = i + ch.len_utf8();
            }
            if ch != ' ' {
                prev = ch;
            }
        }
        let (line, rest) = text.split_at(end);
        text = rest;
        Some(line.trim())
    })
}

fn paragraphs(p: &Plan) -> [&str; 3] {
    let b = &p.brief;
    let first = if !b.why.is_empty() {
        &b.why
    } else if p.focus.offer.is_some() {
        "商店已换牌，正在核对这张牌和当前余额。"
    } else {
        "正在核对场上、备战席和本轮商店。"
    };
    let compare = if b.compare != first && b.compare != b.next {
        &b.compare
    } else {
        ""
    };
    let next = if b.next != first { &b.next } else { "" };
    [first, compare, next]
}

fn fit_groups(text: [&str; 3], capacity: usize) -> ([Vec<&str>; 3], [bool; 3]) {
    let mut groups = text.map(|s| lines(s).collect::<Vec<_>>());
    let mut shortened = [false; 3];
    // Keep an observation and a complete conditional. If a second branch
    // will not fit, omit it instead of showing "如果…" without the result.
    if text[2].starts_with("如果") && groups[2].len() >= capacity {
        let complete = text[2]
            .match_indices(['。', '！', '？'])
            .map(|(i, end)| &text[2][..i + end.len()])
            .take_while(|part| lines(part).count() < capacity)
            .last()
            .unwrap_or_default();
        groups[2] = lines(complete).collect();
    }
    while groups.iter().map(Vec::len).sum::<usize>() > capacity {
        let i = if groups[1].len() > 1 {
            1
        } else if groups[0].len() > 1 {
            0
        } else if !groups[1].is_empty() {
            1
        } else if !groups[2].is_empty() {
            2
        } else {
            break;
        };
        groups[i].pop();
        shortened[i] = true;
    }
    (groups, shortened)
}

fn span(p: &Plan) -> f32 {
    let mut count = 0;
    let mut groups = 0;
    for s in paragraphs(p) {
        let n = lines(s).count();
        count += n;
        groups += usize::from(n > 0);
    }
    (count.saturating_sub(1) as f32 * PITCH) + groups.saturating_sub(1) as f32 * GAP
}

pub(super) fn height(p: &Plan, w: i32, h: i32, zoom: glass::Zoom) -> f32 {
    let ideal = DIVIDER + FIRST + span(p) + 32.;
    // Even at the middle of a small client area there must be room to
    // unfold on one side of the handle. Reserve a pixel for rounding.
    let scale = zoom.scale(w, (h / 63).clamp(13, 32));
    let safe = (h as f32 / scale + glass::HEIGHT) / 2. - 2.;
    ideal.min(safe.max(204.)).round()
}

fn status(p: &Plan) -> &str {
    match &p.board_mark {
        Some(BoardMark::Augment { .. }) => "AI 已标强化",
        Some(BoardMark::Bench { .. }) => "AI 已标留牌",
        Some(BoardMark::Shop { .. }) => "AI 已标商店",
        Some(BoardMark::Deploy { .. })
            if matches!(p.cue, Some(super::mission::Cue::Move { back: true, .. })) =>
        {
            "AI 已标换回"
        }
        Some(BoardMark::Deploy { off, .. }) if off.is_empty() => "AI 已标补位",
        Some(BoardMark::Deploy { .. }) => "AI 已标换人",
        Some(BoardMark::Position { .. }) => "AI 已标站位",
        Some(BoardMark::Equip { .. }) => "AI 已标装备",
        None if p.brief.phase.is_empty() => "核对中",
        None => &p.brief.phase,
    }
}

fn bar(c: &mut Canvas, left: f32, top: f32, right: f32, bottom: f32, ink: Ink, alpha: u8) {
    c.poly(
        &[(left, top), (right, top), (right, bottom), (left, bottom)],
        ink,
        alpha,
    );
}

pub(super) fn paint(c: &mut Canvas, p: &Plan, u: f32, font: f32, above: bool) {
    let height = c.h as f32 / u;
    let top = if above { 8. } else { DIVIDER };
    let edge = (if above { height - DIVIDER } else { DIVIDER }) * u;
    bar(c, 26. * u, edge, RIGHT * u, edge + u.max(1.), 0xdbeafe, 43);
    let status = status(p);
    let color = if status.starts_with("AI") {
        MINT
    } else {
        0xaccfee
    };
    let stage = fit(status, 17., 154. * u, font);
    let header = (top + 25.) * u;
    let name = p.heading.trim_start_matches("已锁定 · ");
    let context = p.progress.as_ref().map(super::mission::Progress::detail);
    let context = context.as_deref().unwrap_or(if p.brief.scene.is_empty() {
        name
    } else {
        p.brief.scene.as_str()
    });
    let facts = [p.round.as_str(), context]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("   ·   ");
    let facts = fit(&facts, 16., (RIGHT - 46.) * u - stage.width(), font);
    c.write(&stage, 26. * u, header, color);
    c.write(&facts, RIGHT * u - facts.width(), header, SECONDARY);

    // One connected reading path, with the change condition in gold. Do not
    // repeat the decision or put permanent labels down the left-hand side.
    let mut y = top + FIRST;
    let available = (height - DIVIDER - FIRST - 30.).max(0.);
    let extent = span(p);
    let shrink = (available / extent.max(1.)).min(1.);
    let step = (PITCH * shrink).max(12. / u).min(PITCH);
    let gap = GAP * shrink;
    let text = paragraphs(p);
    let group_count = text.iter().filter(|s| !s.trim().is_empty()).count();
    let capacity =
        ((available - gap * (group_count.saturating_sub(1) as f32)) / step).floor() as usize + 1;
    let (groups, shortened) = fit_groups(text, capacity);
    let mut previous = None;
    for (i, group) in groups.iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        if let Some(last) = previous {
            y += gap;
            bar(
                c,
                33. * u,
                (last + 6.) * u,
                33. * u + u.max(1.),
                (y - 6.) * u,
                0x9caec6,
                90,
            );
        }
        if i == 2 && text[i].starts_with("如果") && group.len() > 1 {
            bar(
                c,
                33. * u,
                (y + 6.) * u,
                33. * u + u.max(1.),
                (y + step * (group.len() - 1) as f32 + 5.) * u,
                GOLD,
                135,
            );
        }
        let node = [color, 0x8294aa, GOLD][i];
        let r = if i == 1 { 3. } else { 4. };
        c.pill(
            [(33.5 - r) * u, y * u, 2. * r * u, r * u],
            [node; 2],
            [node; 2],
            0.65 * u,
        );
        previous = Some(y);
        for (j, line) in group.iter().enumerate() {
            let text;
            let line = if shortened[i] && j + 1 == group.len() {
                text = format!("{line}…");
                text.as_str()
            } else {
                *line
            };
            let size = if i == 0 { 19. } else { 18. };
            let factor = font.min((step * u - 2.) / size);
            let run = fit(line, size, (RIGHT - LEFT) * u, factor);
            c.write(&run, LEFT * u, y * u, [PRIMARY, SECONDARY, GOLD][i]);
            y += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_details_punctuation_and_economy_units() {
        for n in 0..30 {
            let text = format!(
                "{}2-5 再看能否留 80 金。余下的 13 金留给主力，确认解锁后换回。",
                "先".repeat(n)
            );
            let rows = lines(&text).collect::<Vec<_>>();
            assert_eq!(rows.join("").replace(' ', ""), text.replace(' ', ""));
            for token in ["2-5", "80 金", "13 金"] {
                assert!(rows.iter().any(|l| l.contains(token)), "{token}, {rows:?}");
            }
            assert!(rows.iter().all(|l| !l.starts_with(['。', '，', '、'])));
        }
        let short = lines("攒到 80 金后，再用超出的部分考虑升级。").collect::<Vec<_>>();
        assert!(short.last().unwrap().chars().count() >= 4, "{short:?}");
    }
    #[test]
    fn keep_the_result_with_its_condition_on_short_panels() {
        let first = "如果刷到约里克，就停手买下。";
        let both = format!("{first}如果刷完还没来，就守住 54 金，下轮再看掉血。");
        let text = [
            "场上和备战席各一张约里克，都是一星。",
            "升 9 还差 28 金。",
            &both,
        ];
        let full = lines(&both).count();
        let (groups, shortened) = fit_groups(text, full + 1);
        assert!(groups[1].is_empty());
        assert!(!groups[0].is_empty() && !shortened[2]);
        assert_eq!(groups[2].join("").replace(' ', ""), both.replace(' ', ""));
        let (groups, _) = fit_groups(text, 2);
        assert_eq!(groups[2], [first]);
        let (groups, _) = fit_groups(text, 1);
        assert_eq!(groups[0].len(), 1);
        assert!(groups[1].is_empty() && groups[2].is_empty());
    }
    #[test]
    fn dynamic_text_preserves_the_handle_across_layouts() {
        let mut plan = Plan::default();
        plan.brief.why = "先看当前商店".into();
        let standard = glass::Zoom::default();
        let one = height(&plan, 2560, 1440, standard);
        plan.brief.compare = plan.brief.why.clone();
        plan.brief.next = plan.brief.why.clone();
        assert_eq!(one, height(&plan, 2560, 1440, standard));
        plan.brief.why = "弈".repeat(130);
        plan.brief.compare = "省".repeat(70);
        plan.brief.next = "换".repeat(96);
        assert!(height(&plan, 2560, 1440, standard) > one);
        for (w, h) in [
            (640, 360),
            (1280, 720),
            (1366, 768),
            (1920, 1080),
            (1920, 1200),
            (2560, 1440),
            (3440, 1440),
            (3840, 2160),
        ] {
            for percent in [50, 77, 100, 123, 150] {
                let zoom = glass::Zoom::percent(percent);
                let tall = height(&plan, w, h, zoom);
                for pos in [0, h / 3, h / 2, h * 2 / 3, h] {
                    let origin = Some(glass::Position::from_handle(w, h, w, pos, zoom));
                    let (x, base, u, _) = glass::placement(w, h, origin, glass::HEIGHT, zoom);
                    let (xx, y, _, above) = glass::placement(w, h, origin, tall, zoom);
                    let physical = (tall * u).round() as i32;
                    assert!(
                        xx == x
                            && y >= 0
                            && y + physical <= h
                            && x >= 0
                            && x + (glass::WIDTH * u).round() as i32 <= w
                    );
                    assert_eq!(
                        base,
                        y + if above {
                            physical - (glass::HEIGHT * u).round() as i32
                        } else {
                            0
                        }
                    );
                }
            }
        }
    }
}
