//! One verified suggestion per decision, shared by every overlay tool.
//! Only game names are accepted from the model. The observed board supplies
//! the original offer slot, the bench position and all screen coordinates.
use super::{json, list, text, tool, BoardMark, DynamicTool, Proposal, Snapshot, Trace, Value};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Board,
    Shop,
    Augment,
    Bench,
}

pub(super) fn register(
    kind: Kind,
    trace: &Trace,
    snapshot: &Arc<Snapshot>,
    pending: &Arc<Mutex<Proposal>>,
) -> Result<DynamicTool> {
    let hero = || {
        json!({"type":"object","required":["hero"],"properties":{
        "hero":{"type":"string","maxLength":32}},"additionalProperties":false})
    };
    let (name, description, schema) = match kind {
        Kind::Board => (
            "mark_board",
            "标一组棋盘或备战席动作。只选棋盘标记中的完整弈子名。deploy 只填上场弈子，自动关联场上换下者，解锁后换回同样使用。position 填 row 和 col，equip 填装备全名 item。最终动作校验通过后显示，AI 置顶按玩家设置配合换人、换回、站位或装备提示音。",
            json!({"type":"object","required":["kind","hero"],"additionalProperties":false,"properties":{
                "kind":{"type":"string","enum":["position","equip","deploy"]},
                "hero":{"type":"string","maxLength":32},"row":{"type":"integer","minimum":1,"maximum":4},
                "col":{"type":"integer","minimum":1,"maximum":7},"item":{"type":"string","maxLength":40}}}),
        ),
        Kind::Shop => (
            "mark_shop",
            "在本轮商店标出要买的牌，只填 shop 候选的弈子原名。最终 buy 同一张牌时才显示。可一步完成任务时联动标出买后换下者，买到后另行核对备战席。AI 置顶按玩家设置配合买牌提示音。",
            hero(),
        ),
        Kind::Bench => (
            "mark_bench",
            "留住一张已核对的备战席弈子，只填 bench 候选的 hero 全名。最终 hold 后显示「留」，不指示购买、上场或卖出。",
            hero(),
        ),
        Kind::Augment => (
            "mark_augment",
            "在强化选择界面标出一项。只填 augment 候选全名，原始位置由本机核对。最终 augment 同一项才显示，不能确认已选。",
            json!({"type":"object","required":["augment"],"properties":{
                "augment":{"type":"string","maxLength":64}},"additionalProperties":false}),
        ),
    };
    let snapshot = snapshot.clone();
    let pending = pending.clone();
    tool(trace, name, description, schema, move |args| {
        let mut proposal = pending.lock().unwrap();
        let checked = match kind {
            Kind::Board => snapshot.marker(args),
            _ => snapshot.named_marker(kind, args),
        };
        // Repeating one proposal is idempotent. A second valid but different
        // proposal, even from another tool in a parallel batch, voids both.
        if matches!(*proposal, Proposal::Conflict)
            || matches!((&*proposal, &checked), (Proposal::Candidate(old), Ok(new)) if old != new)
        {
            *proposal = Proposal::Conflict;
            return json!({"valid":false,"error":"这一轮有不同的标记提案，已撤销标记"});
        }
        match checked {
            Ok(m) => {
                let name = snapshot.mark_name(&m);
                *proposal = Proposal::Candidate(m);
                json!({"valid":true,"待标记":name,"状态":"最终动作一致后显示"})
            }
            Err(e) => {
                *proposal = Proposal::Rejected;
                json!({"valid":false,"error":e.to_string()})
            }
        }
    })
}

impl Snapshot {
    pub(super) fn mark_name(&self, m: &BoardMark) -> &str {
        match m {
            BoardMark::Augment { id, .. } => text(&self.db["hex"][id]),
            _ => self.name(m.id()),
        }
    }

    // Some augments share a name across grades. Only collisions among the
    // current choices are ambiguous. Never compact an unreadable middle slot.
    pub(super) fn choice_slot(&self, name: &str) -> Option<u8> {
        if name.trim().is_empty() || self.b.choices.len() > 3 {
            return None;
        }
        let mut slots = self
            .b
            .choices
            .iter()
            .enumerate()
            .filter(|(_, id)| !id.is_empty() && self.db["hex"][id] == name);
        let (i, _) = slots.next()?;
        slots.next().is_none().then_some((i + 1) as u8)
    }

