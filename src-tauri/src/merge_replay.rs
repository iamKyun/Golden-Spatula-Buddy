//! Ask the native board what would merge if one matching card arrived.
//! Masked frames cannot establish stock, budget, actual purchases or timing.
use super::{Frame, Piece};
use crate::overlay::replay_merges;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug)]
pub(super) struct Score {
    labelled: usize,
    correct: usize,
    pending: usize,
    conflict: usize,
    unverified: usize,
    recovered: usize,
    lost: usize,
    new_conflict: usize,
    new_unverified: usize,
}

type Predictions = BTreeMap<String, u8>;
type Label<'a> = Option<(&'a str, u8)>;

fn expected(frame: &Frame) -> Predictions {
    // Only primary, independently annotated positions enter the reference.
    let mut by_id = BTreeMap::<&str, Vec<u8>>::new();
    for ((_, _, _, id), &star) in frame.labels.iter().zip(&frame.stars) {
        if id != "?" {
            by_id.entry(id).or_default().push(star);
        }
    }
    by_id
        .into_iter()
        .filter_map(|(id, stars)| {
            let singles = stars.iter().filter(|&&s| s == 1).count();
            let pairs = stars.iter().filter(|&&s| s == 2).count();
            if singles != 2 || pairs > 2 || singles + pairs != stars.len() {
                return None;
            }
            Some((id.to_owned(), if pairs == 2 { 3 } else { 2 }))
        })
        .collect()
}

#[derive(Default)]
struct Checks {
    correct: BTreeSet<String>,
    pending: BTreeSet<String>,
    conflict: BTreeSet<String>,
    unverified: BTreeSet<String>,
}

