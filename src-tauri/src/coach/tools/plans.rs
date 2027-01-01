//! Read-only comparisons of a local shortlist. The model can refer to an ID,
//! never supply a lineup, a target, a spending limit or a new board.
use super::{json, list, smeech, tempo, text, Layout, Snapshot, Timing, Value};
use crate::synergy::Delta;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choices {
    chosen: String,
    options: Vec<Plan>,
    fill_formation: Option<Layout>,
    // The snapshot is immutable throughout one Rig turn. Selection and
    // presentation must use the exact same validated alternatives.
    #[serde(skip)]
    checked: OnceLock<Option<Vec<Checked>>>,
}

#[derive(Deserialize)]
#[serde(tag = "key", rename_all = "lowercase", deny_unknown_fields)]
enum Plan {
    Hold {
        cost: u16,
        left: u16,
    },
    Level {
        id: String,
        level: u8,
        cost: u16,
        left: u16,
        now: bool,
        gap: u16,
        floor: u16,
    },
    Roll {
        id: String,
        star: u8,
        max: u16,
        cost: u16,
        left: u16,
        #[serde(default)]
        stabilize: bool,
    },
}

struct Checked {
    key: &'static str,
    available: bool,
    timing: Timing,
    facts: Value,
}

impl Snapshot {
    // The same whole-board evidence is required for a shortlist and a
    // one-off pair search, even if upgrading is too costly to compare.
    fn decision_field(&self, carry: &str) -> Option<BTreeMap<&str, u8>> {
        let b = &self.b;
        let gold = b.gold?;
        let level = b.level?;
        let field = self.verified_field()?;
        let count = b.pieces.iter().filter(|p| p.1).count();
        if self.db["set"] != 19
            || tempo::elapsed(&b.round, &b.round).is_none()
            || !matches!(b.seconds_left, Some(9..=90))
            || !matches!(b.hp, Some(1..=100))
            || !(1..=10).contains(&level)
            || b.level_held
            || gold > 999
            || gold < self.funds().protect
            || !b.shop_complete
            || b.shop.len() > 5
            || b.shop.iter().any(|id| {
                self.price(id).is_none()
                    || self.name(id).is_empty()
                    || self.affordable(id) && (id == carry || self.merge_star(id).is_some())
            })
            || self.shop_targets().next().is_some()
            || self.name(carry).is_empty()
            || self.pending(carry)
            || self.exclusive(carry)
            || field.len() != usize::from(level)
            || b.field_count != Some(field.len())
            || count > 9
            || b.bench_count != Some(count)
            || b.pieces.iter().any(|(id, _, star)| {
                !matches!(star, Some(1..=3))
                    || !b.units.contains(id)
                    || self.name(id).is_empty()
                    || self.exclusive(id)
            })
            || b.units
                .iter()
                .any(|id| !b.pieces.iter().any(|p| &p.0 == id))
            || b.choices.iter().any(|id| !id.is_empty())
            || !b.swap.is_empty()
            || b.deployment.is_some()
            || b.recovery.is_some()
            || self.smeech_active()
            || self.solving()
        {
            return None;
        }
        Some(field)
    }

    // The browser supplies the carry ID, never a monetary allowance. Match
    // it to the active composition and re-price both cards from the season DB.
    pub(super) fn pair_roll_floor(
        &self,
        gold: u16,
        t: &Timing,
        carry: &str,
        price: u16,
    ) -> Option<u16> {
        let b = &self.b;
        let floor = self.funds().pair_floor(gold)?;
        let team = list(&self.target_comp()["heroes"]);
        let playable = || {
            team.iter()
                .filter(|h| h["heroType"].as_u64().unwrap_or(0) == 0)
        };
        if t.pair_reserve.as_deref() != Some(carry)
            || !playable()
                .filter(|h| h["isCarry"] == true)
                .map(|h| text(&h["heroId"]))
                .eq([carry])
            || b.gold != Some(gold)
            || !matches!(b.hp, Some(1..=35))
            || price > 5
            || u16::from(b.level?) < self.price(&t.id)? + 2
            || t.stabilize
            || t.saving.is_some()
            || t.checkpoint.is_some()
            || !(1..=3).contains(&t.max)
            || gold.checked_sub(2 * t.max)? != t.keep
            || t.keep < price
            || b.trait_plan
                .as_ref()
                .is_some_and(|p| p.tracked || !p.goal.is_empty())
            || !b.sequence.is_empty()
            || b.adapt
                .as_ref()
                .is_some_and(|a| !a.seek.is_empty() && a.seek != t.id)
            || b.shop
                .iter()
                .any(|id| playable().any(|h| h["heroId"] == *id))
            || self.decision_field(carry)?.get(t.id.as_str()) != Some(&1)
            || !b
                .pieces
                .iter()
                .filter(|p| p.1 && p.0 == t.id)
                .map(|p| p.2)
                .eq([Some(1)])
        {
            return None;
        }
        let regular = self.reserve(gold);
        Some(if t.keep < regular + price {
            floor
        } else {
            regular
        })
    }

