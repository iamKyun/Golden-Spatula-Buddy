//! HUD geometry in client pixels. Only the art changes with the selected accent.
use super::*;
const WHITE: Ink = 0xfff8e7;
const DARK: Ink = 0x040f1d;
type Point = (f32, f32);

fn cut(l: f32, t: f32, r: f32, b: f32, d: f32) -> [Point; 8] {
    [
        (l + d, t),
        (r - d, t),
        (r, t + d),
        (r, b - d),
        (r - d, b),
        (l + d, b),
        (l, b - d),
        (l, t + d),
    ]
}
fn gem(x: f32, y: f32, r: f32) -> [Point; 4] {
    [(x, y - r), (x + r, y), (x, y + r), (x - r, y)]
}
fn spark(c: &mut Canvas, x: f32, y: f32, r: f32, ink: Ink) {
    let d = r * 0.28;
    c.poly(
        &[
            (x, y - r),
            (x + d, y - d),
            (x + r, y),
            (x + d, y + d),
            (x, y + r),
            (x - d, y + d),
            (x - r, y),
            (x - d, y - d),
        ],
        ink,
        255,
    );
}

// A slotted golden spatula, with separate lit and shaded facets.
fn crest(c: &mut Canvas, x: f32, y: f32, f: f32, ink: Ink) {
    let u = f / 24.;
    let p = |a: f32, b: f32| (x + u * (a - b) * 0.707, y + u * (a + b) * 0.707);
    let rim = gem(x, y, 1.39 * f);
    c.poly(&rim, ink, 22);
    c.stroke(&rim, true, 1.1 * u, ink, 130);
    c.shade(
        &[
            p(-11., -18.),
            p(11., -18.),
            p(11., -4.),
            p(6., 2.),
            p(-6., 2.),
            p(-11., -4.),
        ],
        0xffedac,
        0xf59d21,
        255,
    );
    for a in [-6., 0., 6.] {
        c.line(&[p(a, -15.), p(a, -4.)], 2.8 * u, 0x4c3219, 255);
    }
    c.line(&[p(0., 1.), p(0., 18.)], 4. * u, 0xffce66, 255);
    let (hx, hy) = p(0., 17.);
    c.poly(&gem(hx, hy, 4.5 * u), 0xffbe46, 255);
    c.poly(&gem(hx, hy, 1.8 * u), DARK, 255);
    spark(c, x - 13. * u, y - 10. * u, 4.8 * u, WHITE);
}

fn action(v: &View) -> &str {
    if v.plan.ai.trim().is_empty() {
        v.plan.step.trim()
    } else {
        v.plan.ai.trim()
    }
}
pub(super) fn top_height(f: i32, v: &View) -> i32 {
    if action(v).is_empty() {
        f * 27 / 10
    } else {
        f * 44 / 10
    }
}
pub(super) fn paint_top(c: &mut Canvas, f: f32, v: &View) {
    let (w, h) = (c.w as f32, c.h as f32);
    let ink = accent(&v.theme);
    let mid = h * 0.5;
    let r = w - 0.24 * f;
    let edge = cut(0.24 * f, 0.20 * f, r, h - 0.24 * f, 0.53 * f);
    c.stroke(&edge, true, 0.36 * f, DARK, 48);
    c.stroke(&edge, true, 0.18 * f, DARK, 100);
    c.shade(&edge, 0x183444, 0x071221, 238);
    c.stroke(&edge, true, (f * 0.052).max(1.), ink, 167);
    c.line(
        &[(0.84 * f, 0.20 * f), (3.85 * f, 0.20 * f)],
        0.105 * f,
        ink,
        245,
    );
    c.line(
        &[(r - 1.92 * f, h - 0.24 * f), (r - 0.68 * f, h - 0.24 * f)],
        0.09 * f,
        ink,
        230,
    );

    let next = action(v);
    let mut left = 1.03 * f;
    let mut cy = mid;
    if !next.is_empty() {
        crest(c, 2.15 * f, mid, f, ink);
        left = 4.12 * f;
        cy -= 0.75 * f;
    }
    let right = r - 0.78 * f;
    let stage = label(&v.plan.round, 0.9 * f, true, 3.3 * f);
    let mut x = left;
    if stage.width() > 0. {
        c.write(&stage, x, cy, ink);
        x += stage.width() + 0.56 * f;
        c.poly(&gem(x, cy, 0.13 * f), ink, 212);
        x += 0.56 * f;
    }
    let title = label(&v.plan.title, f, true, (right - x) * 0.72);
    c.write(&title, x, cy, WHITE);
    let aim = if v.combat { "战斗中" } else { &v.plan.aim };
    let hint = label(aim, f * 0.8, false, right - x - title.width() - 0.62 * f);
    c.write(&hint, right - hint.width(), cy, 0xb6d6de);
    if !next.is_empty() {
        let y = mid + 0.72 * f;
        let ai = !v.plan.ai.trim().is_empty();
        if ai {
            spark(c, left + 0.32 * f, y + 0.06 * f, 0.37 * f, MINT);
            spark(c, left + 0.68 * f, y - 0.27 * f, 0.16 * f, MINT);
            left += 1.12 * f;
        }
        let line = label(next, f * 0.94, false, right - left);
        c.write(&line, left, y, if ai { 0xabffeb } else { 0xe3eff2 });
    }
}

