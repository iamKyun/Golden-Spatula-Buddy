//! The application owns models/builtin. No catalog, download or mutable "active" pointer.
//! Never enumerate the user's model directories or use an earlier automatic installation.
use super::{check_classifiers, roster, IdentityCoverage, Pack, Roster, RUNTIME};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{fs, path::Path};

// Pin the exact installed manifest to this EXE. A portable merge interrupted between
// versions cannot silently mix a new classifier with the previous season's labels.
const MANIFEST: &[u8] = include_bytes!("../../../models/builtin/manifest.json");
const MODELS: [&str; 6] = [
    "onnxruntime.dll",
    "board.onnx",
    "rec.onnx",
    "names.onnx",
    "identity.onnx",
    "augments.onnx",
];

fn open(models: &Path) -> Result<Pack> {
    let dir = models.join("builtin");
    let file = dir.join("manifest.json");
    ensure!(fs::metadata(&file)?.len() == MANIFEST.len() as u64);
    ensure!(fs::read(file)? == MANIFEST);
    let manifest: Value = serde_json::from_slice(MANIFEST)?;
    ensure!(manifest["onnxruntime.dll"] == RUNTIME);
    Ok(Pack { dir, manifest })
}

// Reading the small label specifications requires no ONNX session. The reader
// independently checks each network's bytes before its first inference.
fn match_season(pack: &Pack, db: &Value) -> Result<(Roster, IdentityCoverage)> {
    let labels = roster(pack, db)?;
    let coverage = check_classifiers(&pack.dir, &pack.manifest, &labels, db)?;
    Ok((labels, coverage))
}

pub(super) fn candidate(models: &Path, db: &Value) -> Option<(Pack, Option<Roster>)> {
    let pack = open(models).ok()?;
    let (labels, _) = match_season(&pack, db).ok()?;
    Some((pack, Some(labels)))
}

fn verified(models: &Path) -> Result<Pack> {
    let pack = open(models)?;
    for name in MODELS
        .into_iter()
        .chain(["names.json", "identity.json", "augments.json"])
    {
        pack.bytes(name)?;
    }
    Ok(pack)
}