    // Reject the whole set on any disagreement. Silently dropping a stale
    // option could turn the other option into the only apparent choice.
    fn check_choices(&self, choices: &Choices) -> Option<Vec<Checked>> {
        let b = &self.b;
        let t = b.timing.as_ref()?;
        let gold = b.gold?;
        let level = b.level?;
        let funds = self.funds();
        let comp = self.target_comp();
        let carry = Self::carry_id(comp)?;
        let field = self.decision_field(carry)?;
        if !(2..=3).contains(&choices.options.len()) || level > 9 || t.hold || t.rush {
            return None;
        }

        let mut rows = Vec::<Checked>::new();
        for plan in &choices.options {
            let mut timing = Timing::default();
            let (key, available, cost, left, mut facts) = match *plan {
                Plan::Hold { cost, left } => {
                    if cost != 0 || left != gold {
                        return None;
                    }
                    (
                        "hold",
                        true,
                        cost,
                        left,
                        json!({
                            "目标":"保留现阵和本金","停手条件":"本轮先不花钱",
                            "改判条件":"自然来牌、掉血或经验变化后重算"
                        }),
                    )
                }
                Plan::Level {
                    ref id,
                    level: next,
                    cost,
                    left,
                    now,
                    gap,
                    floor,
                } => {
                    let formation = choices
                        .fill_formation
                        .as_ref()
                        .or(t.fill_formation.as_ref());
                    self.checked_fill(id, formation)?;
                    let xp_cost = self.level_cost()?;
                    let threshold = self.level_threshold(gold, xp_cost);
                    if next != level + 1
                        || cost != xp_cost
                        || gold.checked_sub(cost)? != left
                        || !funds.spend(gold, cost)
                        || floor != threshold.checked_sub(cost)?
                        || gap != threshold.saturating_sub(gold)
                        || now != (gap == 0)
                        || !t.fill.is_empty() && t.fill != *id
                    {
                        return None;
                    }
                    let star = b.pieces.iter().find(|p| p.1 && p.0 == *id)?.2?;
                    let mut after = field.clone();
                    after.insert(id.as_str(), star);
                    let before = smeech::active(&self.db, &field)?;
                    let projected = smeech::active(&self.db, &after)?;
                    let delta = Delta::between(&before, &projected);
                    if delta.open.is_empty() && delta.up.is_empty() {
                        return None;
                    }
                    // A real trait counter may include an emblem, or contradict
                    // an outdated roster. Never promise an already active tier.
                    for &name in delta
                        .open
                        .iter()
                        .chain(delta.up.iter().map(|(name, _)| name))
                    {
                        if let Some(&read) = b.traits.get(name).filter(|&&n| n > 0) {
                            let added = if name == "K/DA" { star } else { 1 };
                            let tier = projected[name];
                            if read >= tier || read.saturating_add(added) < tier {
                                return None;
                            }
                        }
                    }
                    timing.level = now;
                    timing.fill = id.clone();
                    let [have, end] = b.xp?;
                    (
                        "level",
                        now,
                        cost,
                        left,
                        json!({
                            "目标人口":next,"经验缺口":end-have,"保留线":floor,"还差金币":gap,
                            "升后补位":self.name(id),"来源":"备战席","星级":star,
                            "补位后试算":{"新开":delta.open,"升档":delta.up,"失去":delta.lost,"降档":delta.down},
                            "停手条件":"只升一级，读到新等级和空格后再核对补位",
                            "失败后":"未到保留线或补位已变，先留钱重算"
                        }),
                    )
                }
                Plan::Roll {
                    ref id,
                    star,
                    max,
                    cost,
                    left,
                    stabilize,
                } => {
                    let price = self.price(id)?;
                    timing.id = id.clone();
                    timing.max = max;
                    timing.keep = left;
                    timing.stabilize = stabilize;
                    timing.pair_reserve.clone_from(&t.pair_reserve);
                    if !(1..=5).contains(&max)
                        || price > 5
                        || u16::from(level) < price + 2
                        || self.name(id).is_empty()
                        || b.pieces.iter().any(|p| p.0 == *id && p.2 == Some(3))
                        || b.adapt
                            .as_ref()
                            .is_some_and(|a| !a.seek.is_empty() && a.seek != *id)
                        || self.merge_star(id).unwrap_or(0) != star
                        || self.bench_full() && star == 0
                        || cost != max.checked_mul(2)?
                        || gold.checked_sub(cost)? != left
                        || !funds.spend(gold, cost + price)
                        || self.roll_plan_for(gold, Some(&timing))?.0 != max
                    {
                        return None;
                    }
                    (
                        "roll",
                        true,
                        cost,
                        left,
                        json!({
                            "目标":self.name(id),"命中可合星":(star>0).then_some(star),
                            "上限":max,"空刷停手余额":left,"单张价格":price,"命中后另买一张最低余额":left-price,
                            "命中并购买后少息":funds.interest(gold)-funds.interest(left-price),
                            "停手条件":"出现目标或其他关键牌即停，按新商店核对购买和合星",
                            "失败后":"空刷到上限或停手余额就保留现阵，不追加预算"
                        }),
                    )
                }
            };
            if rows.iter().any(|row| row.key == key) {
                return None;
            }
            facts["编号"] = json!(key);
            facts["本轮可执行"] = json!(available);
            facts["花费"] = json!(cost);
            facts["花后余额"] = json!(left);
            facts["利息"] = json!(funds.interest(left));
            facts["少息"] = json!(funds.interest(gold) - funds.interest(left));
            rows.push(Checked {
                key,
                available,
                timing,
                facts,
            });
        }
        let local = &rows
            .iter()
            .find(|r| r.key == choices.chosen && r.available)?
            .timing;
        (rows.iter().any(|r| r.key == "hold")
            && rows.iter().any(|r| r.key == "level")
            && (t.pair_reserve.is_none() || rows.iter().any(|r| r.key == "roll"))
            && rows.iter().any(|r| r.key != "hold" && r.available)
            && local.level == t.level
            && local.id == t.id
            && local.max == t.max
            && local.keep == t.keep
            && local.stabilize == t.stabilize)
            .then_some(rows)
    }

