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

pub(super) struct Caption {
    stage: Rc<canvas::Run>,
    heading: Rc<canvas::Run>,
    line: Rc<canvas::Run>,
    pub width: i32,
    pub height: i32,
}
impl Caption {
    fn start(stage: f32, f: f32) -> f32 {
        if stage > 0. {
            stage + f * 3.32
        } else {
            f * 2.24
        }
    }
    pub fn new(v: &View, w: i32, f: i32) -> Option<Self> {
        let stacked = !v.plan.heading.trim().is_empty();
        let next = [&v.plan.ai, &v.plan.step, &v.plan.watch]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .or_else(|| stacked.then_some("核对本轮局势…"))?;
        let height = f * if stacked { 3 } else { 2 };
        let f = f as f32;
        // The native PC rail already displays the round beside our badge.
        let stage = if v.strip.pc || stacked {
            Rc::default()
        } else {
            label(&v.plan.round, 0.90 * f, true, 3.3 * f)
        };
        let padding = Self::start(stage.width(), f)
            + f * if v.plan.ai.trim().is_empty() {
                0.90
            } else {
                1.45
            };
        let limit = (w as f32 * 0.217).max(f * 15.).min(f * 25.);
        let heading = if stacked {
            label(&v.plan.heading, 0.79 * f, true, limit - padding)
        } else {
            Rc::default()
        };
        let line = label(
            next,
            if v.strip.pc && !stacked { f } else { 0.94 * f },
            true,
            limit - padding,
        );
        if line.width() == 0. {
            return None;
        }
        let width = (padding + line.width().max(heading.width()))
            .max(4.3 * f)
            .ceil() as i32;
        Some(Self {
            stage,
            heading,
            line,
            width,
            height,
        })
    }
    pub fn paint(&self, c: &mut Canvas, v: &View) {
        let (w, mid) = (self.width as f32, self.height as f32 * 0.5);
        let stacked = self.heading.width() > 0.;
        let f = if stacked {
            self.height as f32 / 3.
        } else {
            mid
        };
        let u = f / 22.;
        let ink = accent(&v.theme);
        let ai = !v.plan.ai.trim().is_empty();
        let start = Self::start(self.stage.width(), f);
        // PC uses a round stage rail with inset tokens and a thin metal edge.
        c.pill(
            [2. * u, mid, w - 4. * u, mid - 2. * u],
            [0x282b3a, 0x10111c],
            [0xe5d9b8, 0x81715a],
            (1.35 * u).max(1.),
        );
        c.pill(
            [6. * u, mid, 32. * u, 16. * u],
            [0x403422, 0x171622],
            [ink, BRASS],
            (1.20 * u).max(1.),
        );
        spatula(c, f, mid + u, 0.83 * u);
        if self.stage.width() > 0. {
            c.write(&self.stage, 47. * u, f, ink);
            let x = start - 13. * u;
            c.poly(&diamond(x, f, 0.95 * u, 14. * u), LIGHT, 160);
            c.poly(&diamond(x, f, 2.6 * u, 3.4 * u), LIGHT, 248);
        }
        if stacked {
            c.write(&self.heading, start, mid - 11.5 * u, ink);
        }
        c.write(
            &self.line,
            start,
            if stacked { mid + 10. * u } else { mid },
            if ai { 0xd0f8ff } else { PEARL },
        );
        if ai {
            let x = w - 16. * u;
            c.poly(&diamond(x, mid, 2.8 * u, 6.4 * u), MINT, 252);
            c.poly(&diamond(x, mid, 5.1 * u, 1.9 * u), MINT, 252);
        }
    }
}

pub(super) fn paint_hint(c: &mut Canvas, x: f32, y: f32, f: f32, w: i32, hint: &Hint, theme: &str) {
    let run = label(
        &hint.label,
        0.75 * f,
        true,
        (w as f32 * 0.052).min(6. * f) - 1.30 * f,
    );
    if run.width() == 0. {
        return;
    }
    let tint = if hint.key { accent(theme) } else { 0xe7ded0 };
    let shape = plate(x, y, run.width() * 0.5 + 0.58 * f, 0.61 * f, 0.33 * f);
    c.shade(&shape, 0x25293a, 0x10111d, 227);
    c.rim(&shape, (0.055 * f).max(1.), tint, BRASS, 202);
    c.write(&run, x - run.width() * 0.5, y, tint);
    c.poly(
        &[
            (x - 0.18 * f, y + 0.60 * f),
            (x + 0.18 * f, y + 0.60 * f),
            (x, y + 0.80 * f),
        ],
        tint,
        255,
    );
}

// Primary targets have two gold vanes. The mint cut stone stays plain and
// narrower, so priority is recognizable even when the theme is also green.
fn pointer(c: &mut Canvas, x: f32, tip: f32, f: f32, m: &Mark) {
    let u = f / 22. * if m.priority { 0.76 } else { 0.64 };
    let p = |a: f32, b: f32| (x + a * u, tip + b * u);
    if m.priority {
        for d in [-1., 1.] {
            let wing = [
                p(d * 9., -19.),
                p(d * 37., -23.),
                p(d * 29., -15.),
                p(d * 15., -13.),
                p(d * 22., -12.),
                p(d * 17., -7.),
                p(d * 8., -7.),
            ];
            c.rim(&wing, 3. * u, INK, INK, 225);
            c.shade(&wing, 0xffebae, 0xbc7c27, 255);
            c.poly(
                &[wing[0], wing[1], p(25. * d, -19.), p(11. * d, -16.)],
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
            let run = label(&m.note, 0.74 * f, true, (w as f32 * 0.084).min(3.6 * f));
            if run.width() == 0. {
                continue;
            }
            let mid = 0.57 * f;
            let shape = plate(x, mid, run.width() * 0.5 + 0.62 * f, 0.50 * f, 0.27 * f);
            c.shade(&shape, 0x242736, 0x10111c, 248);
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