    fn keep_on_bench(&self, id: &str) -> bool {
        let b = &self.b;
        if b.deployment.is_some()
            || !b.sequence.is_empty()
            || self.solving()
            || self.exclusive(id)
            || !b.units.iter().any(|u| u == id)
            || b.bench_count
                .is_some_and(|n| n == 0 || n > 9 || n < b.pieces.iter().filter(|p| p.1).count())
        {
            return false;
        }
        let mut places = b.pieces.iter().filter(|p| p.0 == id);
        matches!(places.next(), Some((_, true, Some(1..=3))))
            && places.next().is_none()
            && (b.protected_ids.iter().any(|key| key == id)
                || list(&self.target_comp()["heroes"])
                    .iter()
                    .any(|u| u["heroId"] == id && u["heroType"].as_u64().unwrap_or_default() == 0)
                || self.transition_member(id))
    }

    fn named_marker(&self, kind: Kind, args: Value) -> Result<BoardMark> {
        let key = if matches!(kind, Kind::Augment) {
            "augment"
        } else {
            "hero"
        };
        let name = text(&args[key]);
        ensure!(
            args.as_object().is_some_and(|o| o.len() == 1) && !name.is_empty(),
            "只填本轮候选全名"
        );
        let matches_kind = |m: &BoardMark| {
            matches!(
                (kind, m),
                (Kind::Bench, BoardMark::Bench { .. })
                    | (Kind::Shop, BoardMark::Shop { .. })
                    | (Kind::Augment, BoardMark::Augment { .. })
            )
        };
        let mut options = self
            .marker_options()
            .into_iter()
            .filter(|m| matches_kind(m) && self.mark_name(m) == name);
        let selected = options.next().context("只可标记本轮已核对的对应候选")?;
        ensure!(options.all(|other| other == selected), "标记目标有歧义");
        Ok(selected)
    }

