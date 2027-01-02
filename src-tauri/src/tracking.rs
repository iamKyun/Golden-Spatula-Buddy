//! Short, local tracks. Match both directions and keep the original anchor so
//! a chain of small changes cannot transfer a name to an unrelated piece.
use super::{pieces::Piece, Frame};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Event {
    kind: &'static str,
    id: String,
    star: u8,
}
pub(super) enum Payment<'a> {
    Bench(&'a str),
    PossibleMerge(&'a str),
}

// Keep the name for calibration and the occupied cell for placement. The
// output frame must never certify a specific body for a purchase or a mark.
pub(super) fn guard_field_copies(frame: &mut Frame, ids: &[&str]) {
    if ids.is_empty() {
        return;
    }
    for p in &mut frame.pieces {
        if p.slot.is_none() && p.name.as_deref().is_some_and(|id| ids.contains(&id)) {
            p.confidence = 0;
        }
    }
    frame.events.retain(|e| !ids.contains(&e.id.as_str()));
}

// Keep only direct readings from before temporal propagation. A tracked label
// or one added later by the optional identity model is not purchase evidence.
#[derive(PartialEq)]
struct Anchor {
    id: String,
    star: u8,
    slot: Option<usize>,
    x: u16,
    y: u16,
}
impl Anchor {
    fn same_position(&self, other: &Self) -> bool {
        self.slot == other.slot
            && (self.slot.is_some()
                || self.x.abs_diff(other.x) <= 8 && self.y.abs_diff(other.y) <= 12)
    }

    fn from_direct(p: &Piece) -> Option<Self> {
        if !p.direct_bar()
            || p.confidence < 82
            || !(1..=3).contains(&p.star)
            || p.slot.is_some_and(|s| s >= 9)
        {
            return None;
        }
        Some(Self {
            id: p.name.as_deref().filter(|s| !s.is_empty())?.to_owned(),
            star: p.star,
            slot: p.slot,
            x: p.x,
            y: p.y,
        })
    }

    fn read(pieces: &[Piece]) -> Option<Vec<Self>> {
        let mut anchors = Vec::with_capacity(pieces.len());
        for p in pieces {
            let a = Self::from_direct(p)?;
            if anchors.iter().any(|b| a.same_position(b)) {
                return None;
            }
            anchors.push(a);
        }
        Some(anchors)
    }
}

// One surviving piece must have gained a star in place. All other surviving
// anchors must be unchanged. Only the matching lower ranks may disappear.
fn merge<'a>(before: &[Anchor], after: &'a [Anchor]) -> Option<(&'a str, u8, bool)> {
    if before.len() <= after.len() {
        return None;
    }
    let mut promoted = None;
    let mut matched = vec![false; before.len()];
    for now in after {
        let mut found = before
            .iter()
            .enumerate()
            .filter(|(_, p)| now.same_position(p));
        let (index, old) = found.next()?;
        if found.next().is_some() || matched[index] || now.id != old.id {
            return None;
        }
        matched[index] = true;
        if now.star != old.star {
            if promoted.is_some() || now.star < old.star {
                return None;
            }
            promoted = Some(now);
        }
    }
    let target = promoted?;
    if before
        .iter()
        .zip(matched)
        .any(|(old, used)| !used && old.id != target.id)
    {
        return None;
    }
    let ranks = |units: &[Anchor]| {
        let mut counts = [0u8; 3];
        for p in units.iter().filter(|p| p.id == target.id) {
            counts[usize::from(p.star - 1)] += 1;
        }
        counts
    };
    // Both the rank transition and the total in one-star copies must agree.
    // A natural merge of three held copies does not establish a purchase.
    let old = ranks(before);
    let new = ranks(after);
    let copies = |[one, two, three]: [u8; 3]| one + 3 * two + 9 * three;
    let gained = copies(new).checked_sub(copies(old))?;
    let valid = match (target.star, old, new) {
        (2, [2 | 3, n, 0], [0, m, 0]) => n < 2 && m == n + 1,
        (3, [2 | 3, 2, 0] | [0, 3, 0], [0, 0, 1]) => true,
        _ => false,
    };
    (valid && gained <= 1).then_some((target.id.as_str(), target.star, gained == 1))
}

