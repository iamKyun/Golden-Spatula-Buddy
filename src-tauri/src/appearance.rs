use anyhow::{ensure, Result};
use std::path::Path;
use windows::{
    core::{h, Interface, HSTRING},
    AI::MachineLearning::*,
};
pub struct Model(LearningModelSession);
impl Model {
    pub fn load(path: &Path) -> Result<Self> {
        let model = LearningModel::LoadFromFilePath(&HSTRING::from(path.as_os_str()))?;
        let device = LearningModelDevice::Create(LearningModelDeviceKind::Cpu)?;
        Ok(Self(LearningModelSession::CreateFromModelOnDevice(
            &model, &device,
        )?))
    }
    pub fn embed(&self, raw: &[u8]) -> Result<Vec<f32>> {
        ensure!(raw.len() == 40 * 48 * 3, "无效的弈子特征");
        let mut input = vec![0.; 224 * 224 * 3];
        let mean = [0.485, 0.456, 0.406];
        let std = [0.229, 0.224, 0.225];
        for y in 0..224 {
            for x in 0..224 {
                let i = ((y * 48 / 224) * 40 + x * 40 / 224) * 3;
                for k in 0..3 {
                    input[k * 224 * 224 + y * 224 + x] =
                        (raw[i + k] as f32 / 255. - mean[k]) / std[k];
                }
            }
        }
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&[1, 3, 224, 224], &input)?;
        let io = LearningModelBinding::CreateFromSession(&self.0)?;
        io.Bind(h!("image"), &tensor)?;
        let out = self.0.Evaluate(&io, h!("buddy"))?;
        let embedding: TensorFloat = out.Outputs()?.Lookup(h!("embedding"))?.cast()?;
        let vector = embedding.GetAsVectorView()?;
        let mut v = vec![0.0; vector.Size()? as usize];
        vector.GetMany(0, &mut v)?;
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        ensure!(
            length.is_finite() && length > 0. && v.len() == 1024,
            "无效的外观向量"
        );
        for x in &mut v {
            *x /= length;
        }
        Ok(v)
    }
}
#[test]
fn mobilenet() -> Result<()> {
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let m = Model::load(
        &std::env::current_dir()?
            .parent()
            .unwrap()
            .join("models/mobilenet.onnx"),
    )?;
    let t = std::time::Instant::now();
    let a = m.embed(&[125; 40 * 48 * 3])?;
    let v = m.embed(
        &(0..40 * 48 * 3)
            .map(|x| (x % 251) as u8)
            .collect::<Vec<_>>(),
    )?;
    let cos = a.iter().zip(&v).map(|(x, y)| x * y).sum::<f32>();
    println!("MobileNetV3 x2 {:?}, cosine {}", t.elapsed(), cos);
    assert!(cos < 0.96);
    Ok(())
}

