//! Test-only probe of a frozen star classifier at positions returned by the
//! normal detector. Annotation coordinates are never used to crop the image.
use super::{dataset_file, Local, Piece, Pixels};
use crate::reader::{
    readouts::rgb,
    vision::{digest, named_experiment, Pack},
};
use anyhow::{ensure, Context, Result};
use ort::{session::Session, value::Tensor};
use serde::Deserialize;
use std::{fs, path::Path};

const W: usize = 40;
const H: usize = 26;

#[derive(Deserialize)]
struct Frozen {
    schema: u8,
    experiment_only: bool,
    threshold: f32,
    labels: Vec<u8>,
    supported: Vec<u8>,
    training_recordings: Vec<usize>,
    model: String,
}

impl Frozen {
    fn validate(&self) -> Result<()> {
        ensure!(self.schema == 1 && self.experiment_only && self.labels == [0, 1, 2, 3]);
        ensure!(self.training_recordings.len() == 4 && !self.supported.is_empty());
        ensure!(self
            .supported
            .iter()
            .copied()
            .eq((1..=3).filter(|&s| self.training_recordings[s as usize] >= 2)));
        ensure!([0.9, 0.95, 0.97, 0.98, 0.99, 0.995, 0.999].contains(&self.threshold));
        Ok(())
    }

