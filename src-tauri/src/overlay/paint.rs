//! Field and shop badges are drawn directly into their own small DIBs.
use super::*;

type Point = (f32, f32);
const INK: Ink = 0x080912;
const PEARL: Ink = 0xfff2d4;
const BRASS: Ink = 0xa4773c;
const LIGHT: Ink = 0xf8d990;

// A shallow bevel keeps the short text tags clear of the card art.
fn plate(x: f32, y: f32, half: f32, h: f32, cut: f32) -> [Point; 6] {
    [
        (x - half, y),
        (x - half + cut, y - h),
        (x + half - cut, y - h),
        (x + half, y),
        (x + half - cut, y + h),
        (x - half + cut, y + h),
    ]
}

fn diamond(x: f32, y: f32, w: f32, h: f32) -> [Point; 4] {
    [(x - w, y), (x, y - h), (x + w, y), (x, y + h)]
}

// Use the short ends of the six edges as glints. The dark keyline is visible
// over bright boards and the middle stays translucent over game effects.
fn landing(c: &mut Canvas, x: f32, y: f32, f: f32) {
    let ring = plate(x, y, 1.72 * f, 0.73 * f, 0.80 * f);
    c.shade(&ring, 0x58ffe4, 0x08c0b4, 34);
    c.rim(&ring, 0.27 * f, INK, INK, 183);
    c.rim(&ring, 0.10 * f, 0x62e6ce, 0x3cb9ad, 242);
    for (i, &(u, v)) in ring.iter().enumerate() {
        let edge = |(a, b): Point| (u + (a - u) * 0.24, v + (b - v) * 0.24);
        let tip = [
            edge(ring[(i + 5) % 6]),
            (u, v),
            edge(ring[(i + 1) % 6]),
            (u, v),
        ];
        c.rim(&tip, 0.34 * f, MINT, MINT, 79);
        c.rim(&tip, 0.14 * f, 0xe4fffc, 0x90ffe6, 255);
    }
    let center = diamond(x, y, 0.28 * f, 0.20 * f);
    c.rim(&center, 0.13 * f, INK, INK, 190);
    c.shade(&center, 0xf0fffa, 0x75ffe1, 255);
}

// The symbols also distinguish the two ends of a move without relying on
// red/green differences. Only verified native cues get an action symbol.
#[derive(Clone, Copy)]
enum Symbol {
    Up,
    Down,
    Back,
    Origin,
    Keep,
    Star,
}

impl Symbol {
    fn draw(self, c: &mut Canvas, x: f32, y: f32, f: f32, tint: Ink) {
        let p = |u: f32, v: f32| (x + u * f, y + v * f);
        match self {
            Self::Up | Self::Down => {
                let d = if matches!(self, Self::Up) { 1. } else { -1. };
                c.poly(
                    &[
                        p(0., -0.39 * d),
                        p(0.35, 0.02 * d),
                        p(0.12, 0.02 * d),
                        p(0.12, 0.36 * d),
                        p(-0.12, 0.36 * d),
                        p(-0.12, 0.02 * d),
                        p(-0.35, 0.02 * d),
                    ],
                    tint,
                    255,
                );
            }
            Self::Back => c.poly(
                &[
                    p(-0.39, -0.07),
                    p(-0.05, -0.39),
                    p(-0.05, -0.18),
                    p(0.32, -0.18),
                    p(0.32, 0.31),
                    p(-0.12, 0.31),
                    p(-0.12, 0.12),
                    p(0.13, 0.12),
                    p(0.13, 0.01),
                    p(-0.05, 0.01),
                    p(-0.05, 0.22),
                ],
                tint,
                255,
            ),
            Self::Origin => {
                let source = diamond(x, y, 0.32 * f, 0.32 * f);
                c.rim(&source, 0.13 * f, tint, tint, 255);
            }
            Self::Keep => c.poly(
                &[
                    p(-0.25, -0.34),
                    p(0.25, -0.34),
                    p(0.25, 0.36),
                    p(0., 0.17),
                    p(-0.25, 0.36),
                ],
                tint,
                255,
            ),
            Self::Star => c.shade(
                &[
                    p(0., -0.45),
                    p(0.13, -0.13),
                    p(0.40, 0.),
                    p(0.13, 0.13),
                    p(0., 0.45),
                    p(-0.13, 0.13),
                    p(-0.40, 0.),
                    p(-0.13, -0.13),
                ],
                PEARL,
                PRIORITY,
                255,
            ),
        }
    }
}