#[derive(Default)]
pub struct Tracks {
    prev: Vec<Piece>,
    observed: Option<Vec<Anchor>>,
    motion: Vec<[Axis; 2]>,
    at: Option<Instant>,
    round: Option<String>,
    gold: Option<u16>,
    level: Option<u16>,
    shop: [Option<String>; 5],
}
// Constant-velocity Kalman filter, per axis, in normalized client coordinates.
// A drag can jump across the board, so only gate weak detections by motion.
#[derive(Clone, Copy)]
struct Axis {
    pos: f32,
    vel: f32,
    pp: f32,
    pv: f32,
    vv: f32,
}
impl Axis {
    fn at(pos: u16) -> Self {
        Self {
            pos: pos.into(),
            vel: 0.,
            pp: 64.,
            pv: 0.,
            vv: 100.,
        }
    }
    fn predict(&self, dt: f32) -> f32 {
        self.pos + dt * self.vel
    }
    fn correct(&self, m: u16, dt: f32, weak: bool) -> Self {
        let prediction = self.predict(dt);
        let err = f32::from(m) - prediction;
        if err.abs() > 65. {
            return Self::at(m);
        }
        let pp = self.pp + 2. * dt * self.pv + dt * dt * self.vv + 16.;
        let pv = self.pv + dt * self.vv;
        let noise = if weak { 144. } else { 25. };
        let k = pp / (pp + noise);
        let v = pv / (pp + noise);
        Self {
            pos: prediction + k * err,
            vel: self.vel + v * err,
            pp: (1. - k) * pp,
            pv: (1. - k) * pv,
            vv: self.vv + 4. - v * pv,
        }
    }
}
fn dist(a: &Piece, b: &Piece) -> usize {
    if a.feature.len() != 192
        || b.feature.len() != 192
        || a.name.is_some() && b.name.is_some() && a.name != b.name
    {
        return 999;
    }
    // Compensate small uniform changes in lighting, preserving local texture.
    let bias = (a
        .feature
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.feature.as_chunks::<4>().0)
        .map(|(a, b)| i32::from(a[1]) - i32::from(b[1]))
        .sum::<i32>()
        / 48)
        .clamp(-14, 14);
    let error = a
        .feature
        .iter()
        .zip(&b.feature)
        .enumerate()
        .map(|(i, (&a, &b))| {
            (i32::from(a) - i32::from(b) - if i % 4 == 3 { 0 } else { bias }).unsigned_abs()
                as usize
        })
        .sum::<usize>();
    error / 192 + bias.unsigned_abs() as usize / 5
}
fn closest(row: impl Iterator<Item = (usize, usize)>) -> Option<usize> {
    let (mut index, mut best, mut second) = (0, 999, 999);
    for (i, d) in row {
        if d < best {
            second = best;
            best = d;
            index = i;
        } else {
            second = second.min(d);
        }
    }
    (best <= 9 && second >= best + 4).then_some(index)
}
fn moved(a: &Piece, b: &Piece) -> bool {
    a.slot != b.slot || a.slot.is_none() && (a.x.abs_diff(b.x) > 40 || a.y.abs_diff(b.y) > 44)
}
impl Tracks {
    // A new occupied bench slot may contain a displaced unit. Never teach
    // its appearance from a payment when the original pieces may have moved.
    // Compare only directly observed identities, before tracking or ONNX fill.
    pub(super) fn purchase_slot(&self, f: &Frame, slot: usize, id: &str) -> Option<usize> {
        let old = self.observed.as_ref()?;
        if slot >= 9
            || id.is_empty()
            || self.round.is_none()
            || self.round != f.round
            || self.level != f.economy.level
            || self.at?.elapsed() > Duration::from_secs(7)
            || old.len() + 1 != f.pieces.len()
            || old.iter().any(|a| a.slot == Some(slot))
            || f.draft
            || f.replay
            || f.scout
            || f.finished
            || f.combat
            || !f.choices.is_empty()
            || f.season_mismatch.is_some()
            || f.lineup_page.is_some()
        {
            return None;
        }
        let mut added = None;
        let mut matched = vec![false; old.len()];
        for (i, p) in f.pieces.iter().enumerate() {
            if !p.direct_bar() {
                return None;
            }
            if p.slot == Some(slot) {
                if added.is_some() || p.star != 1 || p.name.as_ref().is_some_and(|n| n != id) {
                    return None;
                }
                added = Some(i);
                continue;
            }
            let now = Anchor::from_direct(p)?;
            let mut found = old
                .iter()
                .enumerate()
                .filter(|(_, a)| a.same_position(&now));
            let (j, before) = found.next()?;
            if found.next().is_some()
                || matched[j]
                || now.id != before.id
                || now.star != before.star
            {
                return None;
            }
            matched[j] = true;
        }
        added
    }

