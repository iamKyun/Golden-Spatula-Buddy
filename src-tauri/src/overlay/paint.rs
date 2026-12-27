//! Fit a single instruction and the shop pointers to the physical game client.
use super::*;
use std::rc::Rc;

const WHITE: Ink = 0xf6f8fa;
const DARK: Ink = 0x071523;

/// Shape once, then size the native window to the text. A shop refresh can
/// legitimately leave only card markers visible until the next full read.
pub(super) struct Caption {
    stage: Rc<canvas::Run>,
    line: Rc<canvas::Run>,
    pub width: i32,
    pub height: i32,
}

impl Caption {
    pub fn new(v: &View, w: i32, f: i32) -> Option<Self> {
        let next = if v.plan.ai.trim().is_empty() {
            v.plan.step.trim()
        } else {
            v.plan.ai.trim()
        };
        if next.is_empty() {
            return None;
        }
        let height = f * 2;
        let f = f as f32;
        let stage = label(&v.plan.round, 0.88 * f, true, 3.3 * f);
        let padding = 1.55 * f
            + if stage.width() > 0. {
                stage.width() + 1.18 * f
            } else {
                0.
            };
        let limit = (w as f32 * 0.217).max(f * 15.).min(f * 25.);
        let line = label(next, 0.94 * f, false, limit - padding);
        if line.width() == 0. {
            return None;
        }
        let width = (padding + line.width()).ceil() as i32;
        Some(Self {
            stage,
            line,
            width,
            height,
        })
    }
    pub fn paint(&self, c: &mut Canvas, v: &View) {
        let (w, h) = (self.width as f32, self.height as f32);
        let f = h * 0.5;
        let mut left = f * 0.775;
        c.rounded([0., 0., w, h], 0.51 * f, DARK, 219);
        if self.stage.width() > 0. {
            c.write(&self.stage, left, f, accent(&v.theme));
            let divider = (left + self.stage.width() + 0.59 * f).round();
            c.rounded([divider, 0.58 * f, divider + 1., 1.42 * f], 0.5, WHITE, 82);
            left += self.stage.width() + 1.18 * f;
        }
        c.write(
            &self.line,
            left,
            f,
            if v.plan.ai.trim().is_empty() {
                WHITE
            } else {
                0xb2ffec
            },
        );
    }
}

pub(super) fn paint_hint(c: &mut Canvas, x: f32, y: f32, f: f32, w: i32, hint: &Hint, theme: &str) {
    let run = label(
        &hint.label,
        0.76 * f,
        true,
        (w as f32 * 0.052).min(6. * f) - 0.84 * f,
    );
    if run.width() == 0. {
        return;
    }
    let half = run.width() * 0.5 + 0.42 * f;
    c.rounded(
        [x - half, y - 0.62 * f, x + half, y + 0.62 * f],
        0.30 * f,
        DARK,
        205,
    );
    c.write(
        &run,
        x - run.width() * 0.5,
        y,
        if hint.key { accent(theme) } else { WHITE },
    );
}

pub(super) fn paint_shop(c: &mut Canvas, w: i32, f: f32, list: &[Mark]) {
    for m in list {
        let x = (w * m.center as i32 / 1000 - w / 5) as f32;
        // The game already shows the name and price. Only exceptions need text.
        if !m.note.is_empty() {
            let run = label(&m.note, 0.80 * f, true, (w as f32 * 0.09).min(4. * f));
            let half = run.width() * 0.5 + 0.49 * f;
            c.rounded([x - half, 0., x + half, 1.34 * f], 0.34 * f, DARK, 238);
            c.write(&run, x - run.width() * 0.5, 0.67 * f, m.color);
            c.poly(
                &[
                    (x - 0.28 * f, 1.34 * f),
                    (x + 0.28 * f, 1.34 * f),
                    (x, 1.60 * f),
                ],
                m.color,
                255,
            );
            continue;
        }
        // High contrast on bright and dark skins, with no outline around the card.
        let s = if m.priority { f } else { f * 0.80 };
        let tip = f * 1.43;
        let chevron = |d: f32| {
            [
                (x - 0.80 * s - d, tip - 0.93 * s - d),
                (x, tip - 0.54 * s - d),
                (x + 0.80 * s + d, tip - 0.93 * s - d),
                (x + 0.80 * s + d, tip - 0.55 * s + d),
                (x, tip + d),
                (x - 0.80 * s - d, tip - 0.55 * s + d),
            ]
        };
        c.poly(&chevron((s * 0.10).max(1.4)), DARK, 238);
        c.poly(&chevron(0.), m.color, 255);
    }
}
