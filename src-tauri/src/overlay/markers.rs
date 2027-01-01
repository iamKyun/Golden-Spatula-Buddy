//! A tool proposal, an approved action and pixels actually shown are distinct.
//! The WebView can omit a proposal, never create one or change its target.
use super::{BoardCue, Canvas, Hint, Hub, Value, View, Windows, MINT};
use crate::board_mark::BoardMark;
use serde_json::json;

pub(super) struct Approved {
    pub(super) request: u64,
    serial: u64,
    mark: BoardMark,
}

impl Approved {
    fn checked(serial: u64, request: u64, data: &Value) -> Option<Self> {
        let mark = BoardMark::checked(&data["mark"])?;
        let (action, tool) = match mark {
            BoardMark::Shop { .. } => ("buy", "mark_shop"),
            BoardMark::Deploy { .. } => ("deploy", "mark_board"),
            BoardMark::Position { .. } | BoardMark::Equip { .. } => ("hold", "mark_board"),
            BoardMark::Bench { .. } => ("hold", "mark_bench"),
            BoardMark::Augment { .. } => ("augment", "mark_augment"),
        };
        (request > 0
            && data["request"] == request
            && data["error"].is_null()
            && data["test"] != true
            && data["review"]["action"] == action
            && matches!(data["review"]["marker"].as_str(), Some("model" | "linked"))
            && crate::data::list(&data["tools"])
                .iter()
                .any(|name| name == tool))
        .then_some(Self {
            serial,
            request,
            mark,
        })
    }

    pub(super) fn matches(&self, serial: u64, plan: &Value, db: &Value) -> bool {
        self.serial == serial
            && plan["markRequest"] == self.request
            && plan["fieldMarks"] == true
            && plan["manual"] == false
            && db["set"] == plan["season"]
            && (matches!(
                self.mark,
                BoardMark::Shop { .. } | BoardMark::Augment { .. }
            ) || crate::synergy::name(db, self.mark.id())
                .is_some_and(|name| plan["markName"] == name))
            && plan["rolling"] != true
            && plan["ai"].as_str().is_some_and(|s| !s.trim().is_empty())
            && BoardMark::checked(&plan["mark"]).as_ref() == Some(&self.mark)
    }
}

impl Hub {
    pub fn accept_review(&self, serial: u64, request: u64, data: &Value) {
        let mut s = self.state.lock().unwrap();
        if s.enabled && s.serial == serial {
            s.approved = Approved::checked(serial, request, data);
        }
    }
}

// A generic hold should not hide the one action the coach is pointing at.
// Names, destination and bench slot are all derived from this checked frame.
pub(super) fn instruction(
    p: &super::Plan,
    board: Option<&super::tactics::Board>,
    db: &Value,
) -> Option<String> {
    let mark = p.board_mark.as_ref()?;
    let name = crate::synergy::name(db, mark.id())?;
    Some(match mark {
        BoardMark::Bench { id } => format!("备战席 {} · 留{name}", board?.benched(id)?),
        BoardMark::Position { row, col, .. } => format!("{name}移到 {row} 排 {col} 列"),
        BoardMark::Equip { item, .. } => {
            let label = crate::data::list(&db["items"])
                .iter()
                .find(|v| v["id"] == *item)?["name"]
                .as_str()?;
            let loan = p.tactics.gear.iter().any(|g| {
                g.to == mark.id() && g.item == *item && matches!(g.mode, super::tactics::Mode::Loan)
            });
            if loan {
                format!("{name}先带{label}")
            } else {
                format!("{label}给{name}")
            }
        }
        _ => return None,
    })
}

impl Windows {
    pub(super) fn mark_visible(&self, v: &View) -> bool {
        let layer = match v.plan.board_mark {
            Some(BoardMark::Shop { .. }) => &self.shop,
            Some(_) => &self.field,
            None => return false,
        };
        !layer.hwnd.0.is_null() && unsafe { super::IsWindowVisible(layer.hwnd).as_bool() }
    }
}

pub(super) fn receipt(v: &View, serial: u64) -> Option<Value> {
    let p = &v.plan;
    let mark = p.board_mark.as_ref()?;
    let request = p.mark_request?;
    if v.combat || p.suppress_markers || p.pending_shop {
        return None;
    }
    let drawn = match mark {
        BoardMark::Shop { .. } => super::marks(v).iter().any(|m| m.selected),
        _ => p.hints.iter().any(|h| match (mark, &h.cue) {
            (BoardMark::Position { .. }, Some(BoardCue::Position))
            | (BoardMark::Bench { .. }, Some(BoardCue::Keep))
            | (BoardMark::Augment { .. }, Some(BoardCue::Augment))
            | (BoardMark::Deploy { .. }, Some(BoardCue::Deploy)) => true,
            (BoardMark::Equip { item, .. }, Some(BoardCue::Equip(id))) => item == id,
            _ => false,
        }),
    };
    drawn.then(|| json!({"serial":serial, "request":request, "mark":mark}))
}

// Only a checked move has two endpoints. A purchase preview or a future level
// must never appear to be a drag from the shop to an empty hex.
pub(super) fn endpoints(hints: &[Hint]) -> Option<(&Hint, &Hint)> {
    let start = hints.iter().find(|h| {
        h.cue == Some(BoardCue::Origin) || h.cue == Some(BoardCue::Deploy) && h.y >= 700
    })?;
    let end = hints.iter().find(|h| {
        h.cue == Some(BoardCue::Position) || h.cue == Some(BoardCue::Deploy) && h.y < 700
    })?;
    Some((start, end))
}

// Short, outlined dashes leave the terrain, units and combat effects visible.
// Draw before the badges so a line cannot cross text at either end.
pub(super) fn connect(
    c: &mut Canvas,
    hints: &[Hint],
    w: i32,
    h: i32,
    (left, top): (i32, i32),
    f: i32,
) {
    let Some((from, to)) = endpoints(hints) else {
        return;
    };
    let location = |p: &Hint| {
        (
            (w * p.x / 1000 - left) as f32,
            (h * p.y / 1000 - top) as f32,
        )
    };
    let (x, y) = location(from);
    let (u, v) = location(to);
    let d = (u - x).hypot(v - y);
    let f = f as f32;
    if d < 3.25 * f {
        return;
    }
    let (dx, dy) = ((u - x) / d, (v - y) / d);
    let pt = |a: f32, b: f32| (x + dx * a - dy * b, y + dy * a + dx * b);
    let gap = f * (1.18 + dx.abs() * 1.5);
    let tip = d - gap;
    if tip - gap < f {
        return;
    }
    let head = |s: f32| {
        [
            pt(tip + s, 0.),
            pt(tip - f * 0.78 - s, f * 0.42 + s),
            pt(tip - f * 0.57 - s, 0.),
            pt(tip - f * 0.78 - s, -f * 0.42 - s),
        ]
    };
    c.poly(&head(f * 0.10), 0x081622, 217);
    c.poly(&head(0.), MINT, 250);
    let mut t = gap;
    while t < tip - f * 1.05 {
        let end = (t + f * 0.54).min(tip - f * 0.90);
        let dash = |b| [pt(t, -b), pt(end, -b), pt(end, b), pt(t, b)];
        c.poly(&dash(0.114 * f), 0x081622, 180);
        c.poly(&dash(0.052 * f), MINT, 232);
        t += f;
    }
}