    pub(super) fn unchanged_pair(&self, pieces: &[Piece], id: &str) -> bool {
        let Some(old) = &self.observed else {
            return false;
        };
        old.iter().filter(|p| p.id == id && p.star == 1).count() == 2
            && Anchor::read(pieces).as_ref() == Some(old)
    }

    pub(super) fn update(
        &mut self,
        f: &mut Frame,
        payment: Option<Payment<'_>>,
        costs: &BTreeMap<String, u16>,
    ) {
        if f.combat
            || f.replay
            || f.scout
            || f.finished
            || f.draft
            || f.season_mismatch.is_some()
            || f.lineup_page.is_some()
            || !f.choices.is_empty()
        {
            *self = Self::default();
            return;
        }
        let current = f.round.is_some()
            && self.round == f.round
            && self.level == f.economy.level
            && self
                .at
                .is_some_and(|t| t.elapsed() <= Duration::from_secs(7));
        if !current {
            self.prev.clear();
            self.motion.clear();
            self.observed = None;
        }
        let mut add = |kind, id: &str, star| {
            f.events.push(Event {
                kind,
                id: id.into(),
                star,
            })
        };
        let observed = Anchor::read(&f.pieces);
        let promotion = self
            .observed
            .as_deref()
            .zip(observed.as_deref())
            .and_then(|(old, new)| merge(old, new));
        match payment {
            Some(Payment::Bench(id)) => add("buy", id, 1),
            Some(Payment::PossibleMerge(id))
                if promotion.is_some_and(|(who, _, gained)| id == who && gained) =>
            {
                add("buy", id, 1)
            }
            _ => {}
        }
        if let Some((id, star, _)) = promotion {
            add("upgrade", id, star);
        }
        self.observed = observed;
        let mut next = f.pieces.clone();
        let dt = self
            .at
            .map_or(1., |t| t.elapsed().as_secs_f32().clamp(0.1, 4.));
        let mut motion: Vec<_> = next
            .iter()
            .map(|p| [Axis::at(p.x), Axis::at(p.y)])
            .collect();
        let mut used = vec![false; self.prev.len()];
        // Isolate both ends of a drag. A previous resident must not lend
        // its name elsewhere, or inherit another track when the slot clears.
        let mut blocked = [false; 9];
        for p in self.prev.iter().chain(&f.pieces).filter(|p| p.overlap) {
            if let Some(slot) = p.slot.filter(|&s| s < 9) {
                blocked[slot] = true;
            }
        }
        let obscured = |p: &Piece| p.slot.is_some_and(|slot| blocked.get(slot) == Some(&true));
        // ByteTrack-style second association. A recovered detection must never
        // steal an unambiguous match from a normal bar or chain weak tracks.
        for weak in [false, true] {
            let scores: Vec<Vec<_>> = self
                .prev
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let [x, y] = self.motion[i];
                    f.pieces
                        .iter()
                        .map(|b| {
                            if used[i]
                                || obscured(a)
                                || obscured(b)
                                || b.recovered != weak
                                || (weak
                                    && (a.recovered
                                        || a.slot != b.slot
                                        || (x.predict(dt) - b.x as f32).abs() > 32.
                                        || (y.predict(dt) - b.y as f32).abs() > 42.))
                            {
                                999
                            } else {
                                dist(a, b)
                            }
                        })
                        .collect()
                })
                .collect();
            for (i, row) in scores.iter().enumerate() {
                let Some(j) = closest(row.iter().copied().enumerate()) else {
                    continue;
                };
                if closest(scores.iter().map(|r| r[j]).enumerate()) != Some(i) {
                    continue;
                }
                used[i] = true;
                let target = &f.pieces[j];
                motion[j] = [
                    self.motion[i][0].correct(target.x, dt, weak),
                    self.motion[i][1].correct(target.y, dt, weak),
                ];
                let a = &self.prev[i];
                let Some(id) = a.name.as_deref() else {
                    continue;
                };
                let b = &mut f.pieces[j];
                if b.name.is_none() && a.confidence >= 88 {
                    b.name = Some(id.into());
                    b.confidence = a.confidence.min(93);
                    next[j] = b.clone();
                    next[j].feature.clone_from(&a.feature);
                }
                if b.name.as_deref() != Some(id) {
                    continue;
                }
                if !weak && !a.recovered && moved(a, b) {
                    add("move", id, b.star);
                }
            }
        }
        if current
            && self.prev.iter().chain(&f.pieces).all(Piece::direct_bar)
            && self.prev.len() == f.pieces.len() + 1
            && used.iter().filter(|x| !**x).count() == 1
            && self.shop == f.strip.ids
            && self.shop.iter().flatten().count() >= 3
            && !f.pieces.is_empty()
        {
            let lost = &self.prev[used.iter().position(|v| !*v).unwrap()];
            if let Some(id) = lost
                .name
                .as_deref()
                .filter(|_| lost.star == 1 && lost.confidence >= 90)
            {
                if self
                    .gold
                    .zip(f.economy.gold)
                    .and_then(|(a, b)| b.checked_sub(a))
                    .filter(|v| *v > 0)
                    .is_some_and(|v| costs.get(id) == Some(&v))
                {
                    add("sell", id, 1);
                }
            }
        }
        f.events.dedup();
        self.prev = next;
        self.motion = motion;
        for p in &mut self.prev {
            p.preview.clear();
        }
        self.round = f.round.clone();
        self.level = f.economy.level;
        self.gold = f.economy.gold;
        self.shop = f.strip.ids.clone();
        self.at = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::super::{shop, Observation};
    use super::*;
    fn piece(id: &str, g: u8, x: u16) -> Piece {
        Piece {
            x,
            y: 400,
            star: 1,
            slot: None,
            feature: vec![g; 192],
            preview: String::new(),
            confidence: 97,
            recovered: false,
            contour_only: false,
            overlap: false,
            name: Some(id.into()),
        }
    }
    #[test]
    fn field_copies_keep_occupied_cells_but_cannot_prove_a_merge_or_a_move() {
        let mut bench = piece("7560", 101, 460);
        bench.slot = Some(2);
        let mut f = Frame {
            pieces: vec![
                piece("7560", 99, 300),
                piece("7560", 98, 380),
                bench,
                piece("1563", 88, 540),
            ],
            units: vec!["7560".into(), "1563".into()],
            events: vec![
                Event {
                    kind: "upgrade",
                    id: "7560".into(),
                    star: 2,
                },
                Event {
                    kind: "move",
                    id: "1563".into(),
                    star: 1,
                },
            ],
            ..Frame::default()
        };
        let untouched = f.clone();
        guard_field_copies(&mut f, &[]);
        assert_eq!(f, untouched);
        guard_field_copies(&mut f, &["7560"]);
        assert_eq!(f.units, untouched.units);
        assert_eq!(f.pieces.len(), 4);
        assert_eq!(f.pieces[0].name.as_deref(), Some("7560"));
        assert_eq!(f.pieces[0].confidence, 0);
        assert_eq!(f.pieces[1].confidence, 0);
        assert_eq!(f.pieces[2..], untouched.pieces[2..]);
        assert_eq!(f.events, untouched.events[1..]);
        let replay = crate::overlay::replay_merges;
        assert_eq!(
            replay(&untouched.pieces[..2]).get("7560"),
            Some(&crate::merge::Merge::Two)
        );
        assert!(!replay(&f.pieces[..2]).contains_key("7560"));
        assert!(!replay(&f.pieces[1..]).contains_key("7560"));
    }
    fn pair() -> (Frame, Frame) {
        // Same 4-2 purchase as the frontend replay. Adjacent cards can include
        // another copy, but only the third slot has actually disappeared.
        let book: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/rounds.json")).unwrap();
        let event = &book["rounds"]["buy"];
        let id = event["shop"][2].as_str().unwrap();
        let mut f = Frame {
            round: Some(event["round"].as_str().unwrap().into()),
            matched: true,
            ..Default::default()
        };
        f.economy.gold = Some(event["gold"].as_u64().unwrap() as u16);
        f.economy.level = Some(event["level"].as_u64().unwrap() as u16);
        f.strip.pc = true;
        f.strip.rail = Some(shop::rail::Rail {
            top: 1222,
            edge: 849,
            clipped: None,
            centers: [343, 449, 555, 661, 767],
        });
        f.strip.ids = ["1558", "2550", id, "3566", id].map(|s| Some(s.into()));
        for (i, p) in event["field"].as_array().unwrap().iter().enumerate() {
            let mut field = piece(
                p[0].as_str().unwrap(),
                10 + i as u8 * 22,
                240 + i as u16 * 55,
            );
            field.star = p[1].as_u64().unwrap() as u8;
            f.pieces.push(field);
        }
        let mut bench = piece(id, 210, 440);
        bench.slot = Some(event["bench"][0][2].as_u64().unwrap() as usize - 1);
        f.pieces.push(bench);
        let mut after = f.clone();
        after.strip.ids[2] = None;
        after.strip.empty[2] = true;
        after.economy.gold = Some(36);
        after.pieces.pop();
        after.pieces[0].star = 2;
        (f, after)
    }

    fn advance(t: &mut Tracks, old: &Frame, new: &mut Frame) {
        let costs = BTreeMap::from([("4558".into(), 4)]);
        let (before, mut now) = (Observation::from_frame(old), Observation::from_frame(new));
        assert!(before.purchase(&now, &costs).is_none());
        let paid = before.merge_payment(&mut now, &costs);
        new.events.clear();
        t.update(new, paid.as_deref().map(Payment::PossibleMerge), &costs);
    }

    fn changes(before: &Frame, after: &Frame) -> Vec<Event> {
        let mut t = Tracks::default();
        t.update(&mut before.clone(), None, &BTreeMap::new());
        let mut next = after.clone();
        advance(&mut t, before, &mut next);
        next.events
    }

    #[test]
    fn payment_does_not_label_a_displaced_piece_of_the_same_star() {
        let (before, _) = pair();
        let mut tracks = Tracks::default();
        tracks.update(&mut before.clone(), None, &BTreeMap::new());
        let mut after = before.clone();
        let slot = (0..9)
            .find(|s| !before.pieces.iter().any(|p| p.slot == Some(*s)))
            .unwrap();
        let mut added = piece("unused", 220, 601);
        added.star = 1;
        added.slot = Some(slot);
        added.name = None;
        added.confidence = 0;
        after.pieces.push(added);
        let id = "4558";
        assert_eq!(
            tracks.purchase_slot(&after, slot, id),
            Some(before.pieces.len())
        );
        // Identical health bars do not prove that the units are the same.
        for i in 0..before.pieces.len() {
            let mut swapped = after.clone();
            swapped.pieces[i].name = Some("another".into());
            assert_eq!(tracks.purchase_slot(&swapped, slot, id), None);
            swapped.pieces[i].name = None;
            assert_eq!(tracks.purchase_slot(&swapped, slot, id), None);
            swapped.pieces[i] = before.pieces[i].clone();
            swapped.pieces[i].recovered = true;
            assert_eq!(tracks.purchase_slot(&swapped, slot, id), None);
        }
        let mut obscured = after.clone();
        obscured.pieces.last_mut().unwrap().overlap = true;
        assert_eq!(tracks.purchase_slot(&obscured, slot, id), None);
        let mut duplicate = after.clone();
        duplicate.pieces[0] = before.pieces[1].clone();
        assert_eq!(tracks.purchase_slot(&duplicate, slot, id), None);
        after.pieces.last_mut().unwrap().name = Some("displaced".into());
        assert_eq!(tracks.purchase_slot(&after, slot, id), None);
        after.pieces.last_mut().unwrap().name = Some(id.into());
        after.pieces.reverse();
        assert_eq!(tracks.purchase_slot(&after, slot, id), Some(0));
        after.round = None;
        assert_eq!(tracks.purchase_slot(&after, slot, id), None);
    }

    #[test]
    fn a_drag_rechecks_small_changes_without_rescanning_an_identical_board() {
        use super::super::{Cache, Pixels, Region};
        let mut cache = Cache::default();
        let region = Region(0, 0, 1000, 1000);
        let scan = |cache: &mut Cache, data: &[u8]| {
            cache.changed(
                3,
                region,
                &Pixels {
                    data,
                    width: 16,
                    height: 16,
                    stride: 16 * 4,
                    bgra: false,
                },
                false,
            )
        };
        let mut data = vec![0u8; 16 * 16 * 4];
        assert!(scan(&mut cache, &data));
        data[..3].fill(255);
        assert!(!scan(&mut cache, &data));
        let mut blocked = piece("one", 12, 661);
        blocked.slot = Some(7);
        blocked.overlap = true;
        cache.data.pieces.push(blocked);
        assert!(scan(&mut cache, &data));
        assert!(!scan(&mut cache, &data));
    }

    #[test]
    fn a_drag_breaks_only_the_occluded_track_and_resets_payment_evidence() {
        let (mut before, mut after) = pair();
        let costs = BTreeMap::from([("4558".into(), 4)]);
        let mut tracks = Tracks::default();
        tracks.update(&mut before, None, &costs);
        let mut dragged = before.clone();
        let slot = dragged.pieces.last().unwrap().slot.unwrap();
        let hidden = dragged.pieces.last_mut().unwrap();
        // Simulate even a perfect feature match. Do not transfer a previous
        // label to the overlap, or let the label escape to another cell.
        hidden.overlap = true;
        hidden.name = None;
        hidden.confidence = 0;
        let mut displaced = hidden.clone();
        displaced.overlap = false;
        displaced.slot = Some((slot + 1) % 9);
        dragged.pieces.push(displaced);
        dragged.pieces[0].name = None;
        dragged.pieces[0].confidence = 0;
        let old = Observation::from_frame(&before);
        let mut now = Observation::from_frame(&dragged);
        assert!(old.purchase(&now, &costs).is_none());
        assert!(old.merge_payment(&mut now, &costs).is_none());
        assert!(now.at.is_none());
        tracks.update(&mut dragged, None, &costs);
        assert!(tracks.observed.is_none() && dragged.events.is_empty());
        assert_eq!(dragged.pieces[0].name, before.pieces[0].name);
        assert!(dragged
            .pieces
            .iter()
            .filter(|p| p.slot.is_some())
            .all(|p| p.name.is_none()));
        // A real promotion spanning the obscured frame has no payment proof.
        advance(&mut tracks, &dragged, &mut after);
        assert!(after.events.is_empty());
        assert!(tracks.observed.is_some());
    }

    #[test]
    fn direct_merge_matches_one_store_slot_one_new_copy_and_one_promotion() {
        let (mut before, mut after) = pair();
        let mut tracks = Tracks::default();
        tracks.update(&mut before, None, &BTreeMap::new());
        after.pieces[0].x += 3;
        after.pieces.reverse();
        let pieces = after.pieces.clone();
        advance(&mut tracks, &before, &mut after);
        assert_eq!(
            after.events,
            [
                Event {
                    kind: "buy",
                    id: "4558".into(),
                    star: 1
                },
                Event {
                    kind: "upgrade",
                    id: "4558".into(),
                    star: 2
                },
            ]
        );
        assert_eq!(after.pieces, pieces);
        advance(&mut tracks, &after.clone(), &mut after);
        assert!(after.events.is_empty());
    }

    #[test]
    fn payment_can_precede_the_badge_but_never_outlives_the_store() {
        let (mut before, mut after) = pair();
        let mut t = Tracks::default();
        let costs = BTreeMap::from([("4558".into(), 4)]);
        t.update(&mut before, None, &costs);
        let mut waiting = after.clone();
        waiting.pieces = before.pieces.clone();
        let mut middle = Observation::from_frame(&waiting);
        let first = Observation::from_frame(&before).merge_payment(&mut middle, &costs);
        assert!(t.unchanged_pair(&waiting.pieces, first.as_deref().unwrap()));
        t.update(
            &mut waiting,
            first.as_deref().map(Payment::PossibleMerge),
            &costs,
        );
        assert!(waiting.events.is_empty());
        let mut again = Observation::from_frame(&waiting);
        middle.merge_payment(&mut again, &costs);
        assert_eq!(again.pending, middle.pending);
        let mut last = Observation::from_frame(&after);
        let paid = again.merge_payment(&mut last, &costs);
        t.update(
            &mut after,
            paid.as_deref().map(Payment::PossibleMerge),
            &costs,
        );
        assert_eq!(after.events.len(), 2);
        assert!(last.pending.is_none());
        // Even a quick, free reroll must cancel the pending transaction.
        let mut next = waiting.strip.clone();
        next.gold = waiting.economy.gold;
        next.ids.swap(0, 3);
        middle.rolled(&next);
        assert!(middle.pending.is_none());
        again.pending.as_mut().unwrap().0 -= Duration::from_secs(4);
        assert!(again.merge_payment(&mut last, &costs).is_none());
    }

    #[test]
    fn direct_merge_requires_an_independently_verified_payment() {
        let (before, after) = pair();
        let no_purchase = |f: &Frame| {
            let e = changes(&before, f);
            assert_eq!(e.len(), 1);
            assert_eq!(e[0].kind, "upgrade");
        };
        let mut occluded = after.clone();
        occluded.strip.empty[2] = false;
        no_purchase(&occluded);
        let mut swapped = after.clone();
        swapped.strip.ids.swap(0, 3);
        no_purchase(&swapped);
        let mut hidden = after.clone();
        hidden.strip.ids[1] = None;
        no_purchase(&hidden);
        hidden.strip.empty[1] = true;
        no_purchase(&hidden);
        let mut price = after.clone();
        for gold in [None, Some(40), Some(38), Some(32)] {
            price.economy.gold = gold;
            no_purchase(&price);
        }
        let mut other = after.clone();
        other.strip.ids = before.strip.ids.clone();
        other.strip.empty[2] = false;
        no_purchase(&other);
        // A new shop, or an empty slot and a gold delta without a promotion,
        // cannot establish a purchase or a star change.
        other.pieces = before.pieces.clone();
        other.strip.ids.rotate_left(1);
        assert!(changes(&before, &other).is_empty());
        other.strip = after.strip.clone();
        assert!(changes(&before, &other).is_empty());
    }

    #[test]
    fn direct_merge_discards_ambiguous_pieces_and_broken_boundaries() {
        let (before, after) = pair();
        for invalidate in [
            |f: &mut Frame| f.pieces[0].name = None,
            |f: &mut Frame| f.pieces[1].confidence = 81,
            |f: &mut Frame| f.pieces[0].star = 0,
            |f: &mut Frame| f.pieces[1].recovered = true,
            |f: &mut Frame| f.pieces[0].x += 42,
            |f: &mut Frame| f.pieces[1].y += 54,
            |f: &mut Frame| f.pieces[1].name = Some("5557".into()),
            |f: &mut Frame| f.pieces[1].x = f.pieces[0].x,
            |f: &mut Frame| f.round = Some("4-3".into()),
            |f: &mut Frame| f.economy.level = Some(9),
            |f: &mut Frame| f.combat = true,
            |f: &mut Frame| f.scout = true,
            |f: &mut Frame| f.replay = true,
            |f: &mut Frame| f.draft = true,
        ] {
            let mut next = after.clone();
            invalidate(&mut next);
            assert!(!changes(&before, &next)
                .iter()
                .any(|e| matches!(e.kind, "buy" | "upgrade")));
            let mut first = before.clone();
            invalidate(&mut first);
            assert!(!changes(&first, &after)
                .iter()
                .any(|e| matches!(e.kind, "buy" | "upgrade")));
        }
    }

    #[test]
    fn natural_merge_and_cascade_count_the_actual_copies() {
        let (mut before, mut after) = pair();
        let mut extra = before.pieces.last().unwrap().clone();
        extra.slot = Some(5);
        before.pieces.push(extra.clone());
        let natural = changes(&before, &after);
        assert_eq!(natural.len(), 1);
        assert_eq!(natural[0].kind, "upgrade");
        before.pieces.pop();
        extra.star = 2;
        before.pieces.push(extra.clone());
        after.pieces.push(extra.clone());
        let changes_to_two = changes(&before, &after);
        assert_eq!(changes_to_two.len(), 2);
        assert_eq!(changes_to_two[1].star, 2);
        after.pieces.pop();
        after.pieces[0].star = 3;
        assert!(changes(&before, &after).is_empty());
        extra.slot = Some(6);
        before.pieces.push(extra);
        let cascade = changes(&before, &after);
        assert_eq!(cascade.len(), 2);
        assert_eq!(cascade[0].kind, "buy");
        assert_eq!(cascade[1].kind, "upgrade");
        assert_eq!(cascade[1].star, 3);
    }
    #[test]
    fn recovery_defers_to_full_bars_and_requires_position() {
        let mut t = Tracks::default();
        let mut f = Frame {
            round: Some("2-1".into()),
            pieces: vec![piece("a", 76, 430)],
            ..Default::default()
        };
        let costs = BTreeMap::new();
        t.update(&mut f, None, &costs);
        let mut weak = piece("a", 76, 430);
        weak.name = None;
        weak.recovered = true;
        let mut strong = weak.clone();
        strong.recovered = false;
        f.pieces = vec![weak.clone(), strong];
        t.update(&mut f, None, &costs);
        assert!(f.pieces[0].name.is_none() && f.pieces[1].name.is_some());
        f.pieces = vec![weak.clone()];
        t.update(&mut f, None, &costs);
        assert_eq!(f.pieces[0].name.as_deref(), Some("a"));
        weak.x = 690;
        f.pieces = vec![weak];
        t.update(&mut f, None, &costs);
        assert!(f.pieces[0].name.is_none());
    }

    #[test]
    fn follows_unique_patches_and_rejects_ties_and_boundaries() {
        let mut t = Tracks::default();
        let costs = BTreeMap::from([("5".to_string(), 3)]);
        let mut f = Frame {
            round: Some("3-1".into()),
            pieces: vec![piece("4", 38, 300), piece("5", 150, 450)],
            ..Default::default()
        };
        f.economy.gold = Some(20);
        f.strip.ids = ["1", "2", "3", "4", "5"].map(|x| Some(x.into()));
        t.update(&mut f, None, &costs);
        f.pieces[0].name = None;
        f.pieces[0].x = 640;
        f.pieces[0].feature.fill(43);
        t.update(&mut f, None, &costs);
        assert_eq!(f.pieces[0].name.as_deref(), Some("4"));
        assert_eq!(f.events[0].kind, "move");
        f.events.clear();
        f.pieces.pop();
        f.economy.gold = Some(23);
        t.update(&mut f, None, &costs);
        assert_eq!(f.events[0].kind, "sell");
        f.pieces.push(piece("4", 43, 360));
        t.update(&mut f, None, &costs);
        f.pieces.remove(0);
        f.pieces[0].name = None;
        t.update(&mut f, None, &costs);
        assert!(f.pieces[0].name.is_none());
        f.pieces = vec![piece("4", 38, 300), piece("4", 43, 360)];
        t.update(&mut f, None, &costs);
        f.pieces.pop();
        f.pieces[0].star = 2;
        f.events.clear();
        t.update(&mut f, None, &costs);
        assert_eq!(f.events[0].kind, "upgrade");
        f.round = Some("3-2".into());
        f.pieces[0].name = None;
        t.update(&mut f, None, &costs);
        assert!(f.pieces[0].name.is_none());
    }
}