use crate::reader::pieces::Piece;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, sync::Mutex};
static WRITE: Mutex<()> = Mutex::new(());
fn source(dir: &Path, set: u64) -> PathBuf {
    dir.parent()
        .unwrap_or(dir)
        .join("profile")
        .join(format!("bodies-{set}.json"))
}
fn net(dir: &Path) -> PathBuf {
    dir.parent().unwrap_or(dir).join("models/mobilenet.onnx")
}
#[derive(Serialize, Deserialize)]
pub struct Ref {
    id: String,
    patch: Vec<u8>,
    vector: Vec<f32>,
}
fn refs(dir: &Path, db: &Value) -> Vec<Ref> {
    std::fs::read(source(dir, db["set"].as_u64().unwrap_or(0)))
        .ok()
        .and_then(|v| serde_json::from_slice::<Vec<Ref>>(&v).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| {
            r.patch.len() == 192
                && crate::data::list(&db["heroes"])
                    .iter()
                    .any(|h| h["id"] == r.id)
        })
        .take(600)
        .collect()
}
fn distance(a: &[u8], b: &[u8]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y) as usize)
        .sum::<usize>() as f32
        / a.len().max(1) as f32
}
pub fn learn(dir: &Path, db: &Value, msg: Option<&Value>) -> Result<usize> {
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    let _guard = WRITE.lock().unwrap();
    let set = db["set"].as_u64().unwrap_or(0);
    let file = source(dir, set);
    let Some(msg) = msg else {
        if file.is_file() {
            std::fs::remove_file(file)?;
        }
        return Ok(0);
    };
    ensure!(msg["set"] == set, "赛季已变，请重新识别");
    let mut bank = refs(dir, db);
    let id = msg["id"].as_str().unwrap_or("");
    ensure!(
        crate::data::list(&db["heroes"])
            .iter()
            .any(|h| h["id"] == id),
        "英雄已不在当季"
    );
    let patch: Vec<u8> = serde_json::from_value(msg["feature"].clone())?;
    ensure!(patch.len() == 192, "棋子外观特征不完整");
    let raw = STANDARD.decode(msg["preview"].as_str().unwrap_or(""))?;
    ensure!(raw.len() == 40 * 48 * 3, "弈子画面已失效");
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let vector = Model::load(&net(dir))
        .and_then(|m| m.embed(&raw))
        .unwrap_or_default();
    unsafe {
        RoUninitialize();
    }
    bank.retain(|r| distance(&patch, &r.patch) > 6.);
    if bank.iter().filter(|r| r.id == id).count() >= 6 {
        if let Some(i) = bank.iter().position(|r| r.id == id) {
            bank.remove(i);
        }
    }
    bank.push(Ref {
        id: id.into(),
        patch,
        vector,
    });
    std::fs::create_dir_all(file.parent().unwrap())?;
    crate::data::atomic(&file, &serde_json::to_vec(&bank)?)?;
    Ok(bank.len())
}
pub struct Index {
    pub entries: Vec<Ref>,
    model: Option<Model>,
    path: PathBuf,
    available: bool,
    labels: Vec<(String, Vec<u8>)>,
    loaded: bool,
    known: Vec<(Vec<u8>, Option<String>, u8)>,
    pub initial: usize,
}
fn reliable_match(score: f32, next: f32, corroborated: bool) -> bool {
    (score >= 0.87 || score >= 0.84 && corroborated) && score - next > 0.065
}

#[test]
fn weak_match_needs_texture_and_margin() {
    assert!(!reliable_match(0.85, 0.72, false));
    assert!(reliable_match(0.85, 0.72, true));
    assert!(!reliable_match(0.85, 0.82, true));
    assert!(!reliable_match(0.79, 0., true));
    assert!(reliable_match(0.92, 0.74, false));
}

#[test]
fn overlap_neither_learns_a_label_nor_hits_a_cached_appearance() {
    let mut index = Index {
        initial: 1,
        entries: vec![Ref {
            id: "one".into(),
            patch: vec![72; 192],
            vector: vec![],
        }],
        model: None,
        available: false,
        labels: vec![],
        path: PathBuf::new(),
        loaded: false,
        known: vec![(vec![72; 192], Some("one".into()), 99)],
    };
    let mut body = Piece {
        x: 660,
        y: 635,
        slot: Some(7),
        name: None,
        star: 0,
        confidence: 0,
        preview: String::new(),
        feature: vec![],
        recovered: false,
        contour_only: false,
        overlap: true,
    };
    index.classify(std::slice::from_mut(&mut body));
    index.remember(&mut body, "one");
    assert!(body.name.is_none() && body.confidence == 0);
    body.name = Some("one".into());
    body.confidence = 98;
    index.observe_labels(std::slice::from_mut(&mut body));
    assert!(index.labels.is_empty());
    assert_eq!(index.entries.len(), 1);
    assert_eq!(index.known.len(), 1);
}

