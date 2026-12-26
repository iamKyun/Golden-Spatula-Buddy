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
#[derive(Default)]
pub struct Tracks {
    prev: Vec<Piece>,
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
    pub fn update(&mut self, f: &mut Frame, bought: Option<&str>, costs: &BTreeMap<String, u16>) {
        if f.combat {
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
        }
        let mut add = |kind, id: &str, star| {
            f.events.push(Event {
                kind,
                id: id.into(),
                star,
            })
        };
        if let Some(id) = bought {
            add("buy", id, 1);
        }
        let mut next = f.pieces.clone();
        let dt = self
            .at
            .map_or(1., |t| t.elapsed().as_secs_f32().clamp(0.1, 4.));
        let mut motion: Vec<_> = next
            .iter()
            .map(|p| [Axis::at(p.x), Axis::at(p.y)])
            .collect();
        let mut used = vec![false; self.prev.len()];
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
        for b in &f.pieces {
            let Some(id) = b.name.as_deref() else {
                continue;
            };
            if (2..=3).contains(&b.star)
                && self
                    .prev
                    .iter()
                    .filter(|a| a.name == b.name && a.star + 1 == b.star)
                    .count()
                    >= 2
                && self
                    .prev
                    .iter()
                    .filter(|a| a.name == b.name && a.star == b.star)
                    .count()
                    < f.pieces
                        .iter()
                        .filter(|a| a.name == b.name && a.star == b.star)
                        .count()
            {
                add("upgrade", id, b.star);
            }
        }
        if current
            && !self.prev.iter().chain(&f.pieces).any(|p| p.recovered)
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
            name: Some(id.into()),
        }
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
