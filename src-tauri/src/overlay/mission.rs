//! Keep an observed task, a conditional shop preview and a real transfer
//! separate. The WebView supplies IDs. The native board supplies the facts.
use super::{tactics::Board, Plan, Strip, Value};
use crate::{
    data::list,
    smeech,
    synergy::{self, hero, name, Delta, Field, Metric, Rule},
};

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Progress {
    pub id: String,
    pub name: String,
    pub value: u32,
    pub target: u32,
    pub unit: &'static str,
    pub panel: bool,
    pub multipart: bool,
    pub level: Option<u8>,
}
impl Progress {
    fn read(db: &Value, b: &Board, strip: &Strip, id: &str) -> Option<Self> {
        let rule = Rule::read(db, id)?;
        if b.owned
            .iter()
            .chain(strip.ids.iter().flatten())
            .any(|k| k == id)
        {
            return None;
        }
        let card = hero(db, id)?;
        let mut readings = b
            .missions
            .iter()
            .filter(|m| m.id == id && m.valid_for(card));
        let reading = readings.next();
        if readings.next().is_some() || reading.is_some_and(|r| r.done) {
            return None;
        }
        let (value, target) = if let Some(m) = reading {
            (m.current?, m.total?)
        } else if rule.metric == Metric::Gold {
            (u32::from(strip.gold?), rule.target)
        } else {
            let field = field(b)?;
            let mut count = rule.count(db, &field, strip.gold)?;
            if rule.metric == Metric::Traits {
                let bar = list(&db["traits"])
                    .iter()
                    .filter(|t| {
                        let Some(steps) = t["numList"].as_str() else {
                            return false;
                        };
                        let Some(first) =
                            steps.split('|').next().and_then(|v| v.parse::<u8>().ok())
                        else {
                            return false;
                        };
                        first > 0
                            && (first > 1 || steps.contains('|'))
                            && t["name"]
                                .as_str()
                                .and_then(|name| b.traits.get(name))
                                .is_some_and(|n| *n >= first)
                    })
                    .count();
                count = count.max(bar as u32);
            }
            (count, rule.target)
        };
        let level =
            (rule.min > 1 && b.level.unwrap_or_default() < u16::from(rule.min)).then_some(rule.min);
        Some(Self {
            id: id.to_owned(),
            name: rule.name.into(),
            value,
            target,
            unit: rule.unit(target),
            multipart: rule.multipart(),
            panel: reading.is_some(),
            level,
        })
    }
    pub fn refresh(&mut self, strip: &Strip) -> bool {
        if strip.ids.iter().flatten().any(|id| *id == self.id) {
            return false;
        }
        if self.unit == "金" && !self.panel {
            let Some(gold) = strip.gold else { return false };
            self.value = u32::from(gold);
        }
        true
    }
    pub fn heading(&self) -> String {
        let estimate = if self.panel || self.unit == "金" {
            ""
        } else {
            "估计"
        };
        let gap = self.target.saturating_sub(self.value);
        if let Some(min) = self.level {
            if gap == 0 {
                return format!("{} · 到 {min} 级再核对", self.name);
            }
            return format!(
                "{} · {min} 级起 · {estimate}差 {gap} {}",
                self.name, self.unit
            );
        }
        if self.multipart && gap == 0 {
            return format!("{} · 核对另一项任务", self.name);
        }
        if gap == 0 {
            return format!("{} · {estimate}达标，等结算", self.name);
        }
        if self.unit.is_empty() {
            return format!("{} · 任务进度 {}/{}", self.name, self.value, self.target);
        }
        format!("{} · {estimate}还差 {gap} {}", self.name, self.unit)
    }
    pub fn detail(&self) -> String {
        let source = if self.panel {
            "任务栏"
        } else if self.unit == "金" {
            "当前"
        } else {
            "棋盘估计"
        };
        format!(
            "{} · {source} {}/{} {}",
            self.name, self.value, self.target, self.unit
        )
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Cue {
    Draw {
        after: Option<String>,
    },
    Move {
        add: String,
        off: String,
        back: bool,
    },
}

fn field(b: &Board) -> Option<Field<'_>> {
    let mut f = Field::new();
    for (id, star) in &b.field {
        if id.is_empty() || f.insert(id, *star).is_some() {
            return None;
        }
    }
    (!f.is_empty() && f.len() <= usize::from(b.level?)).then_some(f)
}

// A shop hint is always conditional. Never put its card in Tactics.change,
// the board marker, the ownership list or an executable path.
fn draw(db: &Value, b: &Board, strip: &Strip, p: &mut Plan, raw: &Value) -> Option<Cue> {
    let id = raw["id"].as_str()?;
    let m = p.progress.as_ref()?;
    let goal = Rule::read(db, "7552")?;
    let base = field(b)?;
    let before = synergy::active(db, &base)?;
    let level = usize::from(b.level?);
    let price = hero(db, id)?["price"]
        .as_u64()
        .filter(|n| (1..=99).contains(n))? as u16;
    let target = p.targets.iter().find(|t| t.id == id && t.price == price)?;
    let offer = p.focus.offer.as_mut()?;
    if goal.metric != Metric::Traits
        || m.value != before.len() as u32
        || m.value >= m.target
        || m.target != goal.target
        || m.level.is_some()
        || level > 10
        || p.focus.portrait != id
        || b.owned.iter().any(|k| k == id)
        || id == "7552"
        || !strip.ids.iter().flatten().any(|k| k == id)
        || p.tactics.change.is_some()
    {
        return None;
    }
    let ids = list(&raw["board"]);
    if ids.len() > level || ids.len() < base.len() {
        return None;
    }
    let mut trial = Field::new();
    let mut helpers = Vec::new();
    for value in ids {
        let key = value.as_str()?;
        let star = if key == id {
            1
        } else if let Some(n) = base.get(key) {
            *n
        } else {
            b.benched(key)?;
            helpers.push(name(db, key)?);
            b.bench.iter().find(|v| v.0 == key)?.2
        };
        if trial.insert(key, star).is_some() {
            return None;
        }
    }
    let after = synergy::active(db, &trial)?;
    if after.len() < (m.target as usize) {
        return None;
    }
    let removed = base
        .keys()
        .filter(|k| !trial.contains_key(*k))
        .copied()
        .collect::<Vec<_>>();
    if !removed.is_empty() && trial.len() != level
        || removed
            .iter()
            .any(|id| base[id] >= 3 || b.bench.iter().any(|p| p.0 == *id))
    {
        return None;
    }
    trial.remove(id)?;
    if synergy::active(db, &trial)?.len() >= m.target as usize {
        return None;
    }
    let card = name(db, id)?;
    let delta = Delta::between(&before, &after).summary();
    let full = b.bench.len() >= 9;
    offer.buy = offer.buy && target.recruit && !full && raw["buy"] == true;
    p.tactics = Default::default();
    p.hints.clear();
    p.brief.why = format!("上场后预计{delta}，可达 {} 个羁绊", after.len());
    if !offer.buy {
        let reason = match strip.gold {
            _ if full => "备战席已满".to_owned(),
            None => "先核对金币".to_owned(),
            Some(g) if g < price => format!("还差 {} 金", price - g),
            _ => "等读盘确认".to_owned(),
        };
        p.step = format!("{card} · {reason}");
        p.brief.next = "只留意这张牌，先别拆阵或刷新".into();
    } else if helpers.is_empty() {
        if let Some(out) = removed.first() {
            let off = name(db, out)?;
            p.step = format!("拿{card} · 买后换下{off}");
            p.brief.next = format!("到手后下{off}、上{card}。{off}先留，确认解锁再换回");
        } else {
            p.step = format!("拿{card} · 买后补空位");
            p.brief.next = format!("读到{card}后上场，达标先等结算，确认解锁再拆");
        }
    } else {
        p.step = format!("拿{card} · 到手再分 {} 步换", helpers.len() + 1);
        p.brief.next = format!(
            "还需备战席的{}，买后复核第一步，先别拆阵",
            helpers.join("、")
        );
    }
    let after =
        (offer.buy && helpers.is_empty() && removed.len() == 1).then(|| removed[0].to_owned());
    Some(Cue::Draw { after })
}

fn movement(
    db: &Value,
    b: &Board,
    strip: &Strip,
    p: &mut Plan,
    raw: &Value,
    back: bool,
) -> Option<Cue> {
    let change = p.tactics.change.as_ref()?;
    let base = field(b)?;
    let mut next = base.clone();
    let before = synergy::active(db, &base)?;
    let level = b.level?;
    let assist = raw["kind"] == "assist";
    let id = if assist {
        p.progress.as_ref()?.id.as_str()
    } else {
        "7552"
    };
    let goal = Rule::read(db, id)?;
    if (if assist {
        !matches!(goal.metric, Metric::Units | Metric::Stars)
    } else {
        goal.metric != Metric::Traits
    }) || level < u16::from(goal.min)
        || level > 10
        || p.focus.offer.is_some()
    {
        return None;
    }
    let add = name(db, &change.add)?;
    let incoming = b
        .bench
        .iter()
        .find(|v| v.0 == change.add && v.1 == change.slot)?
        .2;
    let off = if change.off.is_empty() {
        ""
    } else {
        if next.len() != usize::from(level) {
            return None;
        }
        let n = next.remove(change.off.as_str())?;
        if n >= 3 || back && raw["route"] != "preset" && n > incoming {
            return None;
        }
        name(db, &change.off)?
    };
    next.insert(&change.add, incoming);
    let after = synergy::active(db, &next)?;
    let delta = Delta::between(&before, &after).summary();
    if assist {
        let m = p.progress.as_ref()?;
        let current = goal.count(db, &base, None)?;
        let result = goal.count(db, &next, None)?;
        if m.level.is_some()
            || current != m.value
            || m.target != goal.target
            || current >= goal.target
            || result < goal.target
        {
            return None;
        }
        let effect = if delta.is_empty() {
            "保留现有羁绊"
        } else {
            delta.as_str()
        };
        p.brief.why = format!("上场后预计 {result} {}，{effect}", m.unit);
        p.brief.next = if off.is_empty() {
            "保持到结算，确认解锁后再调整".into()
        } else {
            format!("先留{off}，达标后等结算确认")
        };
    } else if back {
        let seen = b
            .owned
            .iter()
            .chain(strip.ids.iter().flatten())
            .any(|k| k == "7552");
        let card = hero(db, "7552")?;
        let pending = b
            .missions
            .iter()
            .any(|m| m.id == "7552" && m.valid_for(card) && !m.done);
        if !seen && (pending || raw["confirmed"] != true) {
            return None;
        }
        let to = if raw["original"] == true {
            "换回原阵"
        } else {
            "换回成型牌"
        };
        p.heading = format!("{}已解锁 · {to}", goal.name);
        p.brief.why = if delta.is_empty() {
            format!("解锁牌可以换回，核对{add}的星级和装备")
        } else {
            format!("换回后{delta}，先核对装备")
        };
        p.brief.next = "换后重新核对成型名单，接装人到场再交接".into();
    } else {
        let m = p.progress.as_ref()?;
        if m.value != before.len() as u32
            || m.target != goal.target
            || m.value >= m.target
            || m.level.is_some()
        {
            return None;
        }
        if list(&raw["path"]).len() > 10 || list(&raw["board"]).len() > 10 {
            return None;
        }
        let path: Vec<(String, Option<String>)> =
            serde_json::from_value(raw["path"].clone()).ok()?;
        let target: Vec<String> = serde_json::from_value(raw["board"].clone()).ok()?;
        if path.first()?.0 != change.add
            || path.first()?.1.as_deref().unwrap_or_default() != change.off
        {
            return None;
        }
        let pieces = b
            .field
            .iter()
            .map(|(id, n)| (id.clone(), false, Some(*n)))
            .chain(
                b.bench
                    .iter()
                    .map(|(id, _, n)| (id.clone(), true, Some(*n))),
            )
            .collect::<Vec<_>>();
        smeech::checked_move(
            db,
            level as u8,
            false,
            &pieces,
            &b.owned,
            &path,
            Some(&target),
        )?;
        let effect = if delta.is_empty() {
            "这步保留现有羁绊"
        } else {
            delta.as_str()
        };
        p.brief.why = format!("{effect}，这步预计 {} 个羁绊", after.len());
        p.brief.next = if path.len() > 1 {
            format!("换下先留，复核后还有 {} 步。达标等结算", path.len() - 1)
        } else if off.is_empty() {
            "上场后核对任务栏，等确认解锁再拆阵".into()
        } else {
            format!("{off}留在备战席，确认解锁后再换回")
        };
    }
    p.step = if off.is_empty() {
        format!("备战席 {} · 上{add}补空位", change.slot)
    } else {
        format!("备战席 {} · 下{off}，上{add}", change.slot)
    };
    p.tactics.pace = None;
    Some(Cue::Move {
        add: add.into(),
        off: off.into(),
        back,
    })
}

pub(super) fn apply(db: &Value, b: &Board, strip: &Strip, p: &mut Plan, v: &Value) {
    let raw = &v["unlock"];
    let id = v["missionId"].as_str().unwrap_or_default();
    if raw.is_null() && id.is_empty() {
        return;
    }
    let valid = p.season == 19
        && db["set"] == 19
        && !b.choices
        && b.round.as_deref() == Some(&p.round)
        && !p.round.is_empty();
    if valid && !id.is_empty() {
        p.progress = Progress::read(db, b, strip, id);
    }
    if raw.is_null() {
        return;
    }
    let cue = if !valid {
        None
    } else {
        match raw["kind"].as_str() {
            Some("draw") if id == "7552" => draw(db, b, strip, p, raw),
            Some("move") if id == "7552" => movement(db, b, strip, p, raw, false),
            Some("assist") if !id.is_empty() && id != "7552" => {
                movement(db, b, strip, p, raw, false)
            }
            Some("return") if id.is_empty() => movement(db, b, strip, p, raw, true),
            _ => None,
        }
    };
    if cue.is_none() {
        p.clear_actions();
        p.step = "等读清棋盘再换，先别拆阵".into();
    }
    p.cue = cue;
}
