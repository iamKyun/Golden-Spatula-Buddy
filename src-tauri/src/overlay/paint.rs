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
    let y = if hint.cue == Some(BoardCue::Position) {
        // Keep the landing cell visible through a small, hollow hexagon.
        let ring = plate(x, y, 1.52 * f, 0.77 * f, 0.73 * f);
        c.rim(&ring, 0.23 * f, INK, INK, 164);
        c.rim(&ring, 0.1 * f, 0xb6fff0, 0x55ecd0, 242);
        c.poly(&diamond(x, y, 0.23 * f, 0.16 * f), 0x94ffe3, 255);
        y - 1.6 * f
    } else {
        y
    };
    let run = label(
        &hint.label,
        0.82 * f,
        Face::Body,
        (w as f32 * 0.052).min(6. * f) - 1.30 * f,
    );
    if run.width() == 0. {
        return;
    }
    let tint = match hint.label.as_str() {
        "换下" => 0xffb4a1,
        _ if matches!(hint.cue, Some(BoardCue::AfterBuy | BoardCue::AfterLevel)) => LIGHT,
        _ if hint.cue.is_some() => 0x94ffe3,
        "上场" => 0x97ffdb,
        "解锁" => LIGHT,
        _ if hint.key => PRIORITY,
        _ => 0xe4eaf4,
    };
    let shape = plate(x, y, run.width() * 0.5 + 0.61 * f, 0.67 * f, 0.32 * f);
    c.rim(&shape, (0.18 * f).max(2.), INK, INK, 158);
    c.shade(&shape, 0x393a3c, 0x1b1b1d, 246);
    c.rim(
        &shape,
        (0.06 * f).max(1.),
        tint,
        if hint.key { 0x699991 } else { BRASS },
        231,
    );
    c.write(&run, x - run.width() * 0.5, y, tint);
    // A bench tag sits at the feet and points up. A board tag points down.
    let d = if hint.y >= 700 || hint.cue.is_some() && hint.cue != Some(BoardCue::Position) {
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
