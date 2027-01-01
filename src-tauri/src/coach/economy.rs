//! Spending rules shared by the final action validator and the click-through HUD.
//! The investment reward is separate from ordinary interest.
use crate::season_rules::{self, Augment};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Funds {
    pub cap: u16,
    pub protect: u16,
    pub xp_per_buy: u16,
    pub xp_price: u16,
}
impl Default for Funds {
    fn default() -> Self {
        Self {
            cap: 50,
            protect: 0,
            xp_per_buy: 4,
            xp_price: 4,
        }
    }
}
impl Funds {
    // A tentative icon can veto an emergency reroll, never grant a benefit.
    pub(crate) fn pair_risk(db: &Value, id: &str) -> bool {
        season_rules::get(db).is_some_and(|rules| {
            let e = &rules.economy;
            e.reserve.iter().any(|a| a.id == id) || e.cap.iter().any(|a| a.id == id && a.value == 0)
        })
    }

    // An unresolved shared icon only establishes a rule common to both tiers.
    fn shared_reserve(db: &Value, reserve: &[Augment]) -> Option<u16> {
        let [a, b] = reserve else { return None };
        (a.id != b.id
            && a.value > 0
            && a.value == b.value
            && reserve.iter().all(|r| db["hex"][&r.id] == r.name))
        .then_some(a.value)
    }

    // A past decision can retain a verified amount even if its icon is hidden now.
    pub(super) fn past_reserve(db: &Value, amount: u16) -> Option<u16> {
        if amount == 0 {
            return Some(0);
        }
        season_rules::get(db)?
            .economy
            .reserve
            .iter()
            .find(|a| a.value == amount && db["hex"][&a.id] == a.name)
            .map(|a| a.value)
    }