// Report installed capabilities, never claim that a model has run on a frame.
// This pass only runs off the capture thread when the season catalog is loaded.
pub(crate) fn status(models: &Path, db: &Value) -> Value {
    let set = &db["set"];
    let Ok(pack) = verified(models) else {
        return json!({"set":set,"phase":"error","detail":"内置文件缺失或损坏，请用完整安装包或便携包修复"});
    };
    let Ok((_, ids)) = match_season(&pack, db) else {
        return json!({"set":set,"phase":"incompatible","detail":"内置模型与当前赛季资料不匹配，使用基础识别"});
    };
    json!({"set":set, "phase":"ready","detail":"已内置 · 随应用更新",
        "identityIds":ids.active,"withdrawnIds":ids.withdrawn})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::vision;
    use anyhow::Context;
    use std::{collections::HashSet, io::Read, path::PathBuf};

    fn project() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_owned()
    }

    fn database(models: &Path) -> Result<Value> {
        let pack = open(models)?;
        let roster: Roster = serde_json::from_slice(&pack.bytes("names.json")?)?;
        let augments: Value = serde_json::from_slice(&pack.bytes("augments.json")?)?;
        let mut deck = json!({});
        for pair in augments["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g.as_array().unwrap())
        {
            deck[pair[0].as_str().unwrap()] = pair[1].clone();
        }
        Ok(json!({"set":roster.set,"heroes":roster.labels.iter()
            .map(|(id,name)| json!({"id":id,"name":name})).collect::<Vec<_>>(),"hex":deck}))
    }

    #[test]
    fn built_in_models_run_without_a_network_or_existing_cache() -> Result<()> {
        let models = project().join("models");
        let db = database(&models)?;
        let report = status(&models, &db);
        assert_eq!(report["phase"], "ready");
        let active = report["identityIds"].as_array().unwrap();
        let withdrawn = report["withdrawnIds"].as_array().unwrap();
        let identity: Value = serde_json::from_slice(&open(&models)?.bytes("identity.json")?)?;
        assert_eq!(
            identity["ids"].as_array().unwrap().len(),
            active.len() + withdrawn.len()
        );
        assert!(withdrawn.iter().all(|id| !active.contains(id)));
        assert!(active.len() >= 2);
        if identity["sha256"] == "7ca5198c246767b1d9e19f8d5f5fbfa33c60ea29a7b58b31f964d2fe93ba2841"
        {
            assert_eq!(active.len(), 21);
            assert_eq!(withdrawn, &[json!("1550")]);
        }
        let (pack, _) = candidate(&models, &db).context("缺少内置模型")?;
        vision::check_models(&pack.dir, &db)?;
        Ok(())
    }

    #[test]
    fn automatic_cache_is_ignored_and_wrong_seasons_are_rejected() -> Result<()> {
        let models = project().join("models");
        let db = database(&models)?;
        let temp = tempfile::tempdir()?;
        let legacy = temp.path().join("vision-auto");
        fs::create_dir(&legacy)?;
        fs::write(legacy.join("active.json"), b"legacy")?;
        assert!(candidate(temp.path(), &db).is_none());
        assert_eq!(status(temp.path(), &db)["phase"], "error");
        assert_eq!(fs::read(legacy.join("active.json"))?, b"legacy");
        let builtin = temp.path().join("builtin");
        fs::create_dir(&builtin)?;
        fs::write(builtin.join("manifest.json"), vec![b' '; MANIFEST.len()])?;
        assert!(open(temp.path()).is_err());
        fs::write(builtin.join("manifest.json"), MANIFEST)?;
        assert!(candidate(temp.path(), &db).is_none());
        for key in ["set", "heroes", "hex"] {
            let mut changed = db.clone();
            match key {
                "heroes" => changed["heroes"][0]["name"] = json!("另一种形态"),
                "set" => changed["set"] = json!(999),
                _ => changed["hex"]["0"] = json!("其他强化"),
            };
            let report = status(&models, &changed);
            assert_eq!(report["phase"], "incompatible");
            assert!(report.get("identityIds").is_none());
            assert!(candidate(&models, &changed).is_none());
        }
        Ok(())
    }

    #[test]
    fn source_archive_includes_editable_weights_and_training_code() -> Result<()> {
        let models = project().join("models");
        let pack = open(&models)?;
        let bytes = pack.bytes("source.zip")?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let mut found = HashSet::new();
        let mut total = 0;
        for index in 0..zip.len() {
            let mut file = zip.by_index(index)?;
            let name = file.name()?.into_owned();
            assert!(file.enclosed_name().is_some() && file.is_file() && !file.is_symlink());
            assert!(name.starts_with("source/") && found.insert(name));
            let len = file.size();
            total += len;
            assert!(len > 0 && total <= 80 * 1024 * 1024);
            assert_eq!(
                std::io::copy(&mut (&mut file).take(len + 1), &mut std::io::sink())?,
                len
            );
        }
        for key in ["board", "augments", "identity"] {
            assert!(found.contains(&format!("source/{key}.safetensors")));
            assert!(found.contains(&format!("source/tools/vision/train_{key}.py")));
        }
        assert!(found.contains("source/tools/vision/restore_board.py"));
        assert!(found
            .iter()
            .any(|name| name.starts_with("source/ultralytics-") && name.ends_with(".tar.gz")));
        Ok(())
    }

    #[test]
    #[ignore = "requires local DataTFT and PC replay fixtures"]
    fn installed_models_recognize_local_pc_frames() -> Result<()> {
        let work = std::env::var_os("BUDDY_VISION_TEST_WORK")
            .map(PathBuf::from)
            .unwrap_or_else(|| project().join(".work"));
        let home = std::env::var_os("BUDDY_VISION_TEST_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(project);
        let library = std::env::var_os("BUDDY_VISION_TEST_LIBRARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| work.join("datatft-test"));
        let db = crate::data::load(&library).context("DataTFT 资料")?;
        let models = home.join("models");
        let report = status(&models, &db);
        assert_eq!(report["phase"], "ready");
        let local = vision::Local::open(&home.join("data/img"), &db);
        assert_eq!(
            local.pack.context("未加载内置模型")?.dir,
            models.join("builtin")
        );
        vision::check_models(&models.join("builtin"), &db)?;
        vision::check_installed_classifiers(&home.join("data/img"), &db, &work)?;
        println!(
            "五个内置模型通过 CPU 推理及实图检查，弈子身份启用 {} 类",
            report["identityIds"].as_array().unwrap().len()
        );
        Ok(())
    }
}
