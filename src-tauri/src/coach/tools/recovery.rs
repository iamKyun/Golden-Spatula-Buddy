//! A return is authorized by an observed temporary substitution. Keep the
//! original trial on this side of the model boundary and recheck both ends.
use super::{list, smeech, Deserialize, Snapshot};
use crate::synergy::{Metric, Rule};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Recovery {
    level: u8,
    before: Vec<(String, u8)>,
    path: Vec<(String, Option<String>, u8)>,
}

impl Recovery {
    // Replay the historical simulation only. Its helpers must never become
    // current owned pieces, shopping targets or authorized future moves.
    fn replay(&self, state: &Snapshot) -> Option<()> {
        let cap = usize::from(self.level);
        if !(9..=10).contains(&self.level)
            || self.before.len() > cap
            || self.path.is_empty()
            || self.path.len() > 9
        {
            return None;
        }
        let mut pieces = Vec::new();
        let mut units = Vec::new();
        let mut target = Vec::new();
        let mut moves = Vec::new();
        for (id, star) in &self.before {
            pieces.push((id.clone(), false, Some(*star)));
            units.push(id.clone());
            target.push(id.clone());
        }
        for (id, off, star) in &self.path {
            pieces.push((id.clone(), true, Some(*star)));
            units.push(id.clone());
            if let Some(old) = off {
                let i = target.iter().position(|k| k == old)?;
                target.swap_remove(i);
            }
            target.push(id.clone());
            moves.push((id.clone(), off.clone()));
        }
        smeech::checked_move(
            &state.db,
            self.level,
            false,
            &pieces,
            &units,
            &moves,
            Some(&target),
        )?;
        Some(())
    }
}

impl Snapshot {
    pub(super) fn return_move(&self, incoming: u8) -> Option<String> {
        let b = &self.b;
        let proof = b.recovery.as_ref()?;
        let (add, off) = b.deployment.as_ref()?;
        let (helper, prior, star) = proof.path.first()?;
        let level = b.level?;
        let field = self.verified_field()?;
        let bench = b.pieces.len() - field.len();
        let team = |id: &str| {
            list(&self.target_comp()["heroes"])
                .iter()
                .any(|u| u["heroId"] == id && u["heroType"].as_u64().unwrap_or_default() == 0)
        };
        let seen = b.units.iter().chain(&b.shop).any(|id| id == "7552");
        let actual = *field.get(helper.as_str())?;
        if Rule::read(&self.db, "7552")?.metric != Metric::Traits
            || self.smeech_active()
            || !b.sequence.is_empty()
            || !self.available("7552")
            || !seen
                && self
                    .mission("7552")
                    .is_some_and(|m| !m.stale && !m.row.done)
            || !(proof.level..=10).contains(&level)
            || b.field_count != Some(field.len())
            || b.bench_count != Some(bench)
            || bench > 9
            || b.pieces.iter().any(|p| p.1 && p.0 == *helper)
            || team(helper)
            || b.transition.contains(helper)
            || b.protected_ids.contains(helper)
            || self.exclusive(add)
            || incoming > 3
            || actual >= 3
            || actual > incoming
            || actual < *star
            || b.formation.is_some() && !self.transition_member(add)
            || prior
                .as_ref()
                .is_some_and(|id| field.contains_key(id.as_str()))
        {
            return None;
        }
        if prior.as_ref() == Some(add) {
            let old = proof.before.iter().find(|p| p.0 == *add)?.1;
            if incoming < old {
                return None;
            }
        } else if !team(add) {
            return None;
        }
        proof.replay(self)?;
        if field.len() < usize::from(level) {
            return off.is_none().then(|| format!("有空位上{}", self.name(add)));
        }
        (off.as_ref() == Some(helper))
            .then(|| format!("下{}，上{}", self.name(helper), self.name(add)))
    }
}
