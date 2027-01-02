//! Offline comparison on native-size, anonymized board images. These are
//! sparse annotations: a missing label is not an empty square or a false alarm.
#[path = "badge_replay.rs"]
mod badge;
#[path = "merge_replay.rs"]
mod merges;
use super::{
    pieces::{self, BarStyle, Piece},
    Local, Pixels,
};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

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

#[derive(Default, Debug, serde::Serialize)]
struct Zone {
    known: usize,
    unverified: usize,
    no_bar: usize,
    no_star: usize,
    checked_stars: usize,
    wrong_star: usize,
    unverified_star: usize,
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
        if before.overlap {
            return;
        }
        if star == 0 {
            self.unverified_star += usize::from(before.star != 0);
            return;
        }
        if before.star != 0 {
            self.checked_stars += 1;
            self.wrong_star += usize::from(before.star != star);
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

fn dataset_file(root: &Path, name: &str) -> Result<PathBuf> {
    let file = root.join(name).canonicalize()?;
    ensure!(file.parent() == Some(root) && file.is_file());
    Ok(file)
}

fn empty_piece() -> Piece {
    Piece {
        x: 400,
        y: 450,
        slot: None,
        star: 0,
        preview: String::new(),
        feature: vec![],
        name: None,
        confidence: 0,
        recovered: false,
        contour_only: false,
        overlap: false,
    }
}

#[test]
fn replay_counts_known_and_unverified_positions_separately() {
    let mut field = Zone::default();
    field.score("1", None);
    field.score("?", None);
    assert_eq!((field.known, field.unverified, field.no_bar), (1, 1, 1));
    let before = empty_piece();
    let after = Piece {
        name: Some("2".into()),
        ..before.clone()
    };
    field.score("1", Some((&before, &after)));
    field.score("2", Some((&before, &after)));
    field.score("?", Some((&before, &after)));
    assert_eq!((field.known, field.unverified, field.no_star), (3, 2, 2));
    assert_eq!(
        (field.trial_correct, field.trial_wrong, field.new_wrong),
        (1, 1, 1)
    );
    assert_eq!((field.unverified_named, field.new_unverified), (1, 1));
    field.score("2", Some((&after, &before)));
    assert_eq!(
        (field.lost, field.base_correct, field.trial_correct),
        (1, 1, 1)
    );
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
    let root = match std::env::var_os("BUDDY_IDENTITY_REPLAY") {
        None => root.canonicalize()?,
        Some(name) => super::named_experiment(root, name.to_str().context("invalid replay name")?)?,
    };
    let data: Dataset = serde_json::from_slice(&fs::read(dataset_file(&root, "labels.json")?)?)?;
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
    let mut badges = badge::Trial::open(&dir.join("img"), &db)?;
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
    let review_bars = std::env::var_os("BUDDY_REVIEW_UNLABELLED").is_some_and(|s| s == "1");
    let mut pairs: [merges::Score; 3] = Default::default();
    let mut by_id = BTreeMap::<&str, [Zone; 2]>::new();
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
        let img = image::open(dataset_file(&root, &frame.file)?)?.to_rgba8();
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
        let proposed = if let Some(model) = badges.as_mut() {
            ensure!(
                !frame.stars.is_empty(),
                "badge replay needs independent star annotations"
            );
            Some(model.supplement(&src, &b)?)
        } else {
            None
        };
        let mut annotations = vec![None; a.len()];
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
                annotations[n] = frame.stars.get(index).map(|star| (id.as_str(), *star));
                if let (Some(model), Some(after)) = (badges.as_mut(), proposed.as_ref()) {
                    model.zones[usize::from(is_bench)].observe(
                        &b[n],
                        &after[n],
                        frame.stars[index],
                        id,
                    );
                }
            }
            let zone = if is_bench { &mut bench } else { &mut field };
            let position = matched.map(|(i, p)| (p, &b[i]));
            zone.score(id, position);
            // Private fixture offsets let a reviewer find uncertain crops
            // without exporting screenshots, file names, or player details.
            if let Some((before, after)) = position {
                let review = |kind: &str, name: &Option<String>| {
                    if let Some(read) = name.as_deref().filter(|read| *read != id) {
                        eprintln!(
                            "{kind} frame {} label {} zone {} expected {} got {}",
                            seen.len(),
                            index + 1,
                            if is_bench { "b" } else { "f" },
                            id,
                            read
                        );
                    }
                };
                review("baseline", &before.name);
                if before.name != after.name {
                    review("review", &after.name);
                }
                if let Some(star) = frame
                    .stars
                    .get(index)
                    .filter(|s| before.star != 0 && before.star != **s)
                {
                    eprintln!(
                        "badge frame {} label {} expected {} got {}",
                        seen.len(),
                        index + 1,
                        star,
                        before.star
                    );
                }
            }
            let per_id = by_id.entry(id.as_str()).or_default();
            per_id[usize::from(is_bench)].score(id, position);
            if let (Some((_, before)), Some(star), Some(model)) =
                (matched, frame.stars.get(index), simulated.as_mut())
            {
                zone.check_star(id, *star, before, model, width >= 2400);
            }
        }
        merges::compare(
            seen.len(),
            &mut pairs,
            frame,
            &annotations,
            &a,
            &b,
            proposed.as_deref(),
        );
        // Only show bar coordinates in an opt-in offline review. Missing
        // annotations must be checked against the original board, never
        // silently counted as correct or copied from the trial model.
        for (i, p) in b.iter().enumerate() {
            if !used.contains(&i) && p.name.is_some() && p.name != a[i].name {
                unmatched += 1;
                if !review_bars {
                    continue;
                }
                eprintln!(
                    "unlabelled frame {} zone {} bar {} {}",
                    seen.len(),
                    if p.slot.is_some() { "b" } else { "f" },
                    p.x,
                    p.y
                );
            }
        }
        if let (Some(model), Some(after)) = (badges.as_mut(), proposed.as_ref()) {
            model.unlabelled += after
                .iter()
                .enumerate()
                .filter(|(n, p)| !used.contains(n) && b[*n].star == 0 && p.star != 0)
                .count();
        }
    }
    println!(
        "frames {} new names outside labels {unmatched}",
        data.frames.len()
    );
    println!("field {field:?}\nbench {bench:?}");
    // The machine-readable report contains counts only.
    println!("identity_by_label {}", serde_json::to_string(&by_id)?);
    if simulated.is_some() {
        println!(
            "pairs original {:?}\npairs identity {:?}",
            pairs[0], pairs[1]
        );
    }
    if let Some(model) = badges {
        println!("pairs badge {:?}", pairs[2]);
        println!("supplemental stars outside labels {}", model.unlabelled);
        println!(
            "field badges {:?}\nbench badges {:?}",
            model.zones[0], model.zones[1]
        );
        ensure!(
            model.zones.iter().all(badge::Score::clean) && model.unlabelled == 0,
            "additional stars require review"
        );
    }
    ensure!(
        pairs.iter().all(merges::Score::clean),
        "changed merge requires review"
    );
    ensure!(field.known > 0 && bench.known > 0 && field.base_correct + bench.base_correct > 0);
    ensure!(
        unmatched == 0,
        "additional names outside labelled positions require review"
    );
    for zone in [field, bench] {
        ensure!(
            zone.lost == 0 && zone.new_wrong == 0 && zone.new_unverified == 0,
            "new identity requires review"
        );
    }
    Ok(())
}
