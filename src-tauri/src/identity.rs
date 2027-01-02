//! Optional, season-bound PC piece classifier. Only sees crops of verified bars.
use super::{pieces::Piece, Pack, Roster};
use anyhow::{ensure, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use ort::{session::Session, value::Tensor};
use serde::Deserialize;
use std::{collections::VecDeque, path::Path, sync::OnceLock};

const PIXELS: usize = 40 * 48;
const MODEL: &str = "identity.onnx";

#[derive(Clone, Debug, PartialEq)]
struct Prediction {
    id: String,
    score: f32,
}

impl Prediction {
    fn applicable(&self, contour_only: bool) -> bool {
        // A faint crest admits many more blurred and overlapping bodies.
        // Keep the original model gate and require stronger evidence here.
        !contour_only || self.score >= 0.99995
    }
}

#[derive(Deserialize)]
struct Spec {
    format: u8,
    set: u64,
    roster: Vec<(String, String)>,
    ids: Vec<String>,
    threshold: f32,
    sha256: String,
}
impl Spec {
    fn valid(&self, r: &Roster) -> bool {
        self.format == 1
            && self.set == r.set
            && self.roster == r.labels
            && (0.95..1.).contains(&self.threshold)
            && (2..=r.labels.len()).contains(&self.ids.len())
            && self.ids.windows(2).all(|w| w[0] < w[1])
            && self
                .ids
                .iter()
                .all(|id| r.labels.iter().any(|(n, _)| n == id))
    }
    fn enabled(&self, id: &str) -> bool {
        !crate::season_rules::withdrawn_identity_label(self.set, &self.sha256, id, &self.roster)
    }

    fn decode(&self, row: &[f32]) -> Option<Prediction> {
        if row.len() != self.ids.len() + 1 || !row.iter().all(|x| x.is_finite()) {
            return None;
        }
        let (i, top) = row.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        let id = self.ids.get(i.checked_sub(1)?)?;
        // Abstain on a withdrawn winner. Never promote the runner-up or
        // change its original probability by removing an output column.
        if !self.enabled(id) {
            return None;
        }
        let p = 1. / row.iter().map(|v| (v - top).exp()).sum::<f32>();
        (p >= self.threshold).then(|| Prediction {
            id: id.clone(),
            score: p,
        })
    }
}

struct CachedCrop {
    pixels: String,
    aligned: bool,
    label: Option<Prediction>,
}

impl CachedCrop {
    fn matches(&self, pixels: &str, aligned: bool) -> bool {
        self.aligned == aligned && self.pixels == pixels
    }
}

pub(super) struct Classifier {
    pack: Pack,
    spec: Spec,
    net: OnceLock<Option<Session>>,
    // Equal RGB previews can have different model inputs on a 2K board and bench.
    cache: VecDeque<CachedCrop>,
}

impl Classifier {
    pub(super) fn open(root: &Path, roster: &Roster) -> Option<Self> {
        Self::read(&root.join("identity"), None, roster)
    }

    pub(super) fn bundled(
        dir: &Path,
        manifest: &serde_json::Value,
        roster: &Roster,
    ) -> Option<Self> {
        Self::read(dir, Some(manifest), roster)
    }

    pub(super) fn read(
        dir: &Path,
        manifest: Option<&serde_json::Value>,
        roster: &Roster,
    ) -> Option<Self> {
        let (pack, spec) = Pack::classifier(
            dir,
            manifest,
            "identity.json",
            MODEL,
            (super::IDENTITY_SPEC_BYTES, super::IDENTITY_MODEL_BYTES),
            |s: &Spec| &s.sha256,
        )
        .ok()?;
        if !spec.valid(roster) {
            return None;
        }
        Some(Self {
            pack,
            spec,
            net: OnceLock::new(),
            cache: VecDeque::new(),
        })
    }

    pub(super) fn coverage(&self) -> super::IdentityCoverage {
        let (active, withdrawn) = self
            .spec
            .ids
            .iter()
            .cloned()
            .partition(|id| self.spec.enabled(id));
        super::IdentityCoverage { active, withdrawn }
    }

    pub(super) fn ready(&self) -> bool {
        self.net.get().is_some_and(Option::is_some)
    }

    #[cfg(test)]
    pub(super) fn clear_previews(&mut self) {
        self.cache.clear();
    }

    #[cfg(test)]
    pub(super) fn verify(&mut self) -> Result<()> {
        self.predict(vec![0.; 2 * 3 * PIXELS], 2)?;
        Ok(())
    }

    fn predict(&mut self, input: Vec<f32>, n: usize) -> Result<Vec<Option<Prediction>>> {
        self.net.get_or_init(|| self.pack.load(MODEL).ok());
        let Some(Some(net)) = self.net.get_mut() else {
            anyhow::bail!("未加载弈子模型")
        };
        let out = net.run(ort::inputs![Tensor::from_array(([n, 3, 48, 40], input))?])?;
        let (shape, values) = out[0].try_extract_tensor::<f32>()?;
        let cols = self.spec.ids.len() + 1;
        ensure!(**shape == [n as i64, cols as i64] && values.iter().all(|v| v.is_finite()));
        Ok(values
            .chunks_exact(cols)
            .map(|row| self.spec.decode(row))
            .collect())
    }

    pub(super) fn fill(
        &mut self,
        pieces: &mut [Piece],
        high_res: bool,
        visible: impl Fn(&Piece) -> bool,
    ) {
        if self.net.get().is_some_and(Option::is_none) {
            return;
        }
        let mut pending = Vec::new();
        let mut input = Vec::new();
        for p in pieces
            .iter_mut()
            .filter(|p| p.name.is_none() && p.direct_bar() && p.star > 0 && visible(p))
            .take(20)
        {
            let aligned = high_res && p.slot.is_none();
            if let Some(hit) = self
                .cache
                .iter()
                .rev()
                .find(|entry| entry.matches(&p.preview, aligned))
            {
                accept(p, &hit.label);
                continue;
            }
            let Ok(rgb) = STANDARD.decode(&p.preview) else {
                continue;
            };
            if rgb.len() != PIXELS * 3 {
                continue;
            }
            append_crop(&mut input, &rgb);
            if aligned {
                align_field(&mut input);
            }
            pending.push((p, aligned));
        }
        if pending.is_empty() {
            return;
        }
        let Ok(ids) = self.predict(input, pending.len()) else {
            // A broken or incompatible local model must not retry on every frame.
            if let Some(net) = self.net.get_mut() {
                *net = None;
            }
            return;
        };
        for ((p, aligned), id) in pending.into_iter().zip(ids) {
            accept(p, &id);
            if self.cache.len() == 48 {
                self.cache.pop_front();
            }
            self.cache.push_back(CachedCrop {
                pixels: p.preview.clone(),
                aligned,
                label: id,
            });
        }
    }
}

// Suppress single-pixel highlights after nearest-neighbour sampling at 2K.
// Use a small separable [1,8,1] filter and preserve the borders.
fn append_crop(input: &mut Vec<f32>, rgb: &[u8]) {
    let mut tmp = [0u16; PIXELS];
    for c in 0..3 {
        for (i, v) in tmp.iter_mut().enumerate() {
            let x = 3 * i + c;
            *v = if i % 40 == 0 || i % 40 == 39 {
                10 * u16::from(rgb[x])
            } else {
                u16::from(rgb[x - 3]) + 8 * u16::from(rgb[x]) + u16::from(rgb[x + 3])
            };
        }
        input.extend((0..PIXELS).map(|i| {
            let value = if (40..PIXELS - 40).contains(&i) {
                tmp[i - 40] + 8 * tmp[i] + tmp[i + 40]
            } else {
                10 * tmp[i]
            };
            f32::from(value) / 12750. - 1.
        }));
    }
}

// The 2K PC field camera places the body one sample above and left of
// the training crop. Replicate the edges without changing calibration previews.
fn align_field(input: &mut [f32]) {
    let first = input.len() - 3 * PIXELS;
    for plane in input[first..].as_chunks_mut::<PIXELS>().0 {
        plane.copy_within(..PIXELS - 40, 40);
        for row in plane.as_chunks_mut::<40>().0 {
            row.copy_within(..39, 1);
        }
    }
}

fn accept(p: &mut Piece, label: &Option<Prediction>) {
    // Apply the gate even on a cache hit. The crop starts below the bar,
    // so the exact same RGB data can accompany a different crest.
    if let Some(prediction) = label.as_ref().filter(|v| v.applicable(p.contour_only)) {
        p.name = Some(prediction.id.clone());
        // Below the tracking and bench-sale thresholds. This isn't an observed name.
        p.confidence = 86;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "local S19 identity model, PC replay and matching Vision runtime"]
    fn identity_cpu() -> anyhow::Result<()> {
        use crate::{
            capture::Pixels,
            reader::{
                pieces::{detect, BarStyle},
                vision::Local,
            },
        };
        use std::time::Instant;
        let dir = Path::new("../.work/sync-test");
        let db = crate::data::load(dir).expect("missing library");
        let mut local = Local::open(&dir.join("img"), &db);
        local.select_replay_identity()?;
        let mut model = local.identity.expect("identity sidecar");
        let im = image::open("../.work/pc_replay/s27.png")?.to_rgba8();
        let src = Pixels {
            data: im.as_raw(),
            width: 2560,
            height: 1440,
            stride: 2560 * 4,
            bgra: false,
        };
        let pieces = detect(&src, BarStyle::Desktop);
        assert_eq!(pieces.len(), 10);
        let mut expected = pieces.clone();
        model.fill(&mut expected, true, |_| true);
        assert!(model.ready() && expected.iter().any(|p| p.confidence == 86));
        for cached in [false, true] {
            let mut timings = Vec::new();
            for _ in 0..80 {
                if !cached {
                    model.cache.clear();
                }
                let mut batch = pieces.clone();
                let start = Instant::now();
                model.fill(&mut batch, true, |_| true);
                timings.push(start.elapsed().as_micros());
                assert_eq!(batch, expected);
            }
            timings.sort();
            println!(
                "10 pieces, cached={cached}, median {} us, p95 {} us",
                timings[40], timings[75]
            );
        }
        // A 1080p read must miss any 2K-aligned field entries while retaining
        // reusable bench crops. Compare with a completely cold unaligned pass.
        let mut changed = pieces.clone();
        model.fill(&mut changed, false, |_| true);
        assert!(pieces
            .iter()
            .filter(|p| p.star > 0 && p.slot.is_none())
            .all(|p| [true, false].into_iter().all(|aligned| model
                .cache
                .iter()
                .any(|entry| entry.matches(&p.preview, aligned)))));
        model.cache.clear();
        let mut cold = pieces.clone();
        model.fill(&mut cold, false, |_| true);
        assert_eq!(cold, changed);
        let mut hidden = pieces.clone();
        model.fill(&mut hidden, true, |_| false);
        assert_eq!(hidden, pieces);
        let mut skip = pieces;
        for (i, p) in skip.iter_mut().enumerate() {
            match i % 4 {
                0 => p.recovered = true,
                1 => p.star = 0,
                2 => p.overlap = true,
                _ => {
                    p.name = Some("manual".into());
                    p.confidence = 99;
                }
            }
        }
        let old = skip.clone();
        model.fill(&mut skip, true, |_| true);
        assert_eq!(skip, old);
        Ok(())
    }
    #[test]
    fn exact_cache_distinguishes_field_alignment_including_unknown_predictions() {
        let name = Prediction {
            id: "1".into(),
            score: 0.999,
        };
        assert!(name.applicable(false));
        assert!(!name.applicable(true));
        assert!(Prediction {
            score: 0.99999,
            ..name.clone()
        }
        .applicable(true));
        for label in [Some(name), None] {
            let item = CachedCrop {
                pixels: "same".to_string(),
                aligned: true,
                label,
            };
            assert!(item.matches("same", true));
            assert!(!item.matches("same", false));
            assert!(!item.matches("other", true));
        }
    }

    #[test]
    fn normalize_and_filter_rgb_in_planar_order() {
        let mut input = Vec::new();
        let mut rgb = [0; PIXELS * 3];
        for p in rgb.as_chunks_mut::<3>().0 {
            p[0] = 255;
        }
        rgb[3 * 41 + 1] = 255;
        append_crop(&mut input, &rgb);
        assert_eq!(input.len(), 3 * PIXELS);
        assert!(input[..PIXELS].iter().all(|x| *x == 1.));
        assert!(input[2 * PIXELS..].iter().all(|x| *x == -1.));
        assert!((input[PIXELS + 41] - 0.28).abs() < 1e-6);
        assert!((input[PIXELS + 42] + 0.84).abs() < 1e-6);
        align_field(&mut input);
        assert!((input[PIXELS + 82] - 0.28).abs() < 1e-6);
        assert_eq!(input[PIXELS + 41], -1.);
    }

    #[test]
    fn withdrawn_class_never_falls_through_to_another_name() {
        let mut s = Spec {
            format: 1,
            set: 19,
            roster: vec![
                ("1550".into(), "伊莉丝".into()),
                ("1551".into(), "纳尔".into()),
            ],
            ids: vec!["1550".into(), "1551".into()],
            threshold: 0.95,
            sha256: "7ca5198c246767b1d9e19f8d5f5fbfa33c60ea29a7b58b31f964d2fe93ba2841".into(),
        };
        let row = [-8., 21., 10.];
        assert!(!s.enabled("1550"));
        assert!(s.decode(&row).is_none());
        assert_eq!(s.decode(&[-8., 1., 10.]).unwrap().id, "1551");
        assert!(s.decode(&[-8., 9., 10.]).is_none());
        s.set += 1;
        assert_eq!(s.decode(&row).unwrap().id, "1550");
        s.set -= 1;
        s.roster[0].1 = "不同弈子".into();
        assert!(s.enabled("1550"));
        s.roster[0].1 = "伊莉丝".into();
        s.sha256 = "0".repeat(64);
        assert!(s.enabled("1550"));
    }

    #[test]
    fn reject_unknown_ambiguous_and_stale() {
        let r = Roster {
            set: 19,
            labels: vec![("1".into(), "甲".into()), ("2".into(), "乙".into())],
        };
        let mut s = Spec {
            format: 1,
            set: 19,
            roster: r.labels.clone(),
            ids: vec!["1".into(), "2".into()],
            threshold: 0.95,
            sha256: String::new(),
        };
        assert!(s.valid(&r));
        assert_eq!(s.decode(&[-3., -2., 10.]).unwrap().id, "2");
        for row in [[12., 0., 0.], [0., 10., 10.], [0., f32::NAN, 10.]] {
            assert_eq!(s.decode(&row), None);
        }
        s.set = 16;
        assert!(!s.valid(&r));
        s.set = 19;
        s.roster[0].1 = "丙".into();
        assert!(!s.valid(&r));
        s.roster = r.labels.clone();
        s.ids[1] = "1".into();
        assert!(!s.valid(&r));
        s.ids[1] = "3".into();
        assert!(!s.valid(&r));
    }
}
