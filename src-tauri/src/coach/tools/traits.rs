//! Read-only counterfactuals for one snapshot. Neither a trial nor an
//! alternative changes buyable, deployment, the lineup or a game marker.
use super::{json, list, text, Snapshot, Value};
use crate::synergy::{self, Delta, Field, Metric, Rule};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    #[serde(default, rename = "trait")]
    tag: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Swap {
    hero: String,
    #[serde(default)]
    off: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unlock {
    #[serde(default)]
    hero: String,
}

struct Trial<'a> {
    add: &'a str,
    off: Option<&'a str>,
    shelf: bool,
    after: Field<'a>,
    delta: Delta<'a>,
}
impl Snapshot {
    fn trial_field(&self) -> Option<Field<'_>> {
        let b = &self.b;
        if self.db["set"] != 19
            || !matches!(b.level, Some(1..=10))
            || b.choices.iter().any(|s| !s.is_empty())
            || b.pieces.len() > 19
            || b.shop.len() > 5
            || b.bench_count.is_some_and(|n| n > 9)
        {
            return None;
        }
        self.verified_field()
    }
    fn goals(&self) -> Vec<&str> {
        let mut goals = Vec::new();
        let team = list(&self.target_comp()["heroes"])
            .iter()
            .filter(|u| u["heroType"].as_u64().unwrap_or(0) == 0)
            .map(|u| text(&u["heroId"]));
        for id in self
            .b
            .trait_plan
            .iter()
            .map(|p| p.goal.as_str())
            .chain(self.b.smeech.first().map(|_| "7552"))
            .chain(team)
            .chain(self.b.transition.iter().map(String::as_str))
            .chain(
                self.b
                    .readings
                    .iter()
                    .filter(|m| !m.stale && self.mission(&m.row.id).is_some())
                    .map(|m| m.row.id.as_str()),
            )
        {
            if !goals.contains(&id) && Rule::read(&self.db, id).is_some() {
                goals.push(id);
            }
        }
        goals
    }
    fn sources(&self) -> Vec<&str> {
        let mut ids = Vec::new();
        for id in self
            .b
            .pieces
            .iter()
            .filter(|p| p.1)
            .map(|p| p.0.as_str())
            .chain(self.b.shop.iter().map(String::as_str))
        {
            if !ids.contains(&id) && !self.name(id).is_empty() && !self.exclusive(id) {
                ids.push(id);
            }
        }
        ids
    }
    fn trial<'a>(
        &'a self,
        field: &Field<'a>,
        active: &Field<'a>,
        add: &'a str,
        off: Option<&'a str>,
    ) -> Option<Trial<'a>> {
        let b = &self.b;
        if field.contains_key(add)
            || self.exclusive(add)
            || (field.len() == usize::from(b.level?)) != off.is_some()
        {
            return None;
        }
        let mut after = field.clone();
        if let Some(out) = off {
            if after.remove(out)? >= 3
                || b.pieces.iter().any(|p| p.1 && p.0 == out)
                || b.protected_ids.iter().any(|k| k == out)
                || self
                    .b
                    .formation
                    .as_ref()
                    .is_some_and(|f| f.carry.as_deref() == Some(out))
                || list(&self.target_comp()["heroes"]).iter().any(|u| {
                    u["heroId"] == out
                        && (u["isCarry"] == true
                            || u["isCore"] == true
                            || u["isSubCarry"] == true
                            || self.solving() && matches!(out, "5564" | "5567"))
                })
            {
                return None;
            }
        }
        let shelf = !b.units.iter().any(|k| k == add);
        let star = if shelf {
            if !b.shop.iter().any(|k| k == add) || b.pieces.iter().any(|p| p.0 == add) {
                return None;
            }
            self.price(add)?;
            1
        } else {
            let mut pieces = b.pieces.iter().filter(|p| p.0 == add);
            let (_, true, Some(n @ 1..=3)) = pieces.next()? else {
                return None;
            };
            if pieces.next().is_some() {
                return None;
            }
            *n
        };
        after.insert(add, star);
        let traits = synergy::active(&self.db, &after)?;
        Some(Trial {
            add,
            off,
            shelf,
            after,
            delta: Delta::between(active, &traits),
        })
    }
    // The same verified trials drive trait lookup and task comparison.
    // Compute them only on demand, never in the frame-reading loop.
    fn trials<'a>(&'a self, field: &Field<'a>, before: &Field<'a>) -> Vec<Trial<'a>> {
        let outs = if self.b.level.map(usize::from) == Some(field.len()) {
            field.keys().copied().map(Some).collect::<Vec<_>>()
        } else {
            vec![None]
        };
        let mut rows = Vec::new();
        for id in self.sources() {
            rows.extend(
                outs.iter()
                    .filter_map(|out| self.trial(field, before, id, *out)),
            );
        }
        rows
    }
    fn describe_trial(&self, row: &Trial<'_>) -> Value {
        let b = &self.b;
        let price = self.price(row.add);
        let full = self.bench_full();
        let mut data = json!({"换入":self.name(row.add),"换下":row.off.map(|s|self.name(s)).unwrap_or("空位"),
            "来源":if row.shelf{"商店未持有"}else{"备战席"},"星级":row.after[row.add],
            "新开":row.delta.open,"失去":row.delta.lost,"升档":row.delta.up,"降档":row.delta.down});
        if row.shelf {
            data["预算"] = json!({"费用":price,"备战席满":full,"单买后剩余":b.gold.zip(price).and_then(|(g,p)|g.checked_sub(p)),
                "本轮可买":!full&&self.shop_targets().any(|k|k==row.add)});
        }
        data
    }
    pub(super) fn compare_traits(&self, args: Value) -> Value {
        let Ok(Compare { tag }) = serde_json::from_value(args) else {
            return json!({"错误":"只填羁绊全名"});
        };
        let Some(field) = self.trial_field() else {
            return json!({"提示":"等己方位置和星级读清再比较"});
        };
        let Some(before) = synergy::active(&self.db, &field) else {
            return json!({"提示":"本季羁绊资料不完整"});
        };
        if !tag.is_empty() && !list(&self.db["traits"]).iter().any(|t| t["name"] == tag) {
            return json!({"错误":"未找到本季羁绊"});
        }
        let trials = self.trials(&field, &before);
        let mut rows = Vec::new();
        for choices in trials.chunk_by(|a, b| a.add == b.add) {
            let best = choices
                .iter()
                .filter_map(|r| {
                    let d = &r.delta;
                    let matches = |name: &&str| tag.is_empty() || **name == tag;
                    if !d.open.iter().any(matches) && !d.up.iter().any(|(name, _)| matches(name)) {
                        return None;
                    }
                    let score = (d.open.len() as i32 - d.lost.len() as i32) * 10
                        + (d.up.len() as i32 - d.down.len() as i32) * 3
                        - i32::from(r.shelf);
                    Some((score, r))
                })
                .max_by_key(|(score, _)| *score);
            if let Some(row) = best {
                rows.push(row);
            }
        }
        rows.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let alternatives = rows
            .iter()
            .take(5)
            .map(|(_, r)| self.describe_trial(r))
            .collect::<Vec<_>>();
        json!({"场上已激活":before,"单张试算":alternatives,"限制":"各方案独立比较，不可叠加。只按可拿名单购买，只按已核对换人部署。"})
    }
    pub(super) fn check_swap(&self, args: Value) -> Value {
        let Ok(Swap { hero, off }) = serde_json::from_value(args) else {
            return json!({"错误":"填入换入与换下的弈子全名"});
        };
        let calculate = || {
            let field = self.trial_field()?;
            let active = synergy::active(&self.db, &field)?;
            let sources = self.sources();
            let mut incoming = sources.into_iter().filter(|id| self.name(id) == hero);
            let add = incoming.next()?;
            if incoming.next().is_some() {
                return None;
            }
            let remove = if off.is_empty() {
                None
            } else {
                let mut found = field.keys().copied().filter(|id| self.name(id) == off);
                let id = found.next()?;
                if found.next().is_some() {
                    return None;
                }
                Some(id)
            };
            let trial = self.trial(&field, &active, add, remove)?;
            let progress=self.goals().into_iter().filter_map(|id|{
                if !self.pending(id)||self.exclusive(id){return None;}
                let rule=Rule::read(&self.db,id)?;
                if !matches!(rule.metric,Metric::Units|Metric::Stars|Metric::Traits){return None;}
                let before=rule.count(&self.db,&field,None)?;
                let after=rule.count(&self.db,&trial.after,None)?;
                if before==after{return None;}
                let panel=self.mission(id).filter(|m|!m.stale).and_then(|m|m.row.current);
                Some(json!({"任务":rule.name,"当前任务栏":panel,"场上估计":before,"换后估计":after,"目标":rule.target,
                    "单位":rule.metric.unit(),"最低等级":rule.min,"需核对":panel.is_some_and(|v|v!=before)}))
            }).take(4).collect::<Vec<_>>();
            let verified = !trial.shelf
                && self
                    .b
                    .deployment
                    .as_ref()
                    .is_some_and(|(id, out)| id == add && out.as_deref() == remove)
                && self.deployment().is_some();
            Some(
                json!({"试算":self.describe_trial(&trial),"任务变化":progress,"与已核对换人一致":verified,
                "限制":"只比较当前一组。商店牌到手后再读盘，试算达标不等于已解锁。"}),
            )
        };
        calculate().unwrap_or_else(
            || json!({"提示":"请核对人口、保护名单、星级及上下场位置，无法确认这组换人"}),
        )
    }
    pub(super) fn unlock_routes(&self, args: Value) -> Value {
        let Ok(Unlock { hero }) = serde_json::from_value(args) else {
            return json!({"错误":"只填本轮任务的弈子全名"});
        };
        let field = self.trial_field();
        let active = field.as_ref().and_then(|f| synergy::active(&self.db, f));
        let trials = field
            .as_ref()
            .zip(active.as_ref())
            .map(|(f, t)| self.trials(f, t))
            .unwrap_or_default();
        let buyable = self.shop_targets().collect::<Vec<_>>();
        let mut rows = Vec::new();
        for id in self.goals() {
            let Some(rule) = Rule::read(&self.db, id) else {
                continue;
            };
            if !hero.is_empty() && hero != rule.name {
                continue;
            }
            let read = self.mission(id).filter(|m| !m.stale);
            let panel = read.and_then(|m| m.row.current);
            let target = read.and_then(|m| m.row.total).unwrap_or(rule.target);
            let current = if rule.metric == Metric::Gold {
                self.b.gold.map(u32::from)
            } else {
                field
                    .as_ref()
                    .and_then(|f| rule.count(&self.db, f, self.b.gold))
            };
            let gap = panel
                .or(current)
                .filter(|_| target > 0)
                .map(|n| target.saturating_sub(n));
            let low = self.b.level.unwrap_or(0) < rule.min;
            let ready = self.available(id);
            let conflict = panel.zip(current).is_some_and(|(a, b)| a != b);
            // Rank by what can actually be completed with one change. A gap
            // of two stars can be easier than a single missing contributor.
            let blocked = self.exclusive(id);
            let mut picks = Vec::new();
            if !blocked
                && !ready
                && !low
                && !conflict
                && gap.is_some_and(|n| n > 0)
                && matches!(rule.metric, Metric::Traits | Metric::Stars | Metric::Units)
            {
                for choices in trials.chunk_by(|a, b| a.add == b.add) {
                    let best = choices
                        .iter()
                        .filter_map(|trial| {
                            let d = &trial.delta;
                            let total = if rule.metric == Metric::Traits {
                                current? + d.open.len() as u32 - d.lost.len() as u32
                            } else {
                                rule.count(&self.db, &trial.after, None)?
                            };
                            if total < target {
                                return None;
                            }
                            let priority = if !trial.shelf {
                                0
                            } else if !self.bench_full() && buyable.contains(&trial.add) {
                                1
                            } else {
                                2
                            };
                            let cost = if trial.shelf {
                                self.price(trial.add)?
                            } else {
                                0
                            };
                            Some((
                                (
                                    priority,
                                    d.lost.len(),
                                    d.down.len(),
                                    cost,
                                    std::cmp::Reverse(d.open.len()),
                                ),
                                trial,
                            ))
                        })
                        .min_by_key(|(key, _)| *key);
                    if let Some(pick) = best {
                        picks.push(pick);
                    }
                }
                picks.sort_by_key(|(key, _)| *key);
            }
            let (rank, status) = if blocked {
                (10, "另一形态已出现")
            } else if ready {
                (9, "已可用，核对持有和位置")
            } else if low {
                (7, "先核对等级")
            } else if gap == Some(0) && rule.multipart() {
                (6, "本项进度已满，核对另一项")
            } else if gap == Some(0) {
                (0, "保持阵容，等结算确认")
            } else if conflict {
                (5, "以任务栏为准，核对棋盘")
            } else if let Some(((priority, ..), _)) = picks.first() {
                match priority {
                    0 => (1, "备战席一步可达"),
                    1 => (2, "本店可补，买后再核对"),
                    _ => (3, "本店有候选，仅作试算"),
                }
            } else if gap.is_some() {
                (4, "尚未达标")
            } else {
                (8, "需要当前任务栏读数")
            };
            let mut row = json!({"目标":rule.name,"条件":rule.text,"最低等级":rule.min,"状态":status,
                "任务栏":panel,"本局推算":current,"还差":if ready||blocked{None}else{gap},"单位":rule.unit(target)});
            if !picks.is_empty() {
                row["单张达标试算"] = Value::Array(
                    picks
                        .iter()
                        .take(2)
                        .map(|(_, p)| self.describe_trial(p))
                        .collect(),
                );
            }
            rows.push((rank, row));
        }
        rows.sort_by_key(|(rank, _)| *rank);
        let rows = rows.into_iter().take(6).map(|(_, v)| v).collect::<Vec<_>>();
        json!({"本轮任务":rows,"已核对路线":self.trait_facts().filter(|v|hero.is_empty()||v["任务"]==hero),
            "规则":"试算彼此独立，优先手牌，只按可拿名单买、已核对换人部署。累计任务缺读数不猜，确认解锁后再换回。"})
    }
}
