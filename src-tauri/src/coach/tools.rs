use crate::{data::list, knowledge};
use anyhow::{ensure, Context, Result};
use rig_agent::tool::{DynamicTool, ToolOutput};
use rig_core::message::ToolName;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Deserialize)]
struct Candidate {
    id: String,
    score: f64,
    rivals: u8,
    needs: u8,
}

#[derive(Deserialize)]
struct Mission {
    #[serde(flatten)]
    row: crate::reader::missions::Reading,
    #[serde(default)]
    stale: bool,
    #[serde(default)]
    seen: bool,
}

#[derive(Deserialize)]
struct Turn {
    round: String,
    level: u8,
    gold: Option<u16>,
    hp: Option<u16>,
}
#[derive(Deserialize)]
struct Change {
    kind: String,
    id: String,
    star: u8,
}

// Deliberately exclude image crops, vectors, nicknames, window and profile data.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Board {
    version: String,
    round: String,
    gold: Option<u16>,
    level: Option<u8>,
    hp: Option<u16>,
    xp: Option<[u16; 2]>,
    units: Vec<String>,
    pieces: Vec<(String, bool, Option<u8>)>,
    shop: Vec<String>,
    traits: BTreeMap<String, u8>,
    items: Vec<String>,
    augments: Vec<String>,
    choices: Vec<String>,
    confirmed: Vec<String>,
    readings: Vec<Mission>,
    progress: BTreeMap<String, String>,
    lock: String,
    lineup: Vec<String>,
    smeech: Vec<String>,
    deployment: Option<(String, Option<String>)>,
    swap: String,
    buyable: Vec<String>,
    goal: String,
    candidates: Vec<Candidate>,
    local: String,
    tactics: String,
    history: Vec<Turn>,
    events: Vec<Change>,
}
impl Board {
    // Rebuild from this season's trusted names only. Never pass a share title or code to a tool.
    fn imported(&self, db: &Value) -> Result<Option<Value>> {
        if self.lock != "imported" {
            ensure!(self.lineup.is_empty(), "自选阵容未锁定");
            return Ok(None);
        }
        ensure!(
            (2..=12).contains(&self.lineup.len())
                && self.candidates.first().is_some_and(|c| c.id == self.lock),
            "请核对自选阵容"
        );
        let mut heroes = Vec::new();
        for (i, id) in self.lineup.iter().enumerate() {
            ensure!(!self.lineup[..i].contains(id), "自选阵容弈子重复");
            let h = list(&db["heroes"])
                .iter()
                .find(|h| h["id"] == *id)
                .context("本赛季未找到弈子")?;
            heroes.push(json!({"heroId":id,"heroName":h["name"],"price":h["price"],"isCarry":i==0,"isCore":i==0,"heroType":0}));
        }
        Ok(Some(
            json!({"compId":"imported","name":format!("{} · 自选",text(&heroes[0]["heroName"])),"heroes":heroes}),
        ))
    }
}
struct Snapshot {
    imported: Option<Value>,
    dir: PathBuf,
    db: Arc<Value>,
    b: Board,
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn clip(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

impl Snapshot {
    fn by_id(&self, table: &str, id: &str) -> &Value {
        if table == "comps" && id == "imported" {
            return self.imported.as_ref().unwrap_or(&Value::Null);
        }
        let key = if table == "comps" { "compId" } else { "id" };
        list(&self.db[table])
            .iter()
            .find(|v| v[key] == id)
            .unwrap_or(&Value::Null)
    }
    fn name(&self, id: &str) -> &str {
        text(&self.by_id("heroes", id)["name"])
    }
    fn shop_card(&self, name: &str) -> Option<&Value> {
        self.b
            .shop
            .iter()
            .map(|id| self.by_id("heroes", id))
            .find(|h| !name.is_empty() && h["name"] == name)
    }
    fn target_comp(&self) -> &Value {
        let id = if self.b.lock.is_empty() {
            self.b.candidates.first().map_or("", |r| r.id.as_str())
        } else {
            &self.b.lock
        };
        self.by_id("comps", id)
    }
    fn mission(&self, id: &str) -> Option<&Mission> {
        if self.db["set"] != 19 {
            return None;
        }
        let mut rows = self.b.readings.iter().filter(|m| m.row.id == id);
        let m = rows.next()?;
        (rows.next().is_none()
            && m.row.valid_for(self.by_id("heroes", id))
            && (!m.seen || m.row.done)
            && !(m.stale && m.row.done))
            .then_some(m)
    }
    fn available(&self, id: &str) -> bool {
        self.b
            .units
            .iter()
            .chain(&self.b.shop)
            .chain(&self.b.confirmed)
            .any(|v| v == id)
            || self.mission(id).is_some_and(|m| m.row.done)
    }
    fn exclusive(&self, id: &str) -> bool {
        self.db["set"] == 19
            && match id {
                "5550" => self.available("5551"),
                "5551" => self.available("5550"),
                _ => false,
            }
    }
    fn pending(&self, id: &str) -> bool {
        self.db["set"] == 19
            && !self.available(id)
            && !text(&self.by_id("heroes", id)["unlock"]).is_empty()
    }
    // The named 9-unit PC plan is a temporary board, separate from the locked
    // target. Verify the roster, season, identities and breakpoints locally.
    fn smeech_active(&self) -> bool {
        !self.b.smeech.is_empty()
    }
    // A deploy action is an advisory for one observed pair. It cannot
    // manufacture a card, select a shop slot, sell a unit, or change the lock.
    fn deployment(&self) -> Option<String> {
        let b = &self.b;
        if !self.smeech_active() || b.choices.iter().any(|s| !s.is_empty()) {
            return None;
        }
        let (add, remove) = b.deployment.as_ref()?;
        let level = b.level?;
        let ready = self.available("7552");
        let held = |id: &str, bench: bool| {
            let mut seen = b.pieces.iter().filter(|(key, _, _)| key == id);
            let (_, slot, star) = seen.next()?;
            (seen.next().is_none()
                && *slot == bench
                && b.units.iter().any(|u| u == id)
                && !self.name(id).is_empty()
                && (1..=4).contains(&(*star)?))
            .then_some((*star)?)
        };
        let add_star = held(add, true)?;
        if ready {
            if add != "7552" && !b.lineup.contains(add) {
                return None;
            }
        } else if !b.smeech.contains(add) && !(level >= 9 && b.lineup.contains(add)) {
            return None;
        }
        if !ready
            && level >= 9
            && self
                .mission("7552")
                .is_some_and(|m| !m.stale && m.row.current == Some(9))
        {
            return None;
        }
        let incoming = self.name(add);
        if let Some(out) = remove {
            let out_star = held(out, false)?;
            if out_star > 2 || matches!(out.as_str(), "5564" | "5567") {
                return None;
            }
            if ready {
                if !b.smeech.contains(out)
                    || b.lineup.contains(out)
                    || (add_star < out_star && self.by_id("heroes", add)["price"].as_u64()? < 5)
                {
                    return None;
                }
            } else if level < 9 && !(level == 8 && add == "4561" && out == "1563") {
                return None;
            }
            return Some(format!("下{}，上{incoming}", self.name(out)));
        }
        (b.pieces.iter().filter(|(_, bench, _)| !*bench).count() < usize::from(level))
            .then(|| format!("有空位上{incoming}"))
    }
    fn smeech_plan(&self) -> Option<Value> {
        if !self.smeech_active() {
            return None;
        }
        const CORE: [&str; 9] = [
            "4569", "3566", "3558", "2556", "4554", "1551", "5565", "5567", "5564",
        ];
        const SETUP: [(&str, &str); 8] = [
            ("1550", "伊莉丝"),
            ("2550", "安妮"),
            ("2555", "俄洛伊"),
            ("3552", "布隆"),
            ("4561", "梅尔"),
            ("1562", "芸阿娜"),
            ("2558", "卢锡安"),
            ("3554", "巴德"),
        ];
        let b = &self.b;
        let h = self.by_id("heroes", "7552");
        if self.imported.is_none()
            || self.db["set"] != 19
            || h["name"] != "史密奇"
            || !text(&h["unlock"]).starts_with("9级起;激活9个及以上的非单人羁绊")
            || b.lineup.len() != 9
            || !b.lineup.iter().all(|id| CORE.contains(&id.as_str()))
            || b.smeech.len() != 9
            || !SETUP
                .iter()
                .zip(&b.smeech)
                .all(|((key, name), id)| id == key && self.name(id) == *name)
            || !matches!(
                b.smeech[8].as_str(),
                "3558" | "2553" | "1553" | "1559" | "1557" | "1561" | "3561"
            )
        {
            return None;
        }
        let mut counts = BTreeMap::new();
        let mut group = Vec::new();
        for id in &b.smeech {
            let card = self.by_id("heroes", id);
            let name = card["name"].as_str()?;
            let status = if !b.units.contains(id) {
                "未见持有"
            } else if b.pieces.iter().any(|(i, bench, _)| i == id && !bench) {
                "场上"
            } else {
                "已持有，核对位置"
            };
            group.push((name, status));
            for t in list(&card["traits"]) {
                *counts.entry(t.as_str()?).or_insert(0_u8) += 1;
            }
        }
        let traits = list(&self.db["traits"])
            .iter()
            .filter_map(|t| {
                let name = t["name"].as_str()?;
                let tier = t["numList"].as_str()?;
                let min = tier.split('|').next()?.parse::<u8>().ok()?;
                (name != "合奏" && (min > 1 || tier.contains('|')) && *counts.get(name)? >= min)
                    .then_some(name)
            })
            .collect::<Vec<_>>();
        if traits.len() < 9 {
            return None;
        }
        let panel = self
            .mission("7552")
            .filter(|m| !m.seen && !m.stale)
            .map(|m| json!([m.row.current, m.row.total]));
        let step = if self.available("7552") {
            "确认可用，停止留临时挂件，换回目标，预留买牌钱"
        } else if b.level.is_none_or(|l| l < 9) {
            "先稳血攒钱上9，沿途留任务牌，不提前拆战力"
        } else {
            "核对9个非单人羁绊，同场打一轮等结算。任务栏优先，未确认前不搜史密奇、不拆任务牌"
        };
        Some(
            json!({"任务":"史密奇","条件":h["unlock"],"费用":h["price"],"临时九人":group,
            "凑齐后预计羁绊":traits,"当前任务栏":panel,"已确认可用":self.available("7552"),"步骤":step,
                "已核对换人":self.deployment(),
                "节奏参考":"S19 相关九五攻略，3-2升6，3-5升7，4-2升8，4-5至5-1看钱血升9。低血先稳，优先经验经济，其次补装备。",
                "过渡推算":"六级安妮、伊莉丝、俄洛伊、布隆、芸阿娜、吉格斯。七级补巴德，八级梅尔替吉格斯，再补卢锡安。九级上奎桑提补心之钢，伊泽瑞尔可兼开安可。",
                "成型推算":"解锁后逐对接替，贾克斯接俄洛伊，盖伦接布隆。崔斯特接卢锡安，泽丽接芸阿娜。纳尔接巴德，约里克、佛耶戈、蔚依次接伊莉丝、安妮、梅尔。史密奇可先与巴德过渡，九人齐后留到十级配佛耶戈。",
                "装备":"崔斯特鬼索、虚空之杖、珠光护手，泽丽朔极之矛、无尽、轻语。先确认星级与装备再下人，不建议卖牌。"}),
        )
    }
    // All conditions and effects are re-read from the matching local dataset.
    // The display estimate alone can never grant an unlock.
    fn season(&self) -> Value {
        if self.db["set"] != 19 {
            return Value::Null;
        }
        let c = self.target_comp();
        let goals = list(&c["heroes"])
            .iter()
            .filter_map(|u| {
                let id = u["heroId"].as_str()?;
                let h = self.by_id("heroes", id);
                let rule = h["unlock"].as_str()?;
                let mission = self.mission(id);
                let status = if self.b.units.iter().any(|x| x == id) {
                    "已持有"
                } else if self.b.shop.iter().any(|x| x == id) {
                    "在商店，尚未持有"
                } else if self.exclusive(id) {
                    "另一形态已出现，互斥"
                } else if let Some(m) = mission.filter(|m| m.row.done) {
                    if m.seen { "本局曾出现，未持有" } else { "任务栏已解锁" }
                } else if self.available(id) {
                    "玩家确认已解锁"
                } else {
                    "解锁未确认"
                };
                let observed = self.b.progress.get(id).map(|s| clip(s, 64));
                let panel = mission.filter(|m| !m.seen).map(|m| json!({
                    "当前":m.row.current, "目标":m.row.total, "上次读数":m.stale, "明确解锁":m.row.done
                }));
                Some(
                    json!({"弈子":h["name"],"主力":u["isCarry"],"条件":clip(rule,100),
                        "状态":status,"任务栏":panel,"当前估计":observed,"需战斗登场":h["deploy"]}),
                )
            })
            .collect::<Vec<_>>();
        let mut traits = list(&c["traits"]).iter().collect::<Vec<_>>();
        traits.sort_by_key(|row| {
            let n = text(&row["name"]);
            (
                !self.b.traits.contains_key(n),
                !matches!(
                    n,
                    "合奏"
                        | "心之钢"
                        | "K/DA"
                        | "真实伤害"
                        | "高能流行"
                        | "海之歌"
                        | "离子火花"
                        | "一只怪乐团"
                        | "音乐总监"
                        | "五杀乐队"
                ),
            )
        });
        let rules = traits
            .into_iter()
            .filter_map(|row| {
                let t = list(&self.db["traits"])
                    .iter()
                    .find(|x| x["name"] == row["name"])?;
                let rule = t["rule"].as_str()?;
                Some(json!({"羁绊":t["name"],"机制":clip(rule,115)}))
            })
            .take(3)
            .collect::<Vec<_>>();
        let tour = |ids: &[String]| {
            ids.iter()
                .filter_map(|id| {
                    let item = self.by_id("augments", id);
                    let rule = text(&item["descText"]);
                    rule.contains("棱彩任务")
                        .then(|| json!({"强化":item["name"],"任务":clip(rule,155)}))
                })
                .take(3)
                .collect::<Vec<_>>()
        };
        let extra = self
            .b
            .readings
            .iter()
            .filter(|r| !r.seen && !r.stale && self.b.lock.is_empty())
            .filter(|r| !list(&c["heroes"]).iter().any(|u| u["heroId"] == r.row.id))
            .filter_map(|r| self.mission(&r.row.id))
            .take(1)
            .map(|m| {
                let h = self.by_id("heroes", &m.row.id);
                json!({"弈子":h["name"],"条件":clip(text(&h["unlock"]),100),"当前":m.row.current,
                    "目标":m.row.total,"明确解锁":m.row.done})
            })
            .collect::<Vec<_>>();
        json!({"规则":"任务完成后下次刷新商店出现，留出买牌费用。优先依据任务栏，进度满不等于已解锁。上次读数和棋盘估算仅作参考，不能猜累计值。其他任务只作提醒，不代表想换阵。棱彩任务需选择相应强化。",
            "其他可见任务":extra,
            "目标":c["name"],"解锁任务":goals,"羁绊":rules,"已选棱彩任务":tour(&self.b.augments),"候选未选":tour(&self.b.choices)})
    }
    fn state(&self) -> Value {
        let b = &self.b;
        let shop: Vec<_> = b
            .shop
            .iter()
            .filter_map(|id| {
                let hero = self.by_id("heroes", id);
                Some((hero["name"].as_str()?, hero["price"].as_u64()?))
            })
            .collect();
        let held: Vec<_> = b
            .units
            .iter()
            .map(|id| self.name(id))
            .filter(|name| !name.is_empty())
            .collect();
        let pieces: Vec<_> = b
            .pieces
            .iter()
            .filter(|(id, _, _)| b.units.contains(id))
            .map(|(id, bench, stars)| (self.name(id), if *bench { "备战" } else { "场上" }, stars))
            .collect();
        let offers: Vec<_> = b
            .choices
            .iter()
            .enumerate()
            .filter_map(|(i, id)| Some((i + 1, self.db["hex"][id].as_str()?)))
            .collect();
        let items: Vec<_> = b
            .items
            .iter()
            .filter_map(|id| self.by_id("items", id)["name"].as_str())
            .collect();
        let targets: Vec<_> = b
            .shop
            .iter()
            .filter(|id| self.recruit(id))
            .map(|id| self.name(id))
            .collect();
        let chosen: Vec<_> = b
            .augments
            .iter()
            .filter_map(|id| self.db["hex"][id].as_str())
            .collect();
        let traits: BTreeMap<_, _> = b
            .traits
            .iter()
            .filter(|(k, _)| {
                list(&self.db["traits"])
                    .iter()
                    .any(|t| t["name"] == k.as_str())
            })
            .collect();
        let locked = self.by_id("comps", &b.lock);
        let goal: Vec<_> = list(&locked["heroes"])
            .iter()
            .filter(|h| h["heroType"].as_u64().unwrap_or_default() == 0)
            .filter_map(|h| h["heroName"].as_str())
            .take(12)
            .collect();
        json!({"史密奇专项":self.smeech_plan(),"版本":b.version,"回合":clip(&b.round,10),"等级":b.level,"金币":b.gold,"血量":b.hp,"经验":b.xp,
            "赛季机制":self.season(),"持有":held,"已确认位置":pieces,"羁绊":traits,"商店和费用":shop,"阵容与过渡可拿":targets,"装备":items,"已选强化":chosen,
            "三选一":offers,"锁定":locked["name"],"目标弈子":goal,"偏好":clip(&b.goal,10),"本地建议":clip(&b.local,220),"换人装备与追牌参考":clip(&b.tactics,245)})
    }
    // Start from the same version-specific fit as the UI, then compare alternate objectives.
    fn rank(&self, goal: &str) -> Value {
        let mut rows:Vec<_>=self.b.candidates.iter().take(5).filter_map(|r|{
            let c=self.by_id("comps",&r.id);
            let name=c["name"].as_str()?;
            let units:Vec<_>=list(&c["heroes"]).iter().filter(|h|h["heroType"].as_u64().unwrap_or(0)==0).collect();
            let core=units.iter().find(|h|h["isCarry"]==true).map(|h|text(&h["heroName"]));
            let matched=units.iter().filter(|h|self.b.units.iter().any(|id| h["heroId"]==*id)).count();
            let buys:Vec<_>=units.iter().filter(|h|self.b.shop.iter().any(|id|h["heroId"]==*id))
                .map(|h|text(&h["heroName"])).collect();
            let pending=units.iter().filter(|h|self.pending(text(&h["heroId"]))).map(|h|text(&h["heroName"])).collect::<Vec<_>>();
            let bonus=match goal {
                "safe"=>c["top4Rate"].as_f64().unwrap_or(0.)/200.,
                "win"=>c["topRate"].as_f64().unwrap_or(0.)/150.,
                "uncontested"=>-(r.rivals as f64)*0.2,
                _=>0.
            };
            let score=r.score+bonus+if r.id==self.b.lock {10.} else {0.};
            Some((score,json!({"阵容":name,"主力":core,"解锁未确认":pending,"已持有数":matched,"可买":buys,"前四率":c["top4Rate"],
                "登顶率":c["topRate"],"样本":c["sampleCount"],"记录同行":r.rivals,"还缺强化数":r.needs})))
        }).collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        Value::Array(rows.into_iter().take(3).map(|(_, v)| v).collect())
    }
    fn reserve(&self, gold: u16) -> u16 {
        (gold / 10 * 10).min(if self.b.hp.is_some_and(|hp| hp <= 35) {
            10
        } else {
            50
        })
    }
    fn level_cost(&self) -> Option<u16> {
        let [now, end] = self.b.xp?;
        let diff = end.checked_sub(now)?;
        (diff > 0 && end <= 200).then(|| diff.div_ceil(4) * 4)
    }
    fn recruit(&self, id: &str) -> bool {
        let b = &self.b;
        if !b.buyable.iter().any(|v| v == id) || self.exclusive(id) {
            return false;
        }
        if self.smeech_active() {
            // A proposed ninth-slot substitute alone cannot justify banking a card on stage 2.
            if b.smeech.get(8).is_some_and(|last| last == id)
                && id != "3558"
                && !(b.level.is_some_and(|lv| lv >= 9)
                    || b.level == Some(8)
                        && b.smeech
                            .iter()
                            .take(8)
                            .filter(|key| b.units.contains(key))
                            .count()
                            >= 7)
            {
                return false;
            }
            let need = if self.available("7552") {
                id == "7552"
            } else {
                let early = id == "1563"
                    && self.name(id) == "吉格斯"
                    && matches!(b.level, Some(4..=7))
                    && !b.units.iter().any(|i| i == "4561");
                (early || b.smeech.iter().any(|i| i == id)) && !b.units.iter().any(|i| i == id)
            };
            if need {
                return true;
            }
        }
        let c = self.target_comp();
        list(&c["heroes"]).iter().any(|u| u["heroId"] == id)
            || list(&c["steps"]).iter().any(|s| {
                b.level.is_some()
                    && s["peopleNum"].as_u64() == b.level.map(u64::from)
                    && list(&s["builds"])
                        .iter()
                        .any(|build| list(&build["heroes"]).iter().any(|u| u["heroBaseId"] == id))
            })
    }
    fn carry_id(c: &Value) -> Option<&str> {
        list(&c["heroes"])
            .iter()
            .find(|h| h["isCarry"] == true)
            .and_then(|h| h["heroId"].as_str())
    }
    // A locked direction can be questioned only for the specific alternative
    // evaluated on this board. No agent action writes the player's selection.
    fn switch_option(&self) -> Option<&str> {
        let b = &self.b;
        if b.lock.is_empty() || b.swap.is_empty() || b.swap == b.lock {
            return None;
        }
        let main = b.candidates.first().filter(|v| v.id == b.lock)?;
        let id = Self::carry_id(self.target_comp())?;
        let settled = b.pieces.iter().any(|p| p.0 == id && p.2 >= Some(2));
        let urgent =
            b.hp.is_some_and(|h| h <= 35) && b.level >= Some(7) && !b.units.iter().any(|v| v == id);
        let overdue = self.name(id) == "萨勒芬妮"
            && self.pending(id)
            && b.round
                .split('-')
                .next()?
                .parse::<u8>()
                .is_ok_and(|stage| stage >= 3);
        if !self.exclusive(id) && !overdue && !urgent && (main.rivals < 2 || settled) {
            return None;
        }
        let alt = b
            .candidates
            .iter()
            .take(5)
            .find(|x| x.id == b.swap && x.needs == 0 && x.rivals == 0)?;
        let comp = self.by_id("comps", &alt.id);
        let other = Self::carry_id(comp)?;
        if id == other
            || self.pending(other)
            || (urgent && !b.units.iter().any(|v| v == other))
            || list(&comp["heroes"])
                .iter()
                .any(|u| self.exclusive(text(&u["heroId"])))
        {
            return None;
        }
        comp["name"].as_str()
    }
    fn rounds(&self) -> Value {
        let b = &self.b;
        let c = self.target_comp();
        let carry = list(&c["heroes"]).iter().find(|h| h["isCarry"] == true);
        let id = carry.map(|h| text(&h["heroId"])).unwrap_or_default();
        let gate = !id.is_empty() && self.pending(id);
        let price = self.by_id("heroes", id)["price"]
            .as_u64()
            .filter(|&p| (1..=99).contains(&p))
            .map(|p| p as u16);
        let rivals = b
            .candidates
            .iter()
            .find(|x| x.id == c["compId"])
            .map_or(0, |x| x.rivals);
        let pivot = if b.lock.is_empty() && rivals >= 2 {
            b.candidates
                .iter()
                .take(5)
                .filter(|x| x.needs == 0 && x.rivals == 0 && c["compId"] != x.id)
                .map(|x| self.by_id("comps", &x.id))
                .find(|alt| {
                    list(&alt["heroes"])
                        .iter()
                        .all(|h| !self.exclusive(text(&h["heroId"])))
                })
                .and_then(|alt| alt["name"].as_str())
        } else {
            None
        };
        let history: Vec<_> = b
            .history
            .iter()
            .rev()
            .take(2)
            .rev()
            .filter(|t| t.round != b.round)
            .map(|t| json!({"阶段":clip(&t.round,6),"等级":t.level,"金币":t.gold,"血量":t.hp}))
            .collect();
        let changes: Vec<_> = b
            .events
            .iter()
            .take(4)
            .filter_map(|e| {
                let action = match e.kind.as_str() {
                    "buy" => "买入",
                    "sell" => "疑似卖出",
                    "upgrade" => "升星",
                    _ => return None,
                };
                Some(json!([action, self.name(&e.id), e.star.min(3)]))
            })
            .collect();
        let falling = b
            .history
            .last()
            .and_then(|v| v.hp)
            .zip(b.hp)
            .is_some_and(|(old, hp)| old >= hp.saturating_add(12));
        let quest = self.smeech_active() && !self.available("7552");
        let now = if b.choices.iter().any(|id| !id.is_empty()) {
            "先选强化"
        } else if quest {
            "优先按史密奇专项核对上场阵容，解锁后再换回目标"
        } else if gate {
            "完成解锁前不要搜主力"
        } else if b.hp.is_some_and(|h| h <= 35) || falling {
            "先补两星稳血"
        } else {
            "保利息，留买牌钱"
        };
        let rolls = b
            .gold
            .zip(price)
            .map(|(g, p)| g.saturating_sub(self.reserve(g) + p) / 2);
        json!({"已观测回合":history,"本轮变动":changes,"当前":now,"下轮复核":{
            "主力":self.name(id),"任务未确认":gate,"估算升级费用":self.level_cost(),"保留主力费用后可刷新":if gate || quest{Some(0)}else{rolls},
            "同行压力":rivals},"再下一轮":if rivals>=2{"同行仍多则两星停搜，复核备选"}else{"主力两星后再考虑升人口"},
            "未锁定时备选":pivot,"锁定后可建议转向":self.switch_option(),"限制":"预算只按当前金币推算，每轮重新核实，不能预支收入"})
    }
    fn economy(&self, buy: &str) -> Value {
        let Some(gold) = self.b.gold else {
            return json!({"提示":"金币未知，无法计算预算"});
        };
        let price = if buy.is_empty() {
            0
        } else {
            let Some(p) = self
                .shop_card(buy)
                .and_then(|h| h["price"].as_u64())
                .filter(|p| *p <= 99)
            else {
                return json!({"错误":"当前商店没有该弈子或费用未知"});
            };
            p as u16
        };
        let Some(left) = gold.checked_sub(price) else {
            return json!({"错误":"金币不足"});
        };
        let floor = self.reserve(gold);
        json!({"买入":buy,"花费":price,"剩余":left,"常规利息":(left/10).min(5),"建议保留":floor,
          "保留预算后最多刷新次数":left.saturating_sub(floor)/2,"升下一级预计费用":self.level_cost(),
          "估算规则":"每次刷新2金，4金买4经验，特殊效果另计"})
    }
    fn lookup(&self, query: &str) -> Value {
        let default = self
            .b
            .candidates
            .first()
            .map(|c| text(&self.by_id("comps", &c.id)["name"]))
            .unwrap_or("");
        let term = clip(
            if query.trim().is_empty() {
                default
            } else {
                query.trim()
            },
            32,
        );
        if term.is_empty() {
            return json!([]);
        }
        let Ok(found) = knowledge::search(&self.dir, &self.b.version, &term) else {
            return json!([]);
        };
        Value::Array(list(&found).iter().take(2).map(|row|json!({
            "来源":row["source"],"标题":clip(text(&row["title"]),44),"摘要":clip(text(&row["body"]),140)
        })).collect())
    }
    fn validate(&self, args: Value) -> Result<String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Action {
            action: String,
            target: Option<String>,
            amount: Option<u16>,
            reason: String,
        }
        let a: Action = serde_json::from_value(args).context("动作格式有误")?;
        let reason = a.reason.trim();
        ensure!(
            !reason.is_empty()
                && reason.chars().count() <= 130
                && !reason.contains(['\n', '\r', '{', '}', '<', '>']),
            "建议说明格式有误"
        );
        let target = a.target.as_deref().unwrap_or_default().trim();
        let count = a.amount.unwrap_or(1);
        let b = &self.b;
        ensure!(
            b.choices.iter().all(|id| id.is_empty())
                || matches!(a.action.as_str(), "augment" | "hold"),
            "先处理强化选项"
        );
        let title = match a.action.as_str() {
            "deploy" => {
                ensure!(
                    target.is_empty() && a.amount.is_none(),
                    "换人只采用工具核对结果"
                );
                self.deployment().context("当前没有可信的换人组合")?
            }
            "buy" => {
                let card = self.shop_card(target).context("商店里没有这张牌")?;
                ensure!(
                    b.lock.is_empty() || self.recruit(text(&card["id"])),
                    "不在本局补牌或过渡目标内"
                );
                let cost = card["price"].as_u64().context("费用未知")?;
                ensure!(
                    count == 1 && b.gold.is_some_and(|gold| u64::from(gold) >= cost),
                    "买牌数量或预算不符"
                );
                format!("拿下{target} · {cost} 金")
            }
            "roll" => {
                ensure!(
                    !self.smeech_active() || self.available("7552"),
                    "史密奇任务未确认，先留牌核对羁绊"
                );
                for u in list(&self.target_comp()["heroes"]) {
                    let id = text(&u["heroId"]);
                    if self.pending(id) {
                        let name = self.name(id);
                        let other = list(&self.target_comp()["heroes"]).iter().any(|h| {
                            let key = text(&h["heroId"]);
                            let n = self.name(key);
                            !n.is_empty() && !self.pending(key) && reason.contains(n)
                        });
                        ensure!(
                            !reason.contains(name) && (u["isCarry"] != true || other),
                            "{name} 解锁未确认，先核对任务"
                        );
                    }
                }
                let gold = b.gold.context("金币未知")?;
                ensure!(
                    target.is_empty() && count > 0 && count <= (gold - self.reserve(gold)) / 2,
                    "刷新超出预算"
                );
                format!("最多刷新 {count} 次 · 留 {} 金", self.reserve(gold))
            }
            "level" => {
                let lvl = b.level.context("等级未知")?;
                let cost = self.level_cost().context("无法确认升级费用")?;
                ensure!(
                    (1..10).contains(&lvl)
                        && count == 1
                        && target.is_empty()
                        && b.gold.is_some_and(|gold| gold >= cost),
                    "升级条件不符"
                );
                format!("升到 {} 级 · 约 {cost} 金", lvl + 1)
            }
            "pivot" => {
                ensure!(
                    count == 1
                        && (b.lock.is_empty() || self.switch_option() == Some(target))
                        && !target.is_empty()
                        && b.candidates.iter().skip(1).any(|r| {
                            let c = self.by_id("comps", &r.id);
                            r.needs == 0
                                && c["name"] == target
                                && !list(&c["heroes"])
                                    .iter()
                                    .any(|u| self.exclusive(text(&u["heroId"])))
                        }),
                    "转型目标不可用"
                );
                format!("考虑转向{target}")
            }
            "augment" => {
                let i = b
                    .choices
                    .iter()
                    .position(|id| !id.is_empty() && self.db["hex"][id] == target)
                    .context("强化不在候选中")?;
                ensure!(count == 1 && i < 3, "强化位置无效");
                format!("选第 {} 项 · {target}", i + 1)
            }
            "hold" => {
                ensure!(
                    target.is_empty() && a.amount.unwrap_or(0) == 0,
                    "留钱动作不应指定目标"
                );
                "先留钱，不刷新".to_owned()
            }
            _ => anyhow::bail!("未知动作"),
        };
        Ok(format!("{title}\n{reason}"))
    }
}

#[derive(Default, Clone)]
pub(super) struct Trace {
    names: Arc<Mutex<Vec<&'static str>>>,
    progress: Option<Arc<dyn Fn(&'static str, Value) + Send + Sync>>,
}
impl Trace {
    pub fn observe(callback: impl Fn(&'static str, Value) + Send + Sync + 'static) -> Self {
        Self {
            progress: Some(Arc::new(callback)),
            ..Default::default()
        }
    }
    fn notify(&self, stage: &'static str, details: Value) {
        if let Some(send) = &self.progress {
            send(stage, details)
        }
    }
    pub fn names(&self) -> Vec<&'static str> {
        self.names.lock().unwrap().clone()
    }
    fn record(&self, name: &'static str) -> bool {
        let mut calls = self.names.lock().unwrap();
        if calls.len() >= 14 {
            return false;
        }
        calls.push(name);
        true
    }
}

fn tool(
    trace: &Trace,
    name: &'static str,
    desc: &str,
    schema: Value,
    call: impl Fn(Value) -> Value + Send + Sync + 'static,
) -> Result<DynamicTool> {
    let trace = trace.clone();
    Ok(DynamicTool::new(
        ToolName::new(name)?,
        desc,
        schema,
        move |args| {
            let result = if trace.record(name) {
                let result = call(args);
                // Report only the local result of a real calculation, never raw model arguments.
                if name == "economy_plan" && result["花费"].as_u64().is_some_and(|n| n > 0) {
                    trace.notify("purchase",json!({"name":result["买入"],"cost":result["花费"],"left":result["剩余"],"interest":result["常规利息"]}));
                }
                result
            } else {
                json!({"错误":"工具调用已达上限"})
            };
            Box::pin(async move { Ok(ToolOutput::json(result)) })
        },
    ))
}

pub(super) struct Tools {
    pub read: DynamicTool,
    pub rank: DynamicTool,
    pub money: DynamicTool,
    pub route: DynamicTool,
    pub guide: DynamicTool,
    pub check: DynamicTool,
}
impl Tools {
    pub fn new(dir: PathBuf, db: Arc<Value>, input: Value, trace: &Trace) -> Result<Self> {
        ensure!(input.to_string().len() <= 16_384, "棋盘信息过长");
        let b: Board = serde_json::from_value(input).context("棋盘格式错误")?;
        ensure!(
            !b.version.is_empty() && db["version"] == b.version,
            "阵容版本已变，请等下一帧"
        );
        let imported = b.imported(&db)?;
        let snapshot = Snapshot {
            dir,
            db,
            b,
            imported,
        };
        ensure!(
            !snapshot.smeech_active() || snapshot.smeech_plan().is_some(),
            "请核对史密奇解锁方案"
        );
        let state = Arc::new(snapshot);
        let s = state.clone();
        let rank = tool(
            trace,
            "rank_comps",
            "按偏好重排阵容，保留已锁定方向。",
            json!({"type":"object","properties":{"goal":{"type":"string","enum":["balance","safe","win","uncontested"]}},"additionalProperties":false}),
            move |a| s.rank(text(&a["goal"])),
        )?;
        let s = state.clone();
        let money = tool(
            trace,
            "economy_plan",
            "按当前商店模拟买一张指定牌后的利息、刷新和升级预算，省略 buy 表示不买。",
            json!({"type":"object","properties":{"buy":{"type":"string"}},"additionalProperties":false}),
            move |a| s.economy(text(&a["buy"])),
        )?;
        let s = state.clone();
        let route = tool(
            trace,
            "plan_rounds",
            "按前两轮实测、血量、同行和主力解锁重算本轮行动、下轮预算与停搜条件。",
            json!({"type":"object","properties":{},"additionalProperties":false}),
            move |_| s.rounds(),
        )?;
        let s = state.clone();
        let guide = tool(
            trace,
            "lookup_guide",
            "按当前版本查询阵容、弈子解锁、羁绊机制、装备或棱彩巡演强化。",
            json!({"type":"object","properties":{"query":{"type":"string","maxLength":32}},"additionalProperties":false}),
            move |a| s.lookup(text(&a["query"])),
        )?;
        let s = state.clone();
        let check = tool(
            trace,
            "validate_action",
            "核对动作、实际来牌、预算、锁定和候选强化。",
            json!({"type":"object","required":["action","reason"],"additionalProperties":false,"properties":{
                "action":{"type":"string","enum":["buy","roll","level","hold","pivot","augment","deploy"]},
                "target":{"type":["string","null"]},"amount":{"type":["integer","null"]},"reason":{"type":"string","maxLength":130}}}),
            move |a| match s.validate(a) {
                Ok(line) => json!({"valid":true,"text":line}),
                Err(e) => json!({"valid":false,"error":e.to_string()}),
            },
        )?;
        // Bundle local observations into the same turn, including the rolling plan.
        let (r, m, k, p) = (rank.clone(), money.clone(), guide.clone(), route.clone());
        let trace = trace.clone();
        let read = DynamicTool::new(
            ToolName::new("read_state")?,
            "读取棋盘，同时获取推荐、预算和当季运营资料。",
            json!({"type":"object","properties":{},"additionalProperties":false}),
            move |_| {
                let (r, m, k, p, s) = (r.clone(), m.clone(), k.clone(), p.clone(), state.clone());
                let allowed = trace.record("read_state");
                let step = trace.clone();
                Box::pin(async move {
                    if !allowed {
                        return Ok(ToolOutput::json(json!({"错误":"停止重复读取"})));
                    }
                    let ranked = r.run(json!({})).await?;
                    let budget = m.run(json!({})).await?;
                    let plan = p.run(json!({})).await?;
                    let facts = k.run(json!({})).await?;
                    let ranks = ranked.as_json().and_then(Value::as_array);
                    let first = ranks.and_then(|rows| rows.first());
                    step.notify(
                        "compared",
                        json!({
                            "count":ranks.map_or(0,Vec::len),
                            "name":first.map(|c|&c["阵容"]),
                            "matched":first.map(|c|&c["已持有数"]),
                            "contested":first.map(|c|&c["记录同行"]),
                            "reserve":budget.as_json().map(|b|&b["建议保留"]),
                            "facts":facts.as_json().and_then(Value::as_array).map_or(0,Vec::len)
                        }),
                    );
                    Ok(ToolOutput::json(
                        json!({"棋盘":s.state(),"三回合规划":plan.as_json(),"阵容":ranked.as_json(),"经济":budget.as_json(),"知识库":facts.as_json()}),
                    ))
                })
            },
        );
        Ok(Self {
            read,
            rank,
            money,
            route,
            guide,
            check,
        })
    }
    pub async fn finish(&self, answer: &str) -> Result<String> {
        let raw = answer
            .trim()
            .trim_start_matches("\u{feff}")
            .trim_start_matches("```json")
            .trim_matches('`')
            .trim();
        let args = serde_json::from_str(raw).context("模型未返回规范动作，沿用本地建议")?;
        let checked = self.check.run(args).await?;
        let response = checked.as_json().context("动作校验失败")?;
        response["text"]
            .as_str()
            .map(str::to_owned)
            .context("动作与当前棋盘不符，沿用本地建议")
    }
}
