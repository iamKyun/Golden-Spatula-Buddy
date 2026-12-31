//! Local coaching heuristics. Keys come from the same plan the player sees.
//! The agent only receives these compiled entries, never user or database prose
//! as an instruction. No patch-specific odds, champions or share codes here.
pub(crate) const SOURCE: &str = "教练策略";
pub(crate) const RULES: &[(&str, &str, &str)] = &[
    ("shop","本店优先 · 主力和合星","当前商店能买到主力或合星牌时，先看哪张能立刻补强。只算一次购买，保留买牌钱。买后核对持有和星级，再决定是否刷新。"),
    ("merge","对子 · 差一张合星","只数场上和备战席里位置、身份与星级都清楚的牌。能合两星的对子可用来稳场，商店见到目标先停 D，合星后重新评估。"),
    ("stabilize","低血稳场 · 缩短搜牌","血量不超过 35 时先补两星，优先已核对的对子。只在预算允许时小搜，最多三次。买牌、合星或触及停手线就复核，不为追三星硬刷。"),
    ("pressure","上轮重伤 · 补即时战力","相邻两轮掉血至少 12 时，先看场上能否直接补强。已到目标人口时优先差一张能合两星的牌，保留原预算。下一轮重新看掉血和星级。"),
    ("level","升人口 · 先看补位","未到搜牌人口，先用当前经验算升一级费用，留足买牌预算。到线只升一级，核对新人口后再补备战席目标。经验没读清时不报升级时间。"),
    ("chase","低费追三 · 按费用选人口","阵容要求低费主力三星，且同行压力不大时，一费、二费、三费分别以 5、6、7 人口为起点。按本轮预算慢 D，先合两星。追成、同行增加或血量告急时重新选路线。"),
    ("four","四费主力 · 八人口启动","阵容依赖四费主力且没有低费追三任务时，先用过渡阵容保战力，目标 8 人口。主力到两星后看前排和副核，关键位都稳定、有明确补位再升人口。"),
    ("nine","上九 · 高费核心与补位","五费主力阵容优先规划 9 人口，用现有前排和过渡输出撑到启动。其他阵容要先核对场上核心星级和第九人。低血时先稳住场面，升完重新读经验和金币。"),
    ("roll","D 牌 · 次数和停手线","到目标人口，先扣除预留和买牌钱，每次刷新按 2 金算。常规一轮最多五次，来牌、合星或到停手线就停。同一轮同一目标不会因为换店重新给满次数。"),
    ("stop","停手 · 等下一轮","已用完这轮搜牌预算。当前目标再出现时单独核对能否买入，目标与持有未变就等下一轮再算，不接着 D。"),
    ("contest","同行 · 两星转运营","近期侦察显示竞争激烈时，主力两星先停搜。只有备选能复用现有牌或装备、任务不冲突时才考虑转向，由玩家决定是否换阵。"),
    ("unlock","解锁 · 先保任务牌","任务未确认时保留任务牌，核对实际在场的形态与羁绊。满进度等结算，明确解锁后再按成型名单换回，不把参考牌算成搜牌目标。"),
    ("deploy","换人 · 先核对上下场","有空位先补人，满员再比较星级和羁绊。只用核对过的场上与备战席组合，保留任务牌。升人口才能上的弈子，等新人口确认再上。"),
    ("gear","装备 · 代拿与交接","成装优先给场上的目标，准备下场的弈子跳过。主力没到时只让适配的过渡牌代拿，否则先留。主力上场且装备能取下时再交接。"),
    ("transition","过渡 · 按当前人口留牌","先保留成型阵容和过渡阵容共用的牌。临时补位只用当前人口选中的有效样本或专项名单，目标到位后再核对换人。"),
    ("augment","强化 · 先定方向","按原位置比较强化。先看眼前能用的收益，再看能否配合已选强化、主力和人口计划。选定前不把候选效果计入局势或预算。"),
    ("save","蓄力 · 等条件到位","没有可信目标、预算不够或读数不全时先不 D。优先看可直接上的牌和能合的装备，等目标、经验或余额确认后再算。"),
];

pub(crate) fn matched(keys: &[String]) -> Vec<serde_json::Value> {
    keys.iter()
        .take(3)
        .enumerate()
        .filter_map(|(i, key)| {
            if keys[..i].contains(key) {
                return None;
            }
            let (_, title, body) = RULES.iter().find(|(id, _, _)| *id == key)?;
            Some(serde_json::json!({"打法":title,"取舍与停手":body}))
        })
        .collect()
}

#[test]
fn only_compiled_rules_can_enter_the_plan() {
    let keys = ["level", "level", "NEVER_SEND", "shop"].map(str::to_owned);
    let rows = matched(&keys);
    assert_eq!(rows.len(), 1);
    assert!(rows[0]["打法"].as_str().unwrap().contains("升人口"));
    for (i, (id, _, _)) in RULES.iter().enumerate() {
        assert!(!RULES[..i].iter().any(|other| other.0 == *id));
    }
}