impl Index {
    pub fn open(db: &Value, icons: &Path) -> Self {
        let dir = icons.parent().unwrap_or(icons);
        let entries = refs(dir, db);
        Self {
            initial: entries.len(),
            entries,
            model: None,
            available: net(dir).is_file(),
            labels: Vec::new(),
            path: net(dir),
            loaded: false,
            known: vec![],
        }
    }
    pub fn clear_transient(&mut self) {
        self.entries.truncate(self.initial);
        self.labels.clear();
        self.known.clear();
    }
    // Inferred identities are scoped to this capture session. Only explicit
    // confirmations from the UI may be written to the season's profile.
    pub fn remember(&mut self, p: &mut Piece, id: &str) {
        if p.overlap {
            return;
        }
        if self
            .entries
            .iter()
            .any(|r| distance(&p.feature, &r.patch) < 9. && r.id != id)
        {
            return;
        }
        if p.name.as_ref().is_some_and(|k| k != id) {
            return;
        }
        p.name = Some(id.to_string());
        p.confidence = 96;
        if self
            .entries
            .iter()
            .any(|r| distance(&p.feature, &r.patch) < 8.)
        {
            return;
        }
        if !self.loaded {
            self.loaded = true;
            self.model = Model::load(&self.path).ok();
        }
        let vector = self
            .model
            .as_ref()
            .and_then(|m| m.embed(&STANDARD.decode(&p.preview).ok()?).ok())
            .unwrap_or_default();
        if self.entries.len() >= self.initial + 32 {
            self.entries.remove(self.initial);
        }
        self.entries.push(Ref {
            id: id.to_string(),
            patch: p.feature.clone(),
            vector,
        });
        self.known.clear();
    }
    // A single OCR hit is insufficient. Use a name only when a second board
    // observation independently agrees on the name and the same local patch.
    pub fn observe_labels(&mut self, pieces: &mut [Piece]) {
        let mut next = Vec::new();
        let mut trained = false;
        for p in pieces
            .iter_mut()
            .filter(|p| !p.overlap && p.confidence == 98)
        {
            let Some(id) = p.name.clone() else { continue };
            if !trained
                && self
                    .labels
                    .iter()
                    .any(|(name, patch)| name == &id && distance(patch, &p.feature) < 12.)
                && !self
                    .entries
                    .iter()
                    .any(|r| distance(&p.feature, &r.patch) < 9.)
            {
                self.remember(p, &id);
                trained = true;
            }
            next.push((id, p.feature.clone()));
        }
        self.labels = next;
    }
    pub fn status(&self) -> String {
        if self.loaded && self.model.is_none() || !self.available {
            "外观特征".into()
        } else if self.model.is_some() {
            "MobileNetV3".into()
        } else {
            "等待样本".into()
        }
    }
    pub fn classify(&mut self, pieces: &mut [Piece]) {
        if self.entries.is_empty() {
            return;
        }
        let mut fuel = 3;
        for p in pieces {
            if p.overlap || p.name.is_some() {
                continue;
            }
            if let Some((_, id, conf)) = self
                .known
                .iter()
                .rev()
                .find(|(a, _, _)| distance(a, &p.feature) < 5.0)
            {
                p.name = id.clone();
                p.confidence = *conf;
                continue;
            }
            let mut scores = self
                .entries
                .iter()
                .map(|r| (distance(&p.feature, &r.patch), r))
                .collect::<Vec<_>>();
            scores.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (best, first) = scores[0];
            if best < 8.
                && scores
                    .iter()
                    .all(|(d, r)| r.id == first.id || *d > best + 3.)
            {
                p.name = Some(first.id.clone());
                p.confidence = 99;
            } else if best < 45. && fuel > 0 {
                if !self.loaded {
                    self.loaded = true;
                    self.model = Model::load(&self.path).ok();
                }
                if let Some(m) = &self.model {
                    fuel -= 1;
                    let Ok(raw) = STANDARD.decode(&p.preview) else {
                        continue;
                    };
                    let Ok(v) = m.embed(&raw) else {
                        continue;
                    };
                    let mut matches = std::collections::BTreeMap::new();
                    for (diff, r) in &scores {
                        if r.vector.len() != v.len() || *diff > 51. {
                            continue;
                        }
                        let cos = v.iter().zip(&r.vector).map(|(a, b)| a * b).sum::<f32>();
                        let score = cos * 0.78 + (1. - diff / 80.) * 0.22;
                        let old = matches.entry(&r.id).or_insert(0f32);
                        *old = old.max(score);
                    }
                    let mut top: Vec<_> = matches.into_iter().collect();
                    top.sort_by(|a, b| b.1.total_cmp(&a.1));
                    if let Some(&(id, score)) = top.first() {
                        // Similar grass and shadows can dominate a small crop.
                        // Require agreement with the local texture for weak matches.
                        let corroborated = first.id == *id && best < 12.;
                        if reliable_match(score, top.get(1).map_or(0., |v| v.1), corroborated) {
                            p.name = Some(id.clone());
                            p.confidence = (100. * score) as u8;
                        }
                    }
                }
            } else if best < 45. {
                continue;
            }
            if self.known.len() >= 64 {
                self.known.remove(0);
            }
            self.known
                .push((p.feature.clone(), p.name.clone(), p.confidence));
        }
    }
}
