//! The stage plate and shop badges are drawn directly into their own small DIBs.
use super::*;
use std::rc::Rc;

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

// The app's slotted spatula simplified to a legible, diagonally lit glyph.
fn spatula(c: &mut Canvas, x: f32, y: f32, u: f32) {
    let p = |a: f32, b: f32| (x + (a - b) * 0.707 * u, y + (a + b) * 0.707 * u);
    let blade = [
        p(-8., -13.),
        p(8., -13.),
        p(7., -3.),
        p(3., 1.),
        p(-3., 1.),
        p(-7., -3.),
    ];
    c.shade(&blade, 0xffedab, 0xe4992c, 255);
    c.poly(
        &[p(-8., -13.), p(8., -13.), p(7.8, -11.4), p(-7.8, -11.4)],
        0xfff1b9,
        255,
    );
    for a in [-4., 0., 4.] {
        c.poly(
            &[
                p(a - 1., -10.),
                p(a + 1., -10.),
                p(a + 1., -3.),
                p(a - 1., -3.),
            ],
            0x382610,
            241,
        );
    }
    c.shade(
        &[
            p(-1.6, 0.),
            p(1.6, 0.),
            p(1.6, 10.),
            p(2.5, 13.),
            p(0., 15.),
            p(-2.5, 13.),
            p(-1.6, 10.),
        ],
        0xffc34e,
        0xffea9c,
        255,
    );
    let (gx, gy) = p(-11., -3.);
    c.poly(
        &[
            (gx, gy - u * 3.8),
            (gx + u, gy - u),
            (gx + 3. * u, gy),
            (gx + u, gy + u),
            (gx, gy + u * 3.8),
            (gx - u, gy + u),
            (gx - 3. * u, gy),
            (gx - u, gy - u),
        ],
        PEARL,
        255,
    );
}

// A flat, chamfered rail sits beside the native round timer. Keep the glyph
// origins fixed as an action changes, even if its text grows toward the right.
fn rail(c: &mut Canvas, w: f32, mid: f32, u: f32) {
    let outline = |d: f32| {
        let l = 3. * u + d;
        let r = w - l;
        let t = 4. * u + d;
        let b = 2. * mid - t;
        let cut = (10. * u - d * 0.5).min(mid - t);
        [
            (l, t + cut),
            (l + cut, t),
            (r - cut, t),
            (r, t + cut),
            (r, b - cut),
            (r - cut, b),
            (l + cut, b),
            (l, b - cut),
        ]
    };
    let plate = outline(0.);
    c.rim(&plate, 5. * u, INK, INK, 88);
    c.shade(&plate, 0x192d40, 0x091521, 246);
    c.rim(&plate, (1.55 * u).max(1.), 0xffe0a0, 0xa67736, 240);
    c.rim(
        &outline(3. * u),
        (0.85 * u).max(0.65),
        0x81bacb,
        0x647a89,
        82,
    );
    // Catchlight along the two bevels, away from the text.
    c.poly(&diamond(41. * u, 4. * u, 28. * u, 1.4 * u), PEARL, 237);
    c.poly(
        &diamond(w - 35. * u, 2. * mid - 4. * u, 22. * u, u),
        LIGHT,
        203,
    );
}

fn spark(c: &mut Canvas, x: f32, y: f32, s: f32, ink: Ink) {
    let p = |a: f32, b: f32| (x + s * a, y + s * b);
    c.poly(
        &[
            p(0., -1.),
            p(0.24, -0.26),
            p(0.80, 0.),
            p(0.24, 0.26),
            p(0., 1.),
            p(-0.24, 0.26),
            p(-0.80, 0.),
            p(-0.24, -0.26),
        ],
        ink,
        255,
    );
}

fn crest(c: &mut Canvas, x: f32, y: f32, u: f32) {
    let p = |a: f32, b: f32| (x + u * a, y + u * b);
    let gem = [
        p(-28., 0.),
        p(-19., -17.),
        p(0., -29.),
        p(19., -17.),
        p(28., 0.),
        p(19., 17.),
        p(0., 29.),
        p(-19., 17.),
    ];
    c.shade(&gem, 0x43637a, 0x122335, 255);
    c.rim(&gem, 1.5 * u, 0xffefb1, 0xc99042, 255);
    c.pill(
        [x - 21.5 * u, y, 43. * u, 21.5 * u],
        [0x254355, 0x0d1b2b],
        [0x8c7855, 0xb18a4c],
        u,
    );
    c.poly(&diamond(x, y - 25. * u, 3. * u, 3.8 * u), PEARL, 255);
    c.poly(&diamond(x, y + 25. * u, 3. * u, 3.8 * u), LIGHT, 255);
    spatula(c, x - u, y + u, 1.33 * u);
}

