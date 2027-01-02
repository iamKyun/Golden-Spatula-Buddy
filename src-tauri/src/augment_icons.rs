//! Recognize only the blue strip of selected augments on the PC board.
//! A visual class can contain multiple IDs. Never guess a variant from art.
use super::{rgb, Pack, Pixels};
use anyhow::{ensure, Result};
use image::{imageops, Rgb, RgbImage};
use ort::{session::Session, value::Tensor};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeSet, path::Path, sync::OnceLock};

const MODEL: &str = "augments.onnx";
const SIDE: usize = 24;
const TILE_BYTES: usize = 3 * SIDE * SIDE;
type Groups = Vec<Vec<String>>;

#[derive(Deserialize)]
struct Spec {
    format: u8,
    set: u64,
    threshold: f32,
    groups: Vec<Vec<(String, String)>>,
    sha256: String,
}
impl Spec {
    fn valid(&self, db: &Value) -> bool {
        let mut found = BTreeSet::new();
        self.format == 1
            && self.set > 0
            && db["set"] == self.set
            && self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && (0.99..1.).contains(&self.threshold)
            && (2..=1024).contains(&self.groups.len())
            // Training visits IDs in lexicographic order and creates each
            // visual class on its first ID. A shuffled list would silently
            // attach a valid score to the wrong augment.
            && self.groups.is_sorted_by(|a, b| a.first() < b.first())
            && self.groups.iter().all(|g| {
                !g.is_empty()
                    && g.is_sorted()
                    && g.iter().all(|(id, name)| {
                        !name.trim().is_empty()
                            && crate::data::valid_id(id)
                            && found.insert(id)
                    })
            })
            && self.matches_roster(db)
    }

    fn matches_roster(&self, db: &Value) -> bool {
        let Some(active) = super::augment_digest(db) else {
            return false;
        };
        let mut rows: Vec<_> = self.groups.iter().flatten().collect();
        rows.sort_unstable();
        let Ok(bytes) = serde_json::to_vec(&rows) else {
            return false;
        };
        let trained = super::digest(&bytes);
        active == trained
            || crate::data::compatible_augment_roster(self.set, &active) == Some(&trained)
    }

    fn suppress_mismatches(&mut self, db: &Value) {
        // Dropping just one name could make a shared icon look unambiguous.
        // Keep the logit column and suppress the entire affected group.
        for group in &mut self.groups {
            if group.iter().any(|(id, name)| db["hex"][id] != *name) {
                group.clear();
            }
        }
    }
    fn read(&self, scores: &[f32]) -> Vec<String> {
        if scores.len() != self.groups.len() + 1 || scores.iter().any(|v| !v.is_finite()) {
            return vec![];
        }
        let Some((i, top)) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) else {
            return vec![];
        };
        let prob = 1. / scores.iter().map(|v| (v - top).exp()).sum::<f32>();
        if i == 0 || prob < self.threshold {
            return vec![];
        }
        self.groups[i - 1]
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }
}

// Check the background either side of the strip and along all its edges.
// The icons of other players, the round bar and choice cards cannot qualify.
fn strip(b: &Pixels) -> Option<(usize, usize, usize, usize)> {
    let (w, h) = (b.width, b.height);
    if !(720..=2880).contains(&h) || !crate::viewport::wide(w, h) {
        return None;
    }
    let side = (h * 325 + 5000) / 10000;
    // Round the top-left once. Rounding the centre and half-width
    // independently can shift a 25-pixel tile a full pixel to the right.
    let y = (h * 232 + 500 - side * 500) / 1000;
    let ink = |x, y| {
        let [r, g, d] = rgb(b, x, y);
        (9..=64).contains(&r)
            && (25..=80).contains(&g)
            && (66..=130).contains(&d)
            && d.saturating_sub(g) >= 23
            && d.saturating_sub(r) >= 36
    };
    let mut best = None;
    let offset = (side / 15).max(1);
    for count in 1..=3 {
        let width = side * count;
        let x = (w * 324 + 500 - width * 500) / 1000;
        for left in [x, x - offset, x + offset] {
            for top in [y, y - offset, y + offset] {
                let mut inside = 0;
                let mut outside = 0;
                for i in 1..=8 {
                    let u = left + i * width / 9;
                    let v = top + i * side / 9;
                    for p in [top + side / 12, top + side - side / 12 - 1] {
                        inside += u16::from(ink(u, p))
                    }
                    for p in [left + side / 12, left + width - side / 12 - 1] {
                        inside += u16::from(ink(p, v))
                    }
                    for p in [left - side / 6, left + width + side / 6] {
                        outside += u16::from(ink(p, v))
                    }
                }
                if inside < 18 || outside > 5 {
                    continue;
                }
                let score = inside * 2 - outside;
                if best.is_none_or(|(v, _)| v < score) {
                    best = Some((score, (left, top, side, count)))
                }
            }
        }
    }
    best.map(|(_, rect)| rect)
}

