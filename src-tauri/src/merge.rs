//! A third one-star guarantees a merge. It does not always prove the
//! final tier when two-star copies could be hiding in unread positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Merge {
    Pending,
    Two,
    Three,
}

impl Merge {
    pub(crate) fn predict(
        stars: impl Iterator<Item = Option<u8>>,
        hidden_twos: usize,
    ) -> Option<Self> {
        let (mut singles, mut twos) = (0, 0);
        for star in stars {
            match star {
                Some(1) => singles += 1,
                Some(2) => twos += 1,
                _ => return None,
            }
        }
        match (singles, twos) {
            (2, 2) => Some(Self::Three),
            (2, 0..=1) if hidden_twos >= 2 - twos => Some(Self::Pending),
            (2, 0..=1) => Some(Self::Two),
            _ => None,
        }
    }

    pub(crate) fn exact(self) -> Option<u8> {
        match self {
            Self::Pending => None,
            Self::Two => Some(2),
            Self::Three => Some(3),
        }
    }
}

#[test]
fn a_verified_pair_only_predicts_the_tier_when_the_evidence_is_complete() {
    use Merge::*;
    let predict = |stars: &[u8], n| Merge::predict(stars.iter().copied().map(Some), n);
    assert_eq!(predict(&[1, 1], 1), Some(Two));
    assert_eq!(predict(&[1, 1], 2), Some(Pending));
    assert_eq!(predict(&[1, 2, 1], 1), Some(Pending));
    assert_eq!(predict(&[1, 2, 1], 0), Some(Two));
    assert_eq!(predict(&[2, 1, 2, 1], 8), Some(Three));
    for stars in [
        &[1][..],
        &[1, 1, 1],
        &[1, 1, 0],
        &[1, 1, 3],
        &[2, 2, 2, 1, 1],
    ] {
        assert_eq!(predict(stars, 2), None);
    }
    assert_eq!(
        Merge::predict([Some(1), Some(1), None].into_iter(), 1),
        None
    );
    assert_eq!(Pending.exact(), None);
}