    pub(super) fn marker_options(&self) -> Vec<BoardMark> {
        let b = &self.b;
        if b.round.is_empty()
            || b.plans.is_some()
            || b.timing.as_ref().is_some_and(|t| t.pair_reserve.is_some())
            || !b.swap.is_empty()
            || b.marks.len() > 16
        {
            return vec![];
        }
        // The three-choice screen takes over the board. Preserve holes and
        // reject out-of-order claims even if a known ID appears elsewhere.
        if b.choices.iter().any(|id| !id.is_empty()) {
            if b.choices.len() != 3
                || b.recovery.is_some()
                || b.choices
                    .iter()
                    .filter(|id| !id.is_empty() && !text(&self.db["hex"][id]).is_empty())
                    .count()
                    < 2
            {
                return Vec::new();
            }
            return b
                .marks
                .iter()
                .filter(|m| match m {
                    BoardMark::Augment { id, slot } => {
                        let name = text(&self.db["hex"][id]);
                        self.choice_slot(name) == Some(*slot)
                            && b.choices[usize::from(*slot) - 1] == *id
                    }
                    _ => false,
                })
                .cloned()
                .collect();
        }
        let deployed = |id: &str| {
            let mut locations = b.pieces.iter().filter(|p| p.0 == id);
            matches!(locations.next(), Some((_, false, Some(1..=3))))
                && locations.next().is_none()
                && b.units.iter().any(|u| u == id)
                && !b
                    .deployment
                    .as_ref()
                    .is_some_and(|(_, off)| off.as_deref() == Some(id))
        };
        // Preserve assignment priority across all candidates, even when the
        // model requests only the last recipient. Parts are not finished items.
        let mut inventory: Vec<_> = b.items.iter().collect();
        b.marks
            .iter()
            .filter(|m| {
                if self.name(m.id()).is_empty()
                    || b.recovery.is_some() && !matches!(m, BoardMark::Deploy { .. })
                {
                    return false;
                }
                match m {
                    BoardMark::Position { id, row, col } => {
                        deployed(id)
                            && ((*row, *col) == (0, 0) || BoardMark::cell(*row, *col).is_some())
                            && (list(&self.target_comp()["heroes"]).iter().any(|h| {
                                h["heroId"] == *id
                                    && h["heroType"].as_u64().unwrap_or_default() == 0
                            }) || self.b.formation.as_ref().is_some_and(|f| {
                                f.slots.iter().any(|p| {
                                    p.0 == *id && p.1 == *row && (p.2 == *col || 8 - p.2 == *col)
                                })
                            }))
                    }
                    BoardMark::Equip { id, item } => {
                        if !deployed(id) || text(&self.by_id("items", item)["name"]).is_empty() {
                            return false;
                        }
                        let Some(i) = inventory.iter().position(|held| *held == item) else {
                            return false;
                        };
                        inventory.swap_remove(i);
                        true
                    }
                    BoardMark::Deploy { id, off } => {
                        b.deployment.as_ref().is_some_and(|(add, remove)| {
                            add == id && remove.as_deref().unwrap_or("") == off
                        }) && self.deployment().is_some()
                    }
                    BoardMark::Shop { id } => self.shop_targets().any(|k| k == id),
                    BoardMark::Bench { id } => self.keep_on_bench(id),
                    BoardMark::Augment { .. } => false,
                }
            })
            .cloned()
            .collect()
    }
    pub(super) fn marker_facts(&self) -> Value {
        let options: Vec<_> = self
            .marker_options()
            .into_iter()
            .map(|m| {
                let hero = self.mark_name(&m);
                match &m {
                    BoardMark::Augment { slot, .. } => {
                        json!({"kind":"augment","augment":hero,"原位":slot,"工具":"mark_augment"})
                    }
                    BoardMark::Bench { .. } => {
                        json!({"kind":"bench","hero":hero,"操作":"留在备战席","工具":"mark_bench"})
                    }
                    BoardMark::Position { row, col, .. } => {
                        json!({"kind":"position","hero":hero,"参考排":row,"参考列":col})
                    }
                    BoardMark::Equip { item, .. } => {
                        json!({"kind":"equip","hero":hero,"item":self.by_id("items",item)["name"]})
                    }
                    BoardMark::Deploy { off, .. } => {
                        let back = self.b.recovery.is_some() || self.smeech_active() && self.available("7552");
                        json!({"kind":"deploy","hero":hero,"换下":self.name(off),"工具":"mark_board",
                            "阶段":if back {"解锁后换回"} else if self.solving() {"临时上场"} else {"上场"}})
                    }
                    BoardMark::Shop { id } => {
                        let mut option = json!({"kind":"shop","hero":hero,"工具":"mark_shop"});
                        if let Some(p) = self.projection().filter(|p| self.solving() && p.after.len() >= 9
                            && p.missing == [id.as_str()] && p.bench.is_empty() && p.removed.len() == 1) {
                            option["买后换下"] = json!(self.name(p.removed[0]));
                        }
                        option
                    }
                }
            })
            .collect();
        if options.is_empty() {
            return Value::Null;
        }
        let side = match self.b.pressure_side {
            -1 => "左",
            1 => "右",
            _ => "未知",
        };
        let occupied: Vec<_> = self
            .b
            .occupied
            .iter()
            .filter(|(r, c)| BoardMark::cell(*r, *c).is_some())
            .take(28)
            .collect();
        json!({"近期侦察主力偏侧":side,"估计已占格_排列":occupied,"可选":options})
    }
    fn marker(&self, args: Value) -> Result<BoardMark> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Request {
            kind: String,
            hero: String,
            row: Option<u8>,
            col: Option<u8>,
            item: Option<String>,
        }
        let a: Request = serde_json::from_value(args).context("标记参数无效")?;
        let options = self.marker_options();
        let reserved = |id: &str, r, c| {
            self.b.occupied.contains(&(r, c))
                || options.iter().any(|m| match m {
                    BoardMark::Position {
                        id: other,
                        row,
                        col,
                    } => other != id && (*row, *col) == (r, c),
                    _ => false,
                })
        };
        let mut matched = options
            .iter()
            .filter(|m| self.name(m.id()) == a.hero)
            .filter_map(
                |m| match (m, a.kind.as_str(), a.row, a.col, a.item.as_deref()) {
                    (BoardMark::Position { id, row, .. }, "position", Some(r), Some(c), None) => {
                        BoardMark::cell(r, c)?;
                        if (*row != 0 && *row != r) || reserved(id, r, c) {
                            return None;
                        }
                        Some(BoardMark::Position {
                            id: id.clone(),
                            row: r,
                            col: c,
                        })
                    }
                    (BoardMark::Equip { item, .. }, "equip", None, None, Some(name)) => {
                        (self.by_id("items", item)["name"] == name).then(|| m.clone())
                    }
                    (BoardMark::Deploy { .. }, "deploy", None, None, None) => Some(m.clone()),
                    _ => None,
                },
            );
        let result = matched
            .next()
            .context("只可选本轮已核对的弈子、出装、换人或空余参考格")?;
        ensure!(matched.all(|m| m == result), "标记目标有歧义");
        Ok(result)
    }
}