// Preserve the outline at the edge of a tile. Filter in RGB before arranging
// channels exactly as in training. A nearest-pixel grid aliases the thin strokes.
fn tile(b: &Pixels, x: usize, y: usize, step: usize, data: &mut [u8]) {
    // The reference strip has a 47px pitch at 1440p. Include one edge
    // pixel at native size and scale this margin with the client.
    let pad = (step + 23) / 46;
    let extent = (step + 2 * pad) as u32;
    let src = RgbImage::from_fn(extent, extent, |i, j| {
        Rgb(rgb(b, x - pad + i as usize, y - pad + j as usize))
    });
    let small = imageops::resize(
        &src,
        SIDE as u32,
        SIDE as u32,
        imageops::FilterType::Triangle,
    );
    for (k, p) in small.pixels().enumerate() {
        for c in 0..3 {
            data[c * SIDE * SIDE + k] = p[c];
        }
    }
}

pub(super) struct Classifier {
    spec: Spec,
    pack: Pack,
    net: OnceLock<Option<Session>>,
    last: Option<(Vec<u8>, Groups)>,
}
impl Classifier {
    pub(super) fn open(root: &Path, db: &Value) -> Option<Self> {
        Self::read(&root.join("augments"), None, db)
    }

    pub(super) fn bundled(dir: &Path, manifest: &Value, db: &Value) -> Option<Self> {
        Self::read(dir, Some(manifest), db)
    }

