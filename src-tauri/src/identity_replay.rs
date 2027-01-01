//! Offline comparison on native-size, anonymized board images. These are
//! sparse annotations: a missing label is not an empty square or a false alarm.
use super::{
    pieces::{self, BarStyle, Piece},
    Local, Pixels,
};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Deserialize)]
struct Dataset {
    set: u64,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    file: String,
    labels: Vec<(usize, usize, String, String)>,
    #[serde(default)]
    stars: Vec<u8>,
}

#[derive(Default, Debug)]
struct Zone {
    known: usize,
    unverified: usize,
    no_bar: usize,
    no_star: usize,
    checked_stars: usize,
    wrong_star: usize,
    name_with_verified_star: usize,
    wrong_name_with_verified_star: usize,
    unverified_name_with_star: usize,
    base_correct: usize,
    base_wrong: usize,
    trial_correct: usize,
    trial_wrong: usize,
    lost: usize,
    new_wrong: usize,
    unverified_named: usize,
    new_unverified: usize,
}

impl Zone {
    // Ask what a perfect badge reading could recover, without using any
    // identity labels as classifier inputs or changing the paired score.
    fn check_star(
        &mut self,
        label: &str,
        star: u8,
        before: &Piece,
        trial: &mut Local,
        high_res: bool,
    ) {
        self.checked_stars += 1;
        if before.star != 0 {
            self.wrong_star += usize::from(before.star != star);
            return;
        }
        if star == 0 {
            return;
        }
        let mut simulated = [before.clone()];
        simulated[0].star = star;
        trial.identify(&mut simulated, high_res, |_| true);
        if let Some(name) = &simulated[0].name {
            if label == "?" {
                self.unverified_name_with_star += 1;
            } else if name == label {
                self.name_with_verified_star += 1;
            } else {
                self.wrong_name_with_verified_star += 1;
            }
        }
    }

    fn score(&mut self, label: &str, position: Option<(&Piece, &Piece)>) {
        let known = label != "?";
        self.known += usize::from(known);
        self.unverified += usize::from(!known);
        let Some((before, after)) = position else {
            self.no_bar += usize::from(known);
            return;
        };
        if known && before.star == 0 {
            self.no_star += 1;
        }
        let prev = before.name.as_deref();
        let now = after.name.as_deref();
        if !known {
            self.unverified_named += usize::from(now.is_some());
            self.new_unverified += usize::from(now.is_some() && now != prev);
            return;
        }
        let hit = Some(label);
        self.base_correct += usize::from(prev == hit);
        self.trial_correct += usize::from(now == hit);
        self.base_wrong += usize::from(prev.is_some() && prev != hit);
        self.trial_wrong += usize::from(now.is_some() && now != hit);
        self.lost += usize::from(prev == hit && now != hit);
        self.new_wrong += usize::from(now.is_some() && now != hit && now != prev);
    }
}

#[test]
#[ignore = "local masked PC boards, sparse identity labels and frozen trial"]
fn paired_board_names() -> Result<()> {
    ensure!(
        std::env::var_os("BUDDY_IDENTITY_TRIAL").is_some(),
        "choose a frozen trial"
    );
    let dir = Path::new("../.work/datatft-test");
    let db = crate::data::load(dir).context("missing season data")?;
    let root = Path::new("../.work/ml/identity-replay");
    let data: Dataset = serde_json::from_slice(&fs::read(root.join("labels.json"))?)?;
    ensure!(db["set"] == data.set && !data.frames.is_empty());
    let keys = crate::data::list(&db["heroes"])
        .iter()
        .filter_map(|h| h["id"].as_str())
        .collect::<BTreeSet<_>>();
    let mut baseline = Local::open(&dir.join("img"), &db);
    baseline
        .identity
        .as_mut()
        .context("missing original model")?
        .verify()?;
    let mut trial = Local::open(&dir.join("img"), &db);
    trial.select_replay_identity()?;
    let mut simulated = if data.frames.iter().any(|f| !f.stars.is_empty()) {
        let mut model = Local::open(&dir.join("img"), &db);
        model.select_replay_identity()?;
        Some(model)
    } else {
        None
    };
    let mut field = Zone::default();
    let mut bench = Zone::default();
    let mut seen = BTreeSet::new();
    let mut unmatched = 0;
    for frame in &data.frames {
        ensure!(
            frame.file.ends_with(".png")
                && frame
                    .file
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                && seen.insert(&frame.file)
                && !frame.labels.is_empty()
        );
        let img = image::open(root.join(&frame.file))?.to_rgba8();
        let (width, height) = (img.width() as usize, img.height() as usize);
        ensure!((1280..=4096).contains(&width) && crate::viewport::wide(width, height));
        let src = Pixels {
            data: img.as_raw(),
            width,
            height,
            stride: width * 4,
            bgra: false,
        };
        let mut a = pieces::detect(&src, BarStyle::Desktop);
        let mut b = a.clone();
        baseline.identify(&mut a, width >= 2400, |_| true);
        trial.identify(&mut b, width >= 2400, |_| true);
        let mut used = BTreeSet::new();
        let mut locations = BTreeSet::new();
        ensure!(
            frame.stars.is_empty()
                || (frame.stars.len() == frame.labels.len() && frame.stars.iter().all(|s| *s <= 3))
        );
        for (index, (x, y, zone, id)) in frame.labels.iter().enumerate() {
            ensure!(
                *x < width
                    && *y < height
                    && matches!(zone.as_str(), "f" | "b")
                    && locations.insert((x, y))
            );
            ensure!(id == "?" || keys.contains(id.as_str()));
            let is_bench = zone == "b";
            let (cx, cy) = ((x * 1000 / width) as u16, (y * 1000 / height) as u16);
            let mut candidates = a.iter().enumerate().filter(|(_, p)| {
                p.slot.is_some() == is_bench && p.x.abs_diff(cx) < 10 && p.y.abs_diff(cy) < 16
            });
            let matched = candidates.next();
            ensure!(
                candidates.next().is_none(),
                "ambiguous bar in replay labels"
            );
            if let Some((n, _)) = matched {
                ensure!(used.insert(n), "two labels matched the same bar");
            }
            let zone = if is_bench { &mut bench } else { &mut field };
            zone.score(id, matched.map(|(i, p)| (p, &b[i])));
            if let (Some((_, before)), Some(star), Some(model)) =
                (matched, frame.stars.get(index), simulated.as_mut())
            {
                zone.check_star(id, *star, before, model, width >= 2400);
            }
        }
        unmatched += b
            .iter()
            .enumerate()
            .filter(|(i, p)| !used.contains(i) && p.name.is_some() && p.name != a[*i].name)
            .count();
    }
    println!(
        "frames {} new names outside labels {unmatched}",
        data.frames.len()
    );
    println!("field {field:?}\nbench {bench:?}");
    ensure!(field.known > 0 && bench.known > 0 && field.base_correct + bench.base_correct > 0);
    for zone in [field, bench] {
        ensure!(
            zone.lost == 0 && zone.new_wrong == 0 && zone.new_unverified == 0,
            "new identity requires review"
        );
    }
    Ok(())
}