// The numeric label still says whether this is an estimate or a task reading.
// Filling all nine segments never asserts that the champion has unlocked.
fn traits(c: &mut Canvas, right: f32, y: f32, u: f32, count: u8, ink: Ink) {
    for n in 0..9 {
        let x = right - f32::from(9 - n) * 9. * u;
        let p = |a: f32, b: f32| (x + u * a, y + u * b);
        let facet = [p(0., 4.), p(2., -4.), p(8., -4.), p(6., 4.)];
        if n < count {
            c.shade(&facet, 0xfff1c2, ink, 252);
        } else {
            c.poly(&facet, 0x496073, 255);
        }
    }
}

pub(super) struct Caption {
    stage: Rc<canvas::Run>,
    heading: Rc<canvas::Run>,
    line: Rc<canvas::Run>,
    incoming: Option<Rc<canvas::Run>>,
    scale: f32,
    pub width: i32,
    pub height: i32,
}
impl Caption {
    fn start(stage: f32, stacked: bool, u: f32) -> f32 {
        if stacked {
            78. * u
        } else if stage > 0. {
            stage + 63. * u
        } else {
            46. * u
        }
    }
    pub fn new(v: &View, w: i32, f: i32) -> Option<Self> {
        let stacked = !v.plan.heading.trim().is_empty();
        let next = [&v.plan.ai, &v.plan.step, &v.plan.watch]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .or_else(|| stacked.then_some("核对本轮局势…"))?;
        let u = f as f32 / 22.;
        let height = if stacked {
            (80. * u).round() as i32
        } else {
            f * 2
        };
        let stage = if v.strip.pc || stacked {
            Rc::default()
        } else {
            label(&v.plan.round, 19. * u, Face::Body, 71. * u)
        };
        let padding =
            Self::start(stage.width(), stacked, u) + if stacked { 23. * u } else { 18. * u };
        let limit = (w as f32 * 0.217).clamp(330. * u, 550. * u);
        let extra = if v.plan.traits.is_some() {
            96. * u
        } else if !v.plan.ai.trim().is_empty() && stacked {
            38. * u
        } else {
            0.
        };
        let heading = label(
            &v.plan.heading,
            17. * u,
            Face::Body,
            limit - padding - extra,
        );
        let size = if stacked { 25. * u } else { 22. * u };
        let budget = limit - padding;
        // Split only a confirmed, current one-for-one transfer. Never infer a
        // replacement from an arbitrary coach sentence or a fresh shop.
        let pair = next.split_once('，').filter(|(a, b)| {
            v.plan.transfer && a.starts_with('下') && b.starts_with('上') && stacked
        });
        let (line, incoming) = if let Some((out, into)) = pair {
            let left = label(out, size, Face::Action, budget);
            let right = label(into, size, Face::Action, budget);
            if left.width() + right.width() + 30. * u <= budget && right.width() > 0. {
                (left, Some(right))
            } else {
                (label(next, size, Face::Action, budget), None)
            }
        } else {
            (label(next, size, Face::Action, budget), None)
        };
        if line.width() == 0. {
            return None;
        }
        let measure = line.width() + incoming.as_ref().map_or(0., |s| s.width() + 30. * u);
        let width = (padding + measure.max(heading.width() + extra))
            .max(if stacked { 312. * u } else { 96. * u })
            .ceil() as i32;
        Some(Self {
            stage,
            heading,
            line,
            incoming,
            width,
            height,
            scale: u,
        })
    }
    pub fn paint(&self, c: &mut Canvas, v: &View) {
        let (w, mid, u) = (self.width as f32, self.height as f32 * 0.5, self.scale);
        let stacked = self.heading.width() > 0.;
        let ink = accent(&v.theme);
        let ai = !v.plan.ai.trim().is_empty();
        let start = Self::start(self.stage.width(), stacked, u);
        rail(c, w, mid, u);
        if stacked {
            crest(c, 40. * u, mid, u);
            let y = mid - 14. * u;
            c.write(&self.heading, start, y, ink);
            if let Some(n) = v.plan.traits {
                traits(c, w - 22. * u, y, u, n, ink);
            }
        } else {
            spatula(c, 24. * u, mid + u, 1.05 * u);
            if self.stage.width() > 0. {
                c.write(&self.stage, 45. * u, mid, ink);
                c.poly(&diamond(start - 9. * u, mid, 1.3 * u, 9. * u), LIGHT, 175);
            }
        }
        if ai {
            let (x, y) = if stacked && v.plan.traits.is_none() {
                (w - 32. * u, mid - 14. * u)
            } else if stacked {
                (57. * u, mid + 15. * u)
            } else {
                (w - 11. * u, mid)
            };
            spark(c, x, y, 8. * u, MINT);
            spark(c, x + 7. * u, y - 5. * u, 3.7 * u, 0xd9fffa);
        }
        let y = if stacked { mid + 12. * u } else { mid };
        if let Some(into) = &self.incoming {
            c.write(&self.line, start, y, 0xffc69e);
            let x = start + self.line.width();
            let p = |a: f32, b: f32| (x + a * u, y + b * u);
            c.poly(
                &[
                    p(10., -7.),
                    p(14., -7.),
                    p(21., 0.),
                    p(14., 7.),
                    p(10., 7.),
                    p(16., 0.),
                ],
                LIGHT,
                220,
            );
            c.write(into, x + 30. * u, y, 0xaaf7dc);
        } else {
            c.write(&self.line, start, y + 1.4 * u, INK);
            c.write(&self.line, start, y, if ai { 0xe2fffc } else { 0xfff9ed });
        }
    }
}