fn badge(hint: &Hint) -> (Ink, Option<Symbol>) {
    let mint = 0x94ffe3;
    match hint.cue {
        Some(BoardCue::Deploy) if hint.label == "换下" => (0xffb19e, Some(Symbol::Down)),
        Some(BoardCue::Deploy) if hint.label.starts_with("换回") => {
            (0xa4d9ff, Some(Symbol::Back))
        }
        Some(BoardCue::Deploy) => (mint, Some(Symbol::Up)),
        Some(BoardCue::Origin) => (mint, Some(Symbol::Origin)),
        Some(BoardCue::Keep) => (0xacdcff, Some(Symbol::Keep)),
        Some(BoardCue::Augment) => (LIGHT, Some(Symbol::Star)),
        Some(BoardCue::AfterBuy) => (LIGHT, None),
        Some(BoardCue::Position | BoardCue::Equip(_)) => (mint, None),
        None => (
            match hint.label.as_str() {
                "上场" => 0x97ffdb,
                "解锁" => LIGHT,
                _ if hint.key => PRIORITY,
                _ => 0xe4eaf4,
            },
            None,
        ),
    }
}

// Long unit names and form suffixes must not be reduced to the same prefix.
// Two lines fit between the top of the existing DIB and the target ring.
fn split_name(name: &str) -> (&str, &str) {
    let count = name.chars().count();
    let mid = name.char_indices().nth(count / 2).map_or(0, |v| v.0);
    let at = name
        .find('·')
        .map(|i| i + '·'.len_utf8())
        .filter(|&i| name[..i].chars().count().abs_diff(count / 2) <= 1 && i < name.len())
        .unwrap_or(mid);
    name.split_at(at)
}

// Allow a wider recommendation between the large augment artwork and
// its description. Keep the rest of the board to one short label per piece.
pub(super) fn margins(hint: &Hint, f: i32) -> (i32, i32, i32) {
    match hint.cue {
        Some(BoardCue::Augment) => (6 * f, 2 * f, 2 * f),
        Some(BoardCue::Position) => (3 * f, 3 * f, f),
        _ => (3 * f, f, f),
    }
}
pub(super) fn paint_hint(
    c: &mut Canvas,
    x: f32,
    y: f32,
    f: f32,
    w: i32,
    hint: &Hint,
    icon: Option<&tiny_skia::Pixmap>,
) {
    if let Some(icon) = icon {
        let side = icon.width() as f32 * 0.5;
        let edge = plate(x, y, side + 0.27 * f, side + 0.10 * f, 0.17 * f);
        c.shade(&edge, 0x353639, INK, 244);
        c.rim(&edge, 0.09 * f, 0x94ffe3, 0x43ccb1, 255);
        c.blit(icon, x - side, y - side);
        c.poly(
            &diamond(x, y - side - 0.1 * f, 0.2 * f, 0.22 * f),
            0x94ffe3,
            255,
        );
        return;
    }
    let (tint, symbol) = badge(hint);
    let position = hint.cue == Some(BoardCue::Position);
    let choice = hint.cue == Some(BoardCue::Augment);
    let f = if choice { f * 1.35 } else { f };
    let limit = if choice {
        4.7 * f
    } else {
        (w as f32 * 0.052).min(5.72 * f) - 1.04 * f
    };
    let mut run = label(
        &hint.label,
        0.82 * f,
        Face::Body,
        if position { 14. * f } else { limit },
    );
    if run.width() == 0. {
        return;
    }
    let mut second = None;
    let y = if position {
        landing(c, x, y, f);
        if run.width() > limit {
            let (a, b) = split_name(&hint.label);
            run = label(a, 0.76 * f, Face::Body, limit);
            second = Some(label(b, 0.76 * f, Face::Body, limit));
            y - 1.93 * f
        } else {
            y - 1.82 * f
        }
    } else {
        y
    };
    // The slot number takes priority over decoration on narrow screens.
    let symbol = symbol.filter(|_| run.width() + 0.94 * f <= limit);
    let pad = if symbol.is_some() { 0.47 * f } else { 0. };
    let width = second
        .as_ref()
        .map_or(run.width(), |s| run.width().max(s.width()));
    let half_h = if second.is_some() { 0.94 * f } else { 0.67 * f };
    let edge = width * 0.5 + pad + 0.52 * f;
    if choice {
        for side in [-1., 1.] {
            let pt = |a: f32, b: f32| (x + side * (edge + a * f), y + b * f);
            let flare = [
                pt(-0.25, -0.26),
                pt(1.45, -0.07),
                pt(0.58, 0.09),
                pt(0.13, 0.29),
                pt(-0.20, 0.29),
            ];
            c.rim(&flare, 0.15 * f, INK, INK, 181);
            c.shade(&flare, PEARL, BRASS, 242);
            c.poly(
                &diamond(pt(1.62, 0.).0, y - 0.07 * f, 0.12 * f, 0.16 * f),
                LIGHT,
                255,
            );
        }
    }
    let shape = plate(x, y, edge, half_h, 0.29 * f);
    c.rim(&shape, (0.18 * f).max(2.), INK, INK, 158);
    c.shade(&shape, 0x243444, 0x101726, 248);
    c.rim(
        &shape,
        (0.06 * f).max(1.),
        tint,
        if hint.cue.is_some() { tint } else { BRASS },
        231,
    );
    if let Some(symbol) = symbol {
        symbol.draw(c, x - run.width() * 0.5, y, f, tint);
    }
    if let Some(bottom) = second {
        c.write(&run, x - run.width() * 0.5, y - 0.43 * f, tint);
        c.write(&bottom, x - bottom.width() * 0.5, y + 0.43 * f, tint);
        return;
    }
    c.write(&run, x - run.width() * 0.5 + pad, y, tint);
    // Target labels face the landing ring or the offered augment. Tags
    // placed at a unit's feet point back up to the unit.
    let d = if matches!(hint.cue, Some(BoardCue::Position | BoardCue::Augment)) {
        1.
    } else if hint.y >= 700 || hint.cue.is_some() {
        -1.
    } else {
        1.
    };
    c.poly(&diamond(x, y + 0.67 * f * d, 0.21 * f, 0.23 * f), tint, 255);
}