fn check(expected: &Predictions, pieces: &[Piece], labels: &[Label<'_>]) -> Checks {
    assert_eq!(pieces.len(), labels.len());
    let mut checks = Checks::default();
    for (id, target) in replay_merges(pieces) {
        let mut missing = false;
        let mut conflict = false;
        // A matching name elsewhere cannot excuse using a wrong square.
        for (p, label) in pieces.iter().zip(labels) {
            if p.name.as_ref() != Some(&id) {
                continue;
            }
            match label {
                Some((known, star)) => {
                    missing |= *known == "?" || *star == 0;
                    conflict |= *known != "?" && *known != id || *star != 0 && *star != p.star;
                }
                None => missing = true,
            }
        }
        if conflict {
            checks.conflict.insert(id);
        } else if missing || !expected.contains_key(&id) {
            checks.unverified.insert(id);
        } else if target == crate::merge::Merge::Pending {
            checks.pending.insert(id);
        } else if target.exact() != Some(expected[&id]) {
            checks.conflict.insert(id);
        } else {
            checks.correct.insert(id);
        }
    }
    checks
}

impl Score {
    fn record(&mut self, count: usize, before: &Checks, after: &Checks) {
        self.labelled += count;
        self.correct += after.correct.len();
        self.pending += after.pending.len();
        self.conflict += after.conflict.len();
        self.unverified += after.unverified.len();
        self.recovered += after.correct.difference(&before.correct).count();
        self.lost += before.correct.difference(&after.correct).count();
        self.new_conflict += after.conflict.difference(&before.conflict).count();
        self.new_unverified += after.unverified.difference(&before.unverified).count();
    }
    pub(super) fn clean(&self) -> bool {
        self.lost + self.new_conflict + self.new_unverified == 0
    }
}

fn regressions(before: &Checks, after: &Checks) -> Vec<(&'static str, String)> {
    let changed = |a: &BTreeSet<String>, b: &BTreeSet<String>, why| {
        a.difference(b)
            .map(|id| (why, id.clone()))
            .collect::<Vec<_>>()
    };
    let mut rows = changed(&before.correct, &after.correct, "lost");
    rows.extend(changed(&after.conflict, &before.conflict, "conflict"));
    rows.extend(changed(&after.unverified, &before.unverified, "unverified"));
    rows
}

pub(super) fn compare(
    frame_index: usize,
    scores: &mut [Score; 3],
    frame: &Frame,
    labels: &[Label<'_>],
    base: &[Piece],
    trial: &[Piece],
    badges: Option<&[Piece]>,
) {
    if frame.stars.is_empty() {
        return;
    }
    let reference = expected(frame);
    let before = check(&reference, base, labels);
    scores[0].record(reference.len(), &before, &before);
    let mut compare_one = |index: usize, kind: &str, pieces: &[Piece]| {
        let after = check(&reference, pieces, labels);
        for (why, id) in regressions(&before, &after) {
            let stars = frame
                .labels
                .iter()
                .zip(&frame.stars)
                .filter_map(|(label, star)| (label.3 == id).then_some(*star))
                .collect::<Vec<_>>();
            let read = pieces
                .iter()
                .filter_map(|p| (p.name.as_ref() == Some(&id)).then_some(p.star))
                .collect::<Vec<_>>();
            eprintln!(
                "merge frame {frame_index} {kind} {why} id {id} expected {stars:?} got {read:?}"
            );
        }
        scores[index].record(reference.len(), &before, &after);
    };
    compare_one(1usize, "identity", trial);
    if let Some(proposed) = badges {
        compare_one(2usize, "badge", proposed);
    }
}

#[test]
fn merge_replay_requires_two_verified_positions_and_counts_lost_advice() {
    let mut one = super::empty_piece();
    one.star = 1;
    one.name = Some("1554".into());
    one.confidence = 86;
    let mut bench = one.clone();
    bench.slot = Some(2);
    let mut frame = Frame {
        file: String::new(),
        labels: vec![
            (400, 450, "f".into(), "1554".into()),
            (400, 655, "b".into(), "1554".into()),
        ],
        stars: vec![1, 1],
    };
    let expected_pair = expected(&frame);
    let labels = [Some(("1554", 1)); 2];
    let before = check(&expected_pair, &[one.clone(), one.clone()], &labels);
    let pieces = [one.clone(), bench.clone()];
    let after = check(&expected_pair, &pieces, &labels);
    let mut score = Score::default();
    score.record(1, &before, &after);
    assert_eq!((score.correct, score.recovered), (1, 1));
    assert!(score.clean());
    assert!(check(&expected_pair, &pieces, &[labels[0], None])
        .unverified
        .contains("1554"));
    let wrong = check(&expected_pair, &pieces, &[labels[0], Some(("1555", 1))]);
    score.record(1, &after, &wrong);
    assert_eq!((score.lost, score.new_conflict), (1, 1));
    assert!(!score.clean());
    assert_eq!(
        regressions(&after, &wrong),
        [("lost", "1554".into()), ("conflict", "1554".into())]
    );
    assert!(regressions(&wrong, &after).is_empty());
    let uncertain = check(&expected_pair, &pieces, &[labels[0], None]);
    assert_eq!(
        regressions(&before, &uncertain),
        [("unverified", "1554".into())]
    );
    let mut low = bench.clone();
    low.confidence = 81;
    assert!(check(&expected_pair, &[one.clone(), low], &labels)
        .correct
        .is_empty());
    frame.stars.extend([2, 2]);
    frame.labels.extend([
        (401, 655, "b".into(), "1554".into()),
        (402, 655, "b".into(), "1554".into()),
    ]);
    let three = expected(&frame);
    assert_eq!(three["1554"], 3);
    assert!(check(&three, &pieces, &labels).conflict.contains("1554"));
    let mut a = bench.clone();
    a.slot = Some(3);
    a.star = 2;
    let mut b = a.clone();
    b.slot = Some(4);
    // A visible badge is not a name. Do not count a tier prediction as
    // correct just because the third single will start a merge.
    let mut partial = [one.clone(), bench.clone(), a.clone(), b.clone()];
    partial[2].name = None;
    partial[3].confidence = 70;
    let all = [labels[0], labels[1], Some(("1554", 2)), Some(("1554", 2))];
    let unresolved = check(&three, &partial, &all);
    assert!(unresolved.correct.is_empty() && unresolved.conflict.is_empty());
    assert!(unresolved.pending.contains("1554"));
    let mut stats = Score::default();
    stats.record(1, &after, &unresolved);
    assert_eq!((stats.correct, stats.pending, stats.lost), (0, 1, 1));
    assert!(!stats.clean());
    partial[3].star = 1;
    assert!(check(&three, &partial, &all).conflict.contains("1554"));
    assert!(check(
        &three,
        &[one, bench, a, b],
        &[labels[0], labels[1], Some(("1554", 2)), Some(("1554", 2))]
    )
    .correct
    .contains("1554"));
}