    fn read(dir: &Path, manifest: Option<&Value>, db: &Value) -> Option<Self> {
        let (pack, mut spec) = Pack::classifier(
            dir,
            manifest,
            "augments.json",
            MODEL,
            (super::AUGMENT_SPEC_BYTES, super::AUGMENT_MODEL_BYTES),
            |s: &Spec| &s.sha256,
        )
        .ok()?;
        if !spec.valid(db) {
            return None;
        }
        spec.suppress_mismatches(db);
        Some(Self {
            spec,
            pack,
            net: OnceLock::new(),
            last: None,
        })
    }
    pub(super) fn ready(&self) -> bool {
        self.net.get().is_some_and(Option::is_some)
    }
    #[cfg(test)]
    pub(super) fn verify(&mut self) -> Result<()> {
        self.predict(&[0; 3 * TILE_BYTES], 3)?;
        Ok(())
    }
    fn predict(&mut self, bytes: &[u8], count: usize) -> Result<Groups> {
        self.net.get_or_init(|| self.pack.load(MODEL).ok());
        let Some(Some(net)) = self.net.get_mut() else {
            anyhow::bail!("未加载强化模型")
        };
        let data: Vec<_> = bytes.iter().map(|&v| v as f32 / 255.).collect();
        let out = net.run(ort::inputs![Tensor::from_array((
            [count, 3, SIDE, SIDE],
            data
        ))?])?;
        let (shape, scores) = out[0].try_extract_tensor::<f32>()?;
        let classes = self.spec.groups.len() + 1;
        ensure!(**shape == [count as i64, classes as i64] && scores.iter().all(|v| v.is_finite()));
        Ok(scores
            .chunks_exact(classes)
            .map(|s| self.spec.read(s))
            .collect())
    }
    pub(super) fn scan(&mut self, b: &Pixels) -> Groups {
        if self.net.get().is_some_and(Option::is_none) {
            return vec![];
        }
        let Some((x, y, step, n)) = strip(b) else {
            return vec![];
        };
        let mut data = vec![0u8; n * TILE_BYTES];
        for (i, out) in data.as_chunks_mut::<TILE_BYTES>().0.iter_mut().enumerate() {
            tile(b, x + i * step, y, step, out);
        }
        if let Some((_, groups)) = self.last.as_ref().filter(|(key, _)| *key == data) {
            return groups.clone();
        }
        let groups = self.predict(&data, n).unwrap_or_default();
        self.last = Some((data, groups.clone()));
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn rounded_pc_widths_keep_the_selected_strip_in_bounds() {
        for (width, height, left, top, side) in [
            (1280, 720, 380, 156, 23),
            (1366, 768, 405, 166, 25),
            (1694, 953, 502, 206, 31),
            (2560, 1440, 759, 311, 47),
        ] {
            let stride = width * 4 + 32;
            let mut data = vec![0; stride * height];
            for y in top..top + side {
                for x in left..left + side * 3 {
                    let p = y * stride + x * 4;
                    data[p..p + 3].copy_from_slice(&[96, 48, 30]);
                }
            }
            let b = Pixels {
                data: &data,
                width,
                height,
                stride,
                bgra: true,
            };
            assert_eq!(strip(&b), Some((left, top, side, 3)));
            assert_eq!(
                strip(&Pixels {
                    width: height * 8 / 5,
                    ..b
                }),
                None
            );
        }
    }

    #[test]
    fn one_removed_variant_disables_the_whole_visual_class() {
        let db = json!({"set":19,"hex":{"20009":"投资+","1713":"对冲基金"}});
        let mut model: Spec = serde_json::from_value(json!({"set":19,"format":1,"threshold":0.99,
            "sha256":"a".repeat(64),"groups":[[["1713","对冲基金"]],[["20009","投资+"],["30009","投资++"]]]})).unwrap();
        assert!(!model.valid(&db));
        model.suppress_mismatches(&db);
        assert!(model.read(&[0., 1., 20.]).is_empty());
        assert_eq!(model.read(&[0., 20., 1.]), ["1713"]);
    }

    #[test]
    fn identical_art_does_not_invent_a_chosen_variant() {
        let db = json!({"set":19,"hex":{"20009":"投资+","30009":"投资++","1713":"对冲基金"}});
        let mut model: Spec = serde_json::from_value(
            json!({"set":19,"format":1,"threshold":0.99,"sha256":"a".repeat(64),
            "groups":[[["1713","对冲基金"]],[["20009","投资+"],["30009","投资++"]]]}),
        )
        .unwrap();
        assert!(model.valid(&db));
        assert_eq!(model.read(&[0., 1., 20.]), ["20009", "30009"]);
        assert!(model.read(&[0., 10., 9.]).is_empty());
        assert!(model.read(&[25., 10., 1.]).is_empty());
        assert!(model.read(&[0., f32::NAN, 1.]).is_empty());
        assert!(model.read(&[0., 20.]).is_empty());
        assert!(!model.valid(&json!({"set":20,"hex":db["hex"]})));
        model.sha256.clear();
        assert!(!model.valid(&db));
        model.sha256 = "a".repeat(64);
        model.groups.swap(0, 1);
        assert!(!model.valid(&db));
        model.groups.swap(0, 1);
        model.groups[1].reverse();
        assert!(!model.valid(&db));
        model.groups[1].reverse();
        model.groups[1][0].1 = "投资++".into();
        assert!(!model.valid(&db));
        model.groups[1][0] = model.groups[1][1].clone();
        assert!(!model.valid(&db));
    }

    #[test]
    fn missing_or_corrupt_augment_model_is_optional() -> Result<()> {
        let root = tempfile::tempdir()?;
        let db = json!({"set":19,"hex":{"20009":"投资+","30009":"投资++","1713":"对冲基金"}});
        assert!(Classifier::open(root.path(), &db).is_none());
        let dir = root.path().join("augments");
        fs::create_dir(&dir)?;
        let spec = json!({"set":19,"format":1,"threshold":0.99,"sha256":"a".repeat(64),
            "groups":[[["1713","对冲基金"]],[["20009","投资+"],["30009","投资++"]]]});
        fs::write(dir.join("augments.json"), spec.to_string())?;
        assert!(Classifier::open(root.path(), &db).is_none());
        fs::write(dir.join(MODEL), b"broken checksum")?;
        assert!(Classifier::open(root.path(), &db).is_none());
        // Selection and lazy creation both verify the bytes. A later
        // replacement must not slip through an earlier successful check.
        let mut matching = spec;
        matching["sha256"] = json!(super::super::digest(b"broken checksum"));
        fs::write(dir.join("augments.json"), matching.to_string())?;
        let mut net = Classifier::open(root.path(), &db).unwrap();
        fs::write(dir.join(MODEL), b"other file")?;
        assert!(net.predict(&[0; TILE_BYTES], 1).is_err());
        assert!(!net.ready());
        Ok(())
    }

    #[test]
    #[ignore = "requires the local S19 model, runtime, and PC sample"]
    fn pc_augments_standalone_install() -> Result<()> {
        let dir = Path::new("../.work/sync-test");
        let db = crate::data::load(dir).unwrap();
        // Load the verified original first so Windows won't keep the disposable
        // copy locked until process exit.
        assert!(super::super::runtime(Path::new("../.work/models/vision")));
        let tmp = tempfile::tempdir_in("../.work")?;
        let models = tmp.path().join("models/augments");
        fs::create_dir_all(&models)?;
        for name in ["augments.json", MODEL] {
            fs::copy(
                Path::new("../.work/models/augments").join(name),
                models.join(name),
            )?;
        }
        let icons = tmp.path().join("data/img");
        assert!(super::super::Local::open(&icons, &db).augments.is_none());
        fs::copy(
            "../.work/models/vision/onnxruntime.dll",
            models.join("onnxruntime.dll"),
        )?;
        let mut local = super::super::Local::open(&icons, &db);
        assert!(local.pack.is_none() && local.roster.is_none());
        let img = image::open("../.work/pc-reference-1.png")?.to_rgba8();
        let b = Pixels {
            data: img.as_raw(),
            width: img.width() as usize,
            height: img.height() as usize,
            stride: img.width() as usize * 4,
            bgra: false,
        };
        assert_eq!(
            local.augment_icons(&b),
            [vec!["1002"], vec!["10810", "20810"], vec!["20857"]]
        );
        Ok(())
    }

    // This is a crop-only classifier check. A 360p recording is deliberately
    // ineligible for live strip localization and is not a native PC fixture.
    #[test]
    #[ignore = "requires the local S19 model and a 640x360 recording thumbnail"]
    fn pc_augments_investment_thumbnail() -> Result<()> {
        let dir = Path::new("../.work/sync-test");
        let db = crate::data::load(dir).unwrap();
        let mut vision = super::super::Local::open(&dir.join("img"), &db);
        let net = vision.augments.as_mut().expect("missing S19 augment model");
        for frame in [610, 700, 2479, 2515, 2533, 2569, 2587] {
            let img = image::open(format!(
                "../.work/ml/augment-checks/investment-{frame:04}.jpg"
            ))?
            .to_rgba8();
            assert_eq!(img.dimensions(), (640, 360));
            let b = Pixels {
                data: img.as_raw(),
                width: 640,
                height: 360,
                stride: 640 * 4,
                bgra: false,
            };
            assert!(strip(&b).is_none());
            let mut data = [0; TILE_BYTES];
            // At 2479 the recording shows two slots, otherwise three.
            tile(&b, if frame == 2479 { 207 } else { 201 }, 78, 12, &mut data);
            assert_eq!(
                net.predict(&data, 1)?,
                [vec!["20009", "30009"]],
                "frame {frame}"
            );
        }
        Ok(())
    }
}