pub(super) fn paint_hint(c: &mut Canvas, x: f32, y: f32, f: f32, w: i32, hint: &Hint, theme: &str) {
    let ink = if hint.key { accent(theme) } else { MINT };
    let half = (w as f32 * 0.026).min(3. * f);
    let run = label(&hint.label, f * 0.76, true, 2. * half - 0.94 * f);
    if run.width() == 0. {
        return;
    }
    let l = run.width() * 0.5;
    let shape = cut(
        x - l - f * 0.46,
        y - f * 0.65,
        x + l + f * 0.46,
        y + f * 0.65,
        f * 0.28,
    );
    c.poly(&shape, DARK, 224);
    c.stroke(&shape, true, 1., ink, 172);
    c.write(&run, x - l, y, if hint.key { ink } else { WHITE });
    c.poly(
        &[
            (x - 0.20 * f, y + 0.64 * f),
            (x + 0.20 * f, y + 0.64 * f),
            (x, y + 0.84 * f),
        ],
        ink,
        255,
    );
}

pub(super) fn paint_shop(c: &mut Canvas, w: i32, f: f32, v: &View, list: &[Mark<'_>]) {
    let radius = w as f32 * if v.strip.pc { 0.050 } else { 0.058 };
    let cy = f.min(c.h as f32 * 0.23);
    let end = c.h as f32 * if v.strip.pc { 0.966 } else { 0.915 };
    let top = if v.strip.pc { cy } else { c.h as f32 * 0.045 };
    for m in list {
        let x = (w * m.center as i32 / 1000 - w / 5) as f32;
        let ink = m.color;
        // Leave the portrait and in-game text entirely uncovered.
        let d = f.min(radius * 0.25);
        for sx in [-1., 1.] {
            let l = x + sx * radius;
            for (y, sy) in [(top, 1.), (end, -1.)] {
                let path = [
                    (l - sx * d * 1.38, y),
                    (l - sx * d * 0.24, y),
                    (l, y + sy * d * 0.24),
                    (l, y + sy * d * 1.38),
                ];
                c.line(&path, (d * 0.34).max(4.6), DARK, 205);
                c.line(&path, (d * 0.19).max(2.4), ink, 255);
                c.line(&path[1..3], (d * 0.11).max(1.2), WHITE, 235);
            }
        }
        let unit = f.min(radius * 0.22);
        let cost = label(&m.cost, unit * 0.82, true, radius * 0.57);
        let name = label(
            m.name,
            unit * 0.90,
            true,
            2. * radius - cost.width() - 3.80 * unit,
        );
        let icon = if m.priority { 1.32 * unit } else { 0. };
        let gap = if name.width() > 0. { 1.02 * unit } else { 0. };
        let half = (icon + name.width() + gap + cost.width() + 1.32 * unit) * 0.5;
        let b = cy + unit * 0.79;
        let tag = cut(x - half, cy - unit * 0.79, x + half, b, unit * 0.38);
        c.stroke(&tag, true, unit * 0.22, DARK, 162);
        c.shade(&tag, 0x152f40, 0x061422, 249);
        c.stroke(&tag, true, (unit * 0.066).max(1.), ink, 240);
        c.poly(
            &[
                (x - 0.28 * unit, b),
                (x + 0.28 * unit, b),
                (x, b + 0.24 * unit),
            ],
            ink,
            255,
        );
        let mut left = x - half + unit * 0.66;
        if m.priority {
            spark(c, left + unit * 0.43, cy, unit * 0.50, ink);
            left += icon;
        }
        if name.width() > 0. {
            c.write(&name, left, cy, WHITE);
            let sep = left + name.width() + gap * 0.5;
            c.line(
                &[(sep, cy - 0.34 * unit), (sep, cy + 0.34 * unit)],
                1.,
                ink,
                126,
            );
        }
        c.write(&cost, x + half - unit * 0.66 - cost.width(), cy, ink);
    }
}