    fn decode(&self, p: &[f32]) -> Result<u8> {
        ensure!(p.len() == 4 && p.iter().all(|v| (0.0..=1.0).contains(v)));
        ensure!((p.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        Ok(self
            .supported
            .iter()
            .copied()
            .find(|&s| p[s as usize] >= self.threshold)
            .unwrap_or(0))
    }
}

pub(super) struct Trial {
    net: Session,
    frozen: Frozen,
    classifier: Local,
    pub(super) zones: [Score; 2],
    pub(super) unlabelled: usize,
}

impl Trial {
    pub(super) fn open(icons: &Path, db: &serde_json::Value) -> Result<Option<Self>> {
        let Some(name) = std::env::var_os("BUDDY_BADGE_TRIAL") else {
            return Ok(None);
        };
        let root = named_experiment(
            Path::new("../.work/ml/experiments"),
            name.to_str().context("invalid badge trial name")?,
        )?;
        let dir = named_experiment(&root, "badges")?;
        let manifest = dataset_file(&dir, "frozen.json")?;
        let seal = dataset_file(&dir, "frozen.json.sha256")?;
        let model = dataset_file(&dir, "candidate.onnx")?;
        ensure!(fs::metadata(&manifest)?.len() <= 256 * 1024 && fs::metadata(&seal)?.len() <= 128);
        ensure!((1..=512 * 1024).contains(&fs::metadata(model)?.len()));
        let bytes = fs::read(manifest)?;
        ensure!(fs::read_to_string(seal)?.trim() == digest(&bytes));
        let frozen: Frozen = serde_json::from_slice(&bytes)?;
        frozen.validate()?;
        let mut classifier = Local::open(icons, db);
        classifier.select_replay_identity()?;
        let pack = Pack {
            dir,
            manifest: serde_json::json!({"candidate.onnx": frozen.model}),
        };
        Ok(Some(Self {
            net: pack.load("candidate.onnx")?,
            frozen,
            classifier,
            zones: Default::default(),
            unlabelled: 0,
        }))
    }

    pub(super) fn supplement(&mut self, src: &Pixels, original: &[Piece]) -> Result<Vec<Piece>> {
        ensure!(
            supported_size(src),
            "unsupported board size for badge comparison"
        );
        let mut next = original.to_vec();
        let mut input = Vec::new();
        let mut pending = Vec::new();
        for (index, p) in original.iter().enumerate() {
            if eligible(p) && patch(&mut input, p, src) {
                pending.push(index);
            }
        }
        let n = pending.len();
        if n == 0 {
            return Ok(next);
        }
        let result = self
            .net
            .run(ort::inputs![Tensor::from_array(([n, 3, H, W], input))?])?;
        let (shape, scores) = result[0].try_extract_tensor::<f32>()?;
        ensure!(**shape == [n as i64, 4]);
        let mut added = Vec::new();
        let mut indices = Vec::new();
        for (index, values) in pending.into_iter().zip(scores.as_chunks::<4>().0) {
            let star = self.frozen.decode(values)?;
            if star != 0 {
                added.push(Piece {
                    star,
                    ..original[index].clone()
                });
                indices.push(index);
            }
        }
        // Keep the original decisions intact, including old abstentions.
        for batch in added.chunks_mut(20) {
            self.classifier.identify(batch, src.width >= 2400, |_| true);
        }
        for (index, piece) in indices.into_iter().zip(added) {
            next[index] = piece;
        }
        Ok(next)
    }
}

fn eligible(p: &Piece) -> bool {
    p.star == 0 && p.direct_bar() && p.name.is_none()
}

fn supported_size(src: &Pixels) -> bool {
    matches!(
        (src.width, src.height),
        (1280, 720) | (1920, 1080) | (2560, 1440)
    )
}

fn patch(out: &mut Vec<f32>, p: &Piece, src: &Pixels) -> bool {
    let (w, h) = (src.width, src.height);
    if !supported_size(src) || src.stride < w * 4 || src.data.len() < h.saturating_mul(src.stride) {
        return false;
    }
    let center = |p: u16, size: usize| ((2 * usize::from(p) + 1) * size - 1) / 2000;
    let margin = (w + 100) / 200;
    let (cx, cy) = (center(p.x, w), center(p.y, h));
    let left = margin + w * 56 / 1000 / 2;
    let (pw, ph) = ((W * h + 540) / 1080, (H * h + 540) / 1080);
    if cx < left || cy < margin || cx - left + pw > w || cy - margin + ph > h {
        return false;
    }
    let image = image::RgbImage::from_fn(pw as u32, ph as u32, |x, y| {
        image::Rgb(rgb(src, cx - left + x as usize, cy - margin + y as usize))
    });
    let tile = image::imageops::resize(
        &image,
        W as u32,
        H as u32,
        image::imageops::FilterType::Triangle,
    );
    for channel in 0..3 {
        out.extend(tile.pixels().map(|p| f32::from(p[channel]) / 127.5 - 1.0));
    }
    true
}

#[derive(Default, Debug)]
pub(super) struct Score {
    missing: usize,
    correct: usize,
    wrong: usize,
    unverified: usize,
    named: usize,
    wrong_name: usize,
    unverified_name: usize,
}

impl Score {
    pub(super) fn observe(&mut self, old: &Piece, new: &Piece, star: u8, id: &str) {
        if !eligible(old) {
            return;
        }
        self.missing += 1;
        if new.star == 0 {
            return;
        }
        if star == 0 {
            self.unverified += 1;
        } else if star != new.star {
            self.wrong += 1;
        } else {
            self.correct += 1;
        }
        if let Some(name) = &new.name {
            if id == "?" || star == 0 {
                self.unverified_name += 1;
            } else if name == id && star == new.star {
                self.named += 1;
            } else {
                self.wrong_name += 1;
            }
        }
    }

    pub(super) fn clean(&self) -> bool {
        self.wrong + self.wrong_name + self.unverified + self.unverified_name == 0
    }
}

#[test]
fn malformed_badge_settings_and_scores_are_rejected() {
    let mut m = Frozen {
        schema: 1,
        experiment_only: true,
        threshold: 0.99,
        labels: vec![0, 1, 2, 3],
        supported: vec![1, 3],
        training_recordings: vec![0, 2, 1, 3],
        model: String::new(),
    };
    m.validate().unwrap();
    assert_eq!(m.decode(&[0., 1., 0., 0.]).unwrap(), 1);
    assert_eq!(m.decode(&[0., 0., 1., 0.]).unwrap(), 0);
    assert_eq!(m.decode(&[0., 0., 0.1, 0.9]).unwrap(), 0);
    assert!(m.decode(&[0., 1., 1., 0.]).is_err());
    assert!(m.decode(&[0., 1., f32::NAN, 0.]).is_err());
    m.supported.push(2);
    assert!(m.validate().is_err());
    m.supported = vec![1, 3];
    m.threshold = 0.3;
    assert!(m.validate().is_err());
}

#[test]
fn badge_counts_keep_unknowns_and_conflicts_separate() {
    let unknown = super::empty_piece();
    let seen = Piece {
        star: 2,
        name: Some("55".into()),
        ..unknown.clone()
    };
    let mut score = Score::default();
    score.observe(&seen, &seen, 2, "55");
    score.observe(
        &Piece {
            recovered: true,
            ..unknown.clone()
        },
        &seen,
        2,
        "55",
    );
    assert_eq!(score.missing, 0);
    score.observe(&unknown, &unknown, 2, "55");
    score.observe(&unknown, &seen, 2, "55");
    assert_eq!((score.missing, score.correct, score.named), (2, 1, 1));
    assert!(score.clean());
    score.observe(&unknown, &seen, 0, "55");
    score.observe(&unknown, &seen, 2, "?");
    assert_eq!((score.unverified, score.unverified_name), (1, 2));
    assert!(!score.clean());
    score.observe(&unknown, &seen, 1, "55");
    score.observe(&unknown, &seen, 2, "66");
    assert_eq!((score.wrong, score.wrong_name, score.named), (1, 2, 1));
}

#[test]
fn badge_pixels_use_rgb_planes_and_stay_inside_the_board() {
    let mut p = super::empty_piece();
    let data = [0u8, 0, 255, 255].repeat(1280 * 720);
    let mut src = Pixels {
        data: &data,
        width: 1280,
        height: 720,
        stride: 1280 * 4,
        bgra: true,
    };
    let mut out = vec![];
    assert!(patch(&mut out, &p, &src));
    assert_eq!(out.len(), 3 * W * H);
    assert!(out[..W * H].iter().all(|v| *v == 1.0));
    assert!(out[W * H..].iter().all(|v| *v == -1.0));
    out.clear();
    for (x, y) in [(0, 500), (500, 0), (500, 999), (1001, 1001)] {
        p.x = x;
        p.y = y;
        assert!(!patch(&mut out, &p, &src));
    }
    p = super::empty_piece();
    src.width = 1024;
    assert!(!patch(&mut out, &p, &src));
    src.width = 1280;
    src.stride = 7;
    assert!(!patch(&mut out, &p, &src));
    assert!(out.is_empty());
}