// Primary targets have two gold vanes. The mint cut stone stays plain and
// narrower, so priority is recognizable independently of colour.
fn pointer(c: &mut Canvas, x: f32, tip: f32, f: f32, m: &Mark) {
    let u = f / 22. * if m.priority { 0.76 } else { 0.66 };
    let p = |a: f32, b: f32| (x + a * u, tip + b * u);
    if m.priority {
        for d in [-1., 1.] {
            let wing = [
                p(d * 9., -19.),
                p(d * 48., -26.),
                p(d * 37., -16.),
                p(d * 15., -13.),
                p(d * 29., -13.),
                p(d * 22., -7.),
                p(d * 8., -7.),
            ];
            c.rim(&wing, 3. * u, INK, INK, 225);
            c.shade(&wing, 0xffebae, 0xbc7c27, 255);
            c.poly(
                &[wing[0], wing[1], p(33. * d, -20.), p(11. * d, -16.)],
                PEARL,
                222,
            );
        }
    }
    let frame = [
        p(0., -30.),
        p(14., -19.),
        p(12.5, -11.),
        p(0., 0.),
        p(-12.5, -11.),
        p(-14., -19.),
    ];
    c.rim(&frame, 3. * u, INK, INK, 245);
    c.shade(&frame, 0x2e3343, 0x0e101b, 255);
    c.rim(
        &frame,
        1.45 * u,
        if m.priority { LIGHT } else { 0x8de2d1 },
        if m.priority { BRASS } else { 0x407f80 },
        255,
    );
    let [l, t, r, b] = diamond(x, tip - 15. * u, 9.6 * u, 10.5 * u);
    let center = p(0., -14.);
    c.poly(&[l, t, r, b], m.color, 255);
    c.poly(&[t, r, center], 0xffffff, 117);
    c.poly(&[l, center, b], INK, 66);
    c.poly(&[r, center, b], INK, 130);
    c.poly(&[t, l, p(-1., -18.)], 0xffffff, 91);
    if m.selected {
        // Keep the command inside the existing shallow shop rail. The
        // physical pointer stays visible even at minimum game size.
        let cy = tip - 0.56 * f;
        let edge = plate(x, cy, 0.73 * f, 0.46 * f, 0.19 * f);
        let tint = if m.priority { LIGHT } else { 0x94ffe3 };
        c.rim(&edge, 0.18 * f, INK, INK, 250);
        c.shade(&edge, 0x313336, INK, 255);
        c.rim(&edge, 0.075 * f, tint, tint, 255);
        let buy = label("买", 0.70 * f, Face::Body, 1.21 * f);
        c.write(&buy, x - buy.width() * 0.5, cy, tint);
    }
}
pub(super) fn paint_shop(c: &mut Canvas, w: i32, f: f32, list: &[Mark]) {
    for m in list {
        let x = (w * m.center as i32 / 1000 - w / 5) as f32;
        pointer(c, x, f * 1.19, f, m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_position_labels_keep_their_full_names_at_720p() {
        for name in [
            "烈娜塔戈拉斯克",
            "阿卡丽·真实伤害",
            "阿卡丽·K/DA",
            "甲乙丙丁戊己庚辛壬",
        ] {
            let (first, last) = split_name(name);
            assert_eq!(format!("{first}{last}"), name);
            for part in [first, last] {
                let natural = label(part, 10., Face::Body, 200.);
                let narrow = label(part, 10., Face::Body, 1280. * 0.052 - 13. * 1.04);
                assert!(natural.width() > 0.);
                assert_eq!(natural.width(), narrow.width(), "{part} lost glyphs");
            }
        }
    }

    #[test]
    fn field_cues_fit_their_independent_layers_and_preserve_the_board() -> anyhow::Result<()> {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let f = (h / 63_i32).clamp(13, 32);
            let (x, y) = (7 * f, 4 * f);
            let mut icon = tiny_skia::Pixmap::new((f * 27 / 21) as u32, (f * 27 / 21) as u32)
                .expect("valid item dimensions");
            icon.fill(tiny_skia::Color::WHITE);
            for (text, cue) in [
                ("烈娜塔戈拉斯克", BoardCue::Position),
                ("阿卡丽·真实伤害", BoardCue::Position),
                ("甲乙丙丁戊己庚辛壬", BoardCue::Position),
                ("补位", BoardCue::Position),
                ("移", BoardCue::Origin),
                ("换回 9", BoardCue::Deploy),
                ("换下", BoardCue::Deploy),
                ("上场 8", BoardCue::Deploy),
                ("买后换下", BoardCue::AfterBuy),
                ("留 3", BoardCue::Keep),
                ("推荐", BoardCue::Augment),
                ("给装", BoardCue::Equip("1".into())),
            ] {
                let landing = cue == BoardCue::Position;
                let item = matches!(cue, BoardCue::Equip(_)).then_some(&icon);
                let hint = Hint {
                    label: text.into(),
                    cue: Some(cue),
                    key: true,
                    ..Hint::default()
                };
                let mut canvas = Canvas::new(14 * f, 7 * f)?;
                paint_hint(&mut canvas, x as f32, y as f32, f as f32, w, &hint, item);
                let img = canvas.image();
                let (radius, above, below) = margins(&hint, f);
                assert!(
                    img.enumerate_pixels().all(|(u, v, pixel)| {
                        pixel[3] == 0
                            || (x - radius..x + radius).contains(&(u as i32))
                                && (y - above..y + below).contains(&(v as i32))
                    }),
                    "cropped {text} at {w}"
                );
                let focus = img.get_pixel(x as u32, y as u32);
                assert!(focus[3] > 160, "missing {text} at {w}");
                if landing {
                    assert!(focus[1] > 200);
                    // A player can still see what occupies the target cell.
                    let middle = img.get_pixel((x + f) as u32, y as u32);
                    assert!((15..65).contains(&middle[3]));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn arrows_are_distinct_without_tint_even_at_720p() -> anyhow::Result<()> {
        let mut shapes = Vec::new();
        for text in ["上场 1", "换下", "换回 3"] {
            let hint = Hint {
                label: text.into(),
                cue: Some(BoardCue::Deploy),
                ..Hint::default()
            };
            let mut canvas = Canvas::new(14, 14)?;
            badge(&hint)
                .1
                .expect("direction")
                .draw(&mut canvas, 7., 7., 13., 0xffffff);
            let shape: Vec<_> = canvas.image().pixels().map(|p| p[3] > 127).collect();
            assert!(shape.iter().filter(|p| **p).count() >= 13);
            assert!(!shapes.contains(&shape));
            shapes.push(shape);
        }
        Ok(())
    }
}
