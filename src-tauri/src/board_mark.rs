//! The only board annotations allowed across the Rig / WebView / HUD boundary.
//! Cells use 1-based game coordinates. Screen coordinates never come from the model.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum BoardMark {
    Position { id: String, row: u8, col: u8 },
    Equip { id: String, item: String },
    Deploy { id: String, off: String },
    Shop { id: String },
    Bench { id: String },
    Augment { id: String, slot: u8 },
}

impl BoardMark {
    pub fn id(&self) -> &str {
        match self {
            Self::Position { id, .. }
            | Self::Equip { id, .. }
            | Self::Deploy { id, .. }
            | Self::Shop { id }
            | Self::Bench { id }
            | Self::Augment { id, .. } => id,
        }
    }

    // Shared whitelist for native rendering and the opt-in match log.
    // The overlay also checks the actual units and actions in this frame.
    pub fn checked(raw: &serde_json::Value) -> Option<Self> {
        use crate::data::valid_id;
        let mark: Self = serde_json::from_value(raw.clone()).ok()?;
        let valid = valid_id(mark.id())
            && match &mark {
                Self::Position { row, col, .. } => Self::cell(*row, *col).is_some(),
                Self::Equip { item, .. } => valid_id(item),
                Self::Deploy { off, .. } => off.is_empty() || valid_id(off),
                Self::Augment { slot, .. } => (1..=3).contains(slot),
                Self::Shop { .. } | Self::Bench { .. } => true,
            };
        valid.then_some(mark)
    }

    pub fn cell(row: u8, col: u8) -> Option<(i32, i32)> {
        if !(1..=4).contains(&row) || !(1..=7).contains(&col) {
            return None;
        }
        let row = i32::from(row);
        let x = 500 + (i32::from(col) - 4) * (57 + row * 2) + if row % 2 == 1 { -14 } else { 14 };
        Some((x, 361 + 65 * row))
    }
}
