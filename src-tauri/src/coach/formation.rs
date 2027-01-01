//! Closed, text-free layout shared by the studio and live tools.
use crate::data::list;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) const CELLS: usize = 4 * 7;
pub(super) const NAMES: [&str; 3] = ["前期", "中期", "后期"];
// ID, row, column, intended stars (0 = unspecified), item IDs.
type Slot = (String, u8, u8, u8, Vec<String>);

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    pub index: usize,
    pub level: u8,
    pub carry: Option<String>,
    pub slots: Vec<Slot>,
}

impl Layout {
    pub fn validate(&self, db: &Value, generated: bool) -> Result<()> {
        ensure!(
            self.index < NAMES.len() && (1..=10).contains(&self.level),
            "阶段或启用等级有误"
        );
        ensure!(self.slots.len() <= CELLS, "弈子超出棋盘空位");
        for (i, (id, row, col, stars, items)) in self.slots.iter().enumerate() {
            let known = list(&db["heroes"])
                .iter()
                .any(|h| h["id"] == *id && h["name"].is_string());
            ensure!(
                known && !self.slots[..i].iter().any(|p| p.0 == *id),
                "有重复或非本季弈子"
            );
            if let Some(other) = crate::season_rules::opposite_form(db, id) {
                ensure!(
                    !self.slots[..i].iter().any(|p| p.0 == other),
                    "{}与{}不能同时上场，请只保留一种形态",
                    crate::synergy::name(db, other).unwrap_or_default(),
                    crate::synergy::name(db, id).unwrap_or_default()
                );
            }
            ensure!(
                (1..=4).contains(row)
                    && (1..=7).contains(col)
                    && !self.slots[..i].iter().any(|p| (p.1, p.2) == (*row, *col)),
                "站位重叠或超出棋盘"
            );
            ensure!(
                if generated {
                    (1..=3).contains(stars)
                } else {
                    *stars <= 4
                },
                "目标星级有误"
            );
            ensure!(
                items.len() <= 3
                    && items
                        .iter()
                        .all(|item| list(&db["items"]).iter().any(|j| j["id"] == *item
                            && j["name"].is_string()
                            && (!generated || j["type"] == "成型装备"))),
                "请核对本季装备或接收数量"
            );
        }
        if let Some(carry) = &self.carry {
            let p = self
                .slots
                .iter()
                .find(|p| p.0 == *carry)
                .context("主 C 不在本阶段棋盘内")?;
            ensure!(!generated || !p.4.is_empty(), "缺少本阶段主 C 出装");
        } else {
            ensure!(!generated, "缺少本阶段主 C");
        }
        Ok(())
    }

    pub fn read_three(db: &Value, v: &Value, generated: bool) -> Result<[Self; 3]> {
        let boards: [Self; 3] =
            serde_json::from_value(v.clone()).context("请核对前中后期三张棋盘，原阵容保留")?;
        for (index, board) in boards.iter().enumerate() {
            ensure!(board.index == index, "前中后期棋盘顺序有误");
            if generated && index > 0 {
                ensure!(
                    board.level > boards[index - 1].level,
                    "请按等级递增编排三个阶段"
                );
            }
            board
                .validate(db, generated)
                .map_err(|e| anyhow::anyhow!("{}棋盘 · {e}", NAMES[index]))?;
        }
        Ok(boards)
    }
}

#[test]
fn one_layout_cannot_include_mutually_exclusive_forms() {
    let mut db = serde_json::json!({"set":19,"heroes":[
        {"id":"5550","name":"阿卡丽·K/DA"},{"id":"5551","name":"阿卡丽·真实伤害"}
    ]});
    let mut board = Layout {
        index: 2,
        level: 8,
        carry: None,
        slots: vec![
            ("5550".into(), 1, 1, 2, vec![]),
            ("5551".into(), 2, 1, 1, vec![]),
        ],
    };
    assert!(board
        .validate(&db, false)
        .unwrap_err()
        .to_string()
        .contains("只保留一种形态"));
    db["set"] = serde_json::json!(20);
    board.validate(&db, false).unwrap();
    db["set"] = serde_json::json!(19);
    board.slots.pop();
    board.validate(&db, false).unwrap();
}