    fn checked_choices(&self) -> Option<(&str, &[Checked])> {
        let c = self.b.plans.as_ref()?;
        let rows = c.checked.get_or_init(|| self.check_choices(c)).as_deref()?;
        Some((&c.chosen, rows))
    }

    pub(super) fn has_plans(&self) -> bool {
        self.checked_choices().is_some()
    }

    pub(super) fn plan_menu(&self) -> Option<Value> {
        let (chosen, rows) = self.checked_choices()?;
        Some(
            json!({"本地首选":chosen,"可选编号":rows.iter().map(|r|r.key).collect::<Vec<_>>(),
            "可执行编号":rows.iter().filter(|r|r.available).map(|r|r.key).collect::<Vec<_>>(),
            "口径":"经济和三回合规划按本地首选计算。其他编号的预算与可行性以 compare_plans 为准，不能叠加"}),
        )
    }

    pub(super) fn compare_plans(&self, args: Value) -> Value {
        let Some((chosen, rows)) = self.checked_choices() else {
            return json!({"错误":"当前方案或棋盘已失效，等待重新读盘"});
        };
        let invalid = || json!({"错误":"只可传本轮一至三个不同的方案编号，省略 ids 查看全部"});
        let mut selected = Vec::new();
        match args.as_object() {
            Some(a) if a.is_empty() => selected.extend(rows.iter().map(|r| &r.facts)),
            Some(a) if a.len() == 1 => {
                let Some(ids) = args["ids"]
                    .as_array()
                    .filter(|v| (1..=3).contains(&v.len()))
                else {
                    return invalid();
                };
                for (i, id) in ids.iter().enumerate() {
                    let Some(row) = rows.iter().find(|r| id == r.key) else {
                        return invalid();
                    };
                    if ids[..i].contains(id) {
                        return invalid();
                    }
                    selected.push(&row.facts);
                }
            }
            _ => return invalid(),
        }
        let b = &self.b;
        let team = self.target_comp();
        let equipment: Vec<_> = b
            .items
            .iter()
            .filter_map(|id| self.by_id("items", id)["name"].as_str())
            .collect();
        let pending: Vec<_> = list(&team["heroes"])
            .iter()
            .filter(|h| h["heroType"].as_u64().unwrap_or_default() == 0)
            .map(|h| text(&h["heroId"]))
            .filter(|id| self.pending(id))
            .map(|id| self.name(id))
            .collect();
        json!({"本地首选":chosen,"方案":selected,"版本":b.version,"回合":b.round,"到期":"本轮棋盘、商店或预算变化即重算",
            "等级":b.level,"金币":b.gold,"血量":b.hp,"阵容":team["name"],"已锁定":!b.lock.is_empty(),"当前阶段":self.formation_facts(),
            "待解锁":pending,"装备":equipment,"追牌":self.adaptation(),"当前局势":self.tempo_facts()})
    }

    pub(super) fn plan_timing(&self, id: Option<&str>, action: &str) -> Result<Option<&Timing>> {
        if self.b.plans.is_none() {
            ensure!(id.is_none(), "当前没有可选方案");
            return Ok(None);
        }
        let (chosen, rows) = self.checked_choices().context("方案已失效，请重新读盘")?;
        ensure!(
            id.map_or(action == chosen || action == "hold", |key| key == action),
            "动作和方案编号不一致"
        );
        let selected = rows
            .iter()
            .find(|r| r.key == action && r.available)
            .context("本轮没有可执行的该方案")?;
        Ok(Some(&selected.timing))
    }
}