pub(super) fn paint_hint(c: &mut Canvas, x: f32, y: f32, f: f32, w: i32, hint: &Hint, theme: &str) {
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
        "上场" => 0x97ffdb,
        "解锁" => LIGHT,
        _ if hint.key => accent(theme),
        _ => 0xe4eaf4,
    };
    let shape = plate(x, y, run.width() * 0.5 + 0.61 * f, 0.67 * f, 0.32 * f);
    c.rim(&shape, (0.18 * f).max(2.), INK, INK, 158);
    c.shade(&shape, 0x1e364b, 0x091624, 246);
    c.rim(
        &shape,
        (0.06 * f).max(1.),
        tint,
        if hint.key { 0x699991 } else { BRASS },
        231,
    );
    c.write(&run, x - run.width() * 0.5, y, tint);
    // A bench tag sits at the feet and points up. A board tag points down.
    let d = if hint.y >= 700 { -1. } else { 1. };
    c.poly(&diamond(x, y + 0.67 * f * d, 0.21 * f, 0.23 * f), tint, 255);
}

// Primary targets have two gold vanes. The mint cut stone stays plain and
// narrower, so priority is recognizable even when the theme is also green.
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
}
pub(super) fn paint_shop(c: &mut Canvas, w: i32, f: f32, list: &[Mark]) {
    for m in list {
        let x = (w * m.center as i32 / 1000 - w / 5) as f32;
        let tip = f * 1.19;
        if m.note.is_empty() {
            pointer(c, x, tip, f, m);
        } else {
            let run = label(
                &m.note,
                0.76 * f,
                Face::Body,
                (w as f32 * 0.084).min(3.6 * f),
            );
            if run.width() == 0. {
                continue;
            }
            let mid = 0.57 * f;
            let shape = plate(x, mid, run.width() * 0.5 + 0.62 * f, 0.50 * f, 0.27 * f);
            c.shade(&shape, 0x1d3448, 0x09131f, 250);
            c.rim(&shape, (f * 0.06).max(1.), m.color, BRASS, 246);
            c.write(&run, x - run.width() * 0.5, mid, m.color);
            c.poly(
                &[
                    (x - 0.26 * f, mid + 0.48 * f),
                    (x + 0.26 * f, mid + 0.48 * f),
                    (x, tip),
                ],
                m.color,
                255,
            );
        }
    }
}