    pub fn from_message(db: &Value, v: &Value) -> Self {
        let ids = crate::data::list(&v["augments"])
            .iter()
            .filter_map(Value::as_str);
        Self::selected(db, ids, v["investmentGroup"] == true)
    }
    pub fn selected<'a>(db: &Value, ids: impl Iterator<Item = &'a str>, group: bool) -> Self {
        let mut f = Self::default();
        let Some(rules) = season_rules::get(db) else {
            return f;
        };
        let e = &rules.economy;
        for id in ids.take(8) {
            let Some(name) = db["hex"][id].as_str() else {
                continue;
            };
            let effect = |items: &[Augment]| {
                items
                    .iter()
                    .find(|a| a.id == id && a.name == name)
                    .map(|a| a.value)
            };
            if let Some(amount) = effect(&e.reserve) {
                f.protect = f.protect.max(amount);
            }
            if let Some(cap) = effect(&e.cap) {
                // Caps never stack. Disabling interest wins in either order.
                f.cap = if cap == 0 || f.cap == 0 {
                    0
                } else {
                    f.cap.max(cap)
                };
            }
            if let Some(xp) = effect(&e.xp_per_buy) {
                f.xp_per_buy = xp;
            }
            if let Some(price) = effect(&e.xp_price) {
                f.xp_price = price;
            }
        }
        if group && f.protect == 0 {
            f.protect = Self::shared_reserve(db, &e.reserve).unwrap_or_default();
        }
        f
    }
    pub fn level_cost(self, have: u16, end: u16) -> Option<u16> {
        // Use only the current XP bar. One-time grants are already reflected in it.
        if have >= end || end > 200 || self.xp_per_buy == 0 || self.xp_price == 0 {
            return None;
        }
        (end - have)
            .div_ceil(self.xp_per_buy)
            .checked_mul(self.xp_price)
    }
    pub fn interest(self, gold: u16) -> u16 {
        gold.min(self.cap) / 10
    }
    fn reserve_cap(self, low: bool) -> u16 {
        if low {
            self.cap.min(10)
        } else {
            self.cap
        }
    }
    pub fn floor(self, gold: u16, low: bool) -> u16 {
        (gold / 10 * 10)
            .min(self.reserve_cap(low))
            .max(self.protect)
    }
    // Only a separately verified two-star search may risk the first ordinary
    // interest tier. Never use this for levelling, buying or other searches.
    pub fn pair_floor(self, gold: u16) -> Option<u16> {
        ((10..=19).contains(&gold) && self.protect == 0 && self.interest(gold) == 1).then_some(0)
    }
    pub fn pressure_floor(self, gold: u16) -> u16 {
        self.protect.max((gold / 10 * 10).min(20))
    }
    pub fn spend(self, gold: u16, cost: u16) -> bool {
        gold.checked_sub(cost)
            .is_some_and(|left| left >= self.protect)
    }
    pub fn threshold(self, gold: u16, cost: u16, low: bool) -> u16 {
        let reserve = if cost >= 10 {
            self.protect.max(self.reserve_cap(low))
        } else {
            self.floor(gold, low)
        };
        cost.saturating_add(reserve)
    }
    pub fn saving(self, gold: u16, cost: u16, low: bool) -> Option<u16> {
        if self.protect > gold || low || gold >= self.cap {
            return None;
        }
        let next = gold / 10 * 10 + 10;
        (next < self.threshold(gold, cost, false)).then_some(next)
    }
    pub fn refresh_reward(self, gold: u16) -> u16 {
        gold.min(self.protect).saturating_sub(50) / 10
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tentative_pair_risk_never_confirms_a_wrong_name_or_crosses_seasons() {
        let mut db = json!({"set":19,"hex":{"20009":"投资++","30009":"投资+",
            "1003":"别的强化","1713":"对冲基金","3008":"升级咯！","30028":"上进心"}});
        for id in ["20009", "30009", "1003"] {
            assert!(Funds::pair_risk(&db, id));
            assert_eq!(
                Funds::selected(&db, [id].into_iter(), true),
                Funds::default()
            );
        }
        for id in ["", "1713", "30217", "3008", "30028", "投资++"] {
            assert!(!Funds::pair_risk(&db, id));
        }
        assert_eq!(Funds::past_reserve(&db, 80), None);
        db["hex"]["20009"] = json!("投资+");
        assert_eq!(
            Funds::selected(&db, std::iter::empty(), true),
            Funds::default()
        );
        assert_eq!(
            Funds::selected(&db, ["20009"].into_iter(), false).protect,
            80
        );
        assert_eq!(Funds::past_reserve(&db, 80), Some(80));
        assert_eq!(Funds::past_reserve(&db, 81), None);
        db["hex"]["30009"] = json!("投资++");
        db["hex"]["1003"] = json!("花到上头");
        let ids = ["20009", "30009", "1003", "1713", "3008", "30028"];
        for set in [json!(18), json!(999), Value::Null] {
            db["set"] = set;
            assert_eq!(
                Funds::selected(&db, ids.into_iter(), true),
                Funds::default()
            );
            assert!(ids.iter().all(|id| !Funds::pair_risk(&db, id)));
            assert_eq!(Funds::past_reserve(&db, 80), None);
        }
    }

    #[test]
    fn shared_icons_require_two_distinct_verified_tiers_with_the_same_reserve() {
        let db = json!({"hex":{"a":"一档","b":"二档"}});
        let tier = |id: &str, value| Augment {
            id: id.to_owned(),
            name: db["hex"][id].as_str().unwrap().to_owned(),
            value,
        };
        let shared = |tiers: &[Augment]| Funds::shared_reserve(&db, tiers);
        assert_eq!(shared(&[]), None);
        assert_eq!(shared(&[tier("a", 70)]), None);
        assert_eq!(shared(&[tier("a", 70), tier("a", 70)]), None);
        assert_eq!(shared(&[tier("a", 70), tier("b", 80)]), None);
        assert_eq!(shared(&[tier("a", 70), tier("b", 70)]), Some(70));
        assert_eq!(
            Funds {
                protect: 70,
                ..Funds::default()
            }
            .refresh_reward(90),
            2
        );
    }

    #[test]
    fn a_pair_can_only_spend_the_first_ordinary_interest_tier() {
        let standard = Funds::default();
        let guarded = Funds {
            protect: 80,
            ..standard
        };
        let no_interest = Funds { cap: 0, ..standard };
        for gold in 0..=100 {
            assert_eq!(
                standard.pair_floor(gold),
                (10..=19).contains(&gold).then_some(0)
            );
            assert_eq!(guarded.pair_floor(gold), None);
            assert_eq!(no_interest.pair_floor(gold), None);
        }
        assert_eq!(standard.floor(12, true), 10);
        assert_eq!(standard.threshold(12, 12, true), 22);
        assert_eq!(standard.threshold(12, 4, true), 14);
    }

    #[test]
    fn only_observed_effects_change_the_wallet() {
        let db = json!({"set":19,"hex":{"20009":"投资+","30009":"投资++","1713":"对冲基金","30217":"投资策略 II"}});
        let funds = |v: Value| Funds::from_message(&db, &v);
        assert_eq!(funds(json!({"choices":["30009"]})), Funds::default());
        let invest = funds(json!({"augments":["30009"]}));
        assert_eq!(invest, funds(json!({"investmentGroup":true})));
        assert_eq!(invest, funds(json!({"augments":["20009"]})));
        assert_eq!(invest.threshold(108, 56, false), 136);
        assert!(!invest.spend(108, 56));
        assert_eq!(invest.threshold(81, 28, false), 108);
        assert_eq!(invest.interest(80), 5);
        for (gold, free) in [(49, 0), (59, 0), (60, 1), (70, 2), (80, 3), (90, 3)] {
            assert_eq!(invest.refresh_reward(gold), free);
            assert_eq!(invest.floor(gold, true), 80);
        }
        assert!(!invest.spend(80, 1));
        assert!(invest.spend(81, 1));
        let extra = funds(json!({"augments":["30217","30217"]}));
        assert_eq!(extra.cap, 70);
        assert_eq!(extra.saving(55, 20, false), Some(60));
        assert_eq!(extra.interest(72), 7);
        let hedge = funds(json!({"augments":["1713"]}));
        assert_eq!(hedge.cap, 100);
        assert_eq!(hedge.saving(80, 24, false), Some(90));
        assert_eq!(
            Funds::from_message(
                &json!({"set":18,"hex":db["hex"]}),
                &json!({"augments":["30009"]})
            ),
            Funds::default()
        );
    }

    #[test]
    fn no_interest_is_not_a_zero_cost_reroll_or_a_lost_investment() {
        let db = json!({"set":19,"hex":{"1003":"花到上头","1713":"对冲基金",
            "30217":"投资策略 II","30009":"投资++"}});
        let funds = |v: Value| Funds::from_message(&db, &v);
        for ids in [json!(["1713", "30217"]), json!(["30217", "1713"])] {
            assert_eq!(funds(json!({"augments":ids})).cap, 100);
        }
        for ids in [
            json!(["1003"]),
            json!(["1003", "1713", "30217"]),
            json!(["30217", "1003"]),
        ] {
            let f = funds(json!({"augments":ids}));
            assert_eq!(f.cap, 0);
            assert_eq!(f.interest(100), 0);
            assert_eq!(f.pressure_floor(65), 20);
            assert!(!f.spend(1, 2));
            for low in [true, false] {
                assert_eq!(f.floor(45, low), 0);
                assert_eq!(f.threshold(45, 3, low), 3);
                assert_eq!(f.threshold(45, 24, low), 24);
                assert_eq!(f.saving(45, 24, low), None);
            }
        }
        let invested = funds(json!({"augments":["1003","30009"]}));
        assert_eq!(invested.interest(80), 0);
        assert_eq!(invested.refresh_reward(80), 3);
        assert_eq!(invested.floor(73, true), 80);
        assert_eq!(invested.threshold(90, 12, false), 92);
        assert!(!invested.spend(80, 1));
        assert_eq!(Funds::default().floor(70, true), 10);
        assert_eq!(Funds::default().threshold(70, 12, true), 22);
    }

    #[test]
    fn xp_price_and_xp_per_purchase_are_independent_and_round_up() {
        let db = json!({"set":19,"hex":{"3008":"升级咯！","30028":"上进心","1003":"花到上头"}});
        let funds = |ids: Value| Funds::from_message(&db, &json!({"augments": ids}));
        let standard = Funds::default();
        assert_eq!(standard.level_cost(2, 20), Some(20));
        assert_eq!(funds(json!(["3008"])).level_cost(2, 20), Some(12));
        assert_eq!(funds(json!(["30028"])).level_cost(2, 20), Some(15));
        let both = funds(json!(["3008", "30028", "3008", "30028"]));
        assert_eq!(both.level_cost(2, 20), Some(9));
        assert_eq!(both.level_cost(1, 20), Some(12));
        assert_eq!(both.level_cost(19, 20), Some(3));
        assert_eq!(both.level_cost(20, 20), None);
        assert_eq!(both.level_cost(21, 20), None);
        assert_eq!(both.level_cost(0, 201), None);
        assert_eq!(
            Funds::from_message(&db, &json!({"choices":["3008","30028","1003"]})),
            standard
        );
        let mismatch = json!({"set":19,"hex":{"1003":"错","3008":"升级咯","30028":"错"}});
        assert_eq!(
            Funds::selected(&mismatch, ["1003", "3008", "30028"].into_iter(), false),
            standard
        );
    }
}
