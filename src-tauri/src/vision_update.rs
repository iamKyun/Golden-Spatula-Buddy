//! Versioned model installs live beside the portable executable. Never replace a loaded DLL.
use crate::download::{Meter, Progress};
use crate::{data, post, reader::vision, worker::Task, StateRef};
use anyhow::{ensure, Context, Result};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::Ordering,
        mpsc::{Receiver, RecvTimeoutError},
        Arc,
    },
    time::Duration,
};
use tauri::AppHandle;
use zip::ZipArchive;

const INDEX_URL: &str =
    "https://raw.githubusercontent.com/iamKyun/Golden-Spatula-Buddy/main/tools/vision/index.json";
const SEED: &str = include_str!("../../tools/vision/index.json");
const MAX_ZIP: u64 = 80 * 1024 * 1024;
const MAX_INDEX: u64 = 128 * 1024;
const FILES: &[&str] = &[
    "manifest.json",
    "names.json",
    "names.onnx",
    "board.onnx",
    "rec.onnx",
    "onnxruntime.dll",
    "Apache-2.0.txt",
    "MIT.txt",
    "Ultralytics-AGPL-3.0.txt",
    "ORT-LICENSE.txt",
    "ORT-Privacy.md",
    "ORT-ThirdPartyNotices.txt",
    "README.md",
];
const CLASSIFIERS: &[&str] = &[
    "identity.json",
    "identity.onnx",
    "augments.json",
    "augments.onnx",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Release {
    format: u32,
    set: u64,
    roster: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    augments: Option<String>,
    revision: u32,
    tag: String,
    size: u64,
    sha256: String,
    manifest: String,
}

fn hash_ok(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Release {
    fn files(&self) -> impl Iterator<Item = &'static str> {
        let extra = if self.format == 2 { CLASSIFIERS } else { &[] };
        FILES.iter().chain(extra).copied()
    }

    fn compatible(&self, key: &Key) -> bool {
        let Some(ver) = self.tag.strip_prefix('v') else {
            return false;
        };
        let supported = match self.format {
            1 => self.augments.is_none(),
            2 => self.augments.as_deref().is_some_and(|trained| {
                key.augments.as_deref().is_some_and(|active| {
                    trained == active
                        || data::compatible_augment_roster(key.set, active) == Some(trained)
                })
            }),
            _ => false,
        };
        supported
            && self.set == key.set
            && self.roster == key.roster
            && self.revision > 0
            && (1..=MAX_ZIP).contains(&self.size)
            && hash_ok(&self.sha256)
            && hash_ok(&self.manifest)
            && ver.split('.').count() == 3
            && ver
                .split('.')
                .all(|p| (1..=6).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    }
    fn url(&self) -> String {
        format!("https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/{0}/GoldenSpatulaBuddy-Vision-{0}-S{1}.zip", self.tag, self.set)
    }
}

struct Key {
    set: u64,
    roster: String,
    augments: Option<String>,
}

fn key(db: &Value) -> Result<Key> {
    let names = vision::labels(db)?;
    // Missing or damaged augment data can still use the legacy base pack.
    let augments = vision::augment_digest(db);
    Ok(Key {
        set: db["set"].as_u64().filter(|s| *s > 0).context("赛季")?,
        roster: vision::digest(&serde_json::to_vec(&names)?),
        augments,
    })
}

fn select(bytes: &[u8], key: &Key) -> Result<Option<Release>> {
    ensure!(bytes.len() as u64 <= MAX_INDEX);
    let index: Value = serde_json::from_slice(bytes)?;
    let mut best: Option<Release> = None;
    for row in index["packs"].as_array().context("模型清单")? {
        let Ok(item) = serde_json::from_value::<Release>(row.clone()) else {
            continue;
        };
        if item.compatible(key) {
            if let Some(current) = &best {
                ensure!(
                    item.revision != current.revision || item == *current,
                    "模型版本冲突"
                );
                if item.revision <= current.revision {
                    continue;
                }
            }
            best = Some(item);
        }
    }
    Ok(best)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Installed {
    dir: String,
    release: Release,
}

fn installed(root: &Path) -> Vec<Installed> {
    let path = root.join("active.json");
    if !fs::metadata(&path).is_ok_and(|f| f.len() <= MAX_INDEX) {
        return vec![];
    }
    let Ok(raw) = fs::read(path) else {
        return vec![];
    };
    let mut rows = serde_json::from_slice::<Vec<Installed>>(&raw).unwrap_or_default();
    rows.retain(|i| managed_name(&i.dir));
    rows.truncate(2);
    rows
}

fn manifest_at(path: &Path, release: &Release) -> Result<Value> {
    let file = path.join("manifest.json");
    ensure!(fs::metadata(&file)?.len() <= MAX_INDEX);
    let bytes = fs::read(file)?;
    ensure!(vision::digest(&bytes) == release.manifest);
    let m: Value = serde_json::from_slice(&bytes)?;
    ensure!(m["onnxruntime.dll"] == vision::RUNTIME);
    if release.format == 2 {
        check_manifest(&m, release)?;
    }
    Ok(m)
}

// Training sources are part of the reviewed archive, never runtime inputs.
// Check the source inventory against the same manifest without extracting it.
fn check_manifest(m: &Value, pack: &Release) -> Result<()> {
    let rows = m.as_object().context("模型文件清单")?;
    for name in pack.files().skip(1).chain([
        "source/board.safetensors",
        "source/identity.safetensors",
        "source/augments.safetensors",
        "source/tools/vision/train_identity.py",
        "source/tools/vision/train_augments.py",
    ]) {
        ensure!(rows.contains_key(name), "增强包缺少必需文件");
    }
    for (name, value) in rows {
        ensure!(value.as_str().is_some_and(hash_ok));
        let source = name.starts_with("source/")
            && name.len() <= 160
            && name.split('/').all(|part| {
                !matches!(part, "" | "." | "..")
                    && part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            });
        ensure!(source || pack.files().skip(1).any(|n| n == name));
    }
    Ok(())
}

fn verify_sources<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    manifest: &Value,
    idle: &impl Fn() -> bool,
) -> Result<()> {
    let rows = manifest.as_object().context("模型文件清单")?;
    ensure!(zip.len() == rows.len() + 1);
    let mut buffer = vec![0u8; 128 * 1024];
    let mut total = 0;
    for (name, hash) in rows.iter().filter(|(name, _)| name.starts_with("source/")) {
        let mut file = zip.by_name(&format!("models/vision/{name}"))?;
        let size = file.size();
        ensure!(file.is_file() && (1..=32 * 1024 * 1024).contains(&size));
        total += size;
        ensure!(total <= MAX_ZIP);
        let mut hasher = Sha256::new();
        let mut count = 0;
        loop {
            ensure!(idle(), "推迟安装");
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            ensure!(count <= size);
            hasher.update(&buffer[..n]);
        }
        ensure!(count == size && *hash == vision::hex_digest(&hasher.finalize()));
    }
    Ok(())
}

// Evaluate the backup only if the reader actually needs it. No file checks
// run from the fast shop, strip classification or capture loops.
pub(crate) fn model_dirs<'a>(models: &Path, db: &'a Value) -> impl Iterator<Item = PathBuf> + 'a {
    let root = models.join("vision-auto");
    let key = key(db).ok();
    installed(&root)
        .into_iter()
        .filter_map(move |item| {
            let dir = root.join(item.dir);
            (item.release.compatible(key.as_ref()?) && validate(&dir, &item.release, db).is_ok())
                .then_some(dir)
        })
        .chain([models.join("vision")])
}

fn limit(name: &str) -> u64 {
    if name == "augments.json" {
        vision::AUGMENT_SPEC_BYTES
    } else if name == "identity.json" {
        vision::IDENTITY_SPEC_BYTES
    } else if name == "augments.onnx" {
        vision::AUGMENT_MODEL_BYTES
    } else if name == "identity.onnx" {
        vision::IDENTITY_MODEL_BYTES
    } else if name == "manifest.json" || name == "names.json" {
        MAX_INDEX
    } else if name.ends_with(".dll") || name.ends_with(".onnx") {
        32 * 1024 * 1024 - 1
    } else {
        2 * 1024 * 1024
    }
}

fn validate(dir: &Path, pack: &Release, db: &Value) -> Result<vision::IdentityCoverage> {
    let manifest = manifest_at(dir, pack)?;
    for name in pack.files().skip(1) {
        let path = dir.join(name);
        ensure!((1..=limit(name)).contains(&fs::metadata(&path)?.len()));
        ensure!(manifest[name] == vision::digest(&fs::read(path)?));
    }
    let labels = vision::check_labels(&fs::read(dir.join("names.json"))?, db)?;
    if pack.format == 2 {
        return vision::check_classifiers(dir, &manifest, &labels, db);
    }
    Ok(vision::IdentityCoverage::default())
}

// Only write literal application filenames. Never extract scripts, symlinks, paths or a full tree.
fn unpack<R: Read + Seek>(
    archive: R,
    dir: &Path,
    pack: &Release,
    db: &Value,
    idle: &impl Fn() -> bool,
) -> Result<vision::IdentityCoverage> {
    let mut zip = ZipArchive::new(archive)?;
    ensure!(zip.len() <= 96);
    for name in pack.files() {
        ensure!(idle(), "推迟安装");
        let mut item = zip.by_name(&format!("models/vision/{name}"))?;
        let size = item.size();
        ensure!(item.is_file() && (1..=limit(name)).contains(&size));
        let mut out = fs::File::create_new(dir.join(name))?;
        let n = std::io::copy(&mut (&mut item).take(size + 1), &mut out)?;
        ensure!(n == size);
        out.sync_all()?;
    }
    if pack.format == 2 {
        verify_sources(&mut zip, &manifest_at(dir, pack)?, idle)?;
    }
    validate(dir, pack, db)
}

fn download(
    mut input: impl Read,
    out: &mut (impl Write + Seek),
    pack: &Release,
    idle: &impl Fn() -> bool,
    progress: impl Fn(Progress),
) -> Result<()> {
    let mut buffer = vec![0; 128 * 1024];
    let mut hasher = Sha256::new();
    let mut count = 0;
    let mut meter = Meter::new(pack.size);
    loop {
        ensure!(idle(), "推迟下载");
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(count <= pack.size && count <= MAX_ZIP);
        hasher.update(&buffer[..n]);
        out.write_all(&buffer[..n])?;
        if let Some(update) = meter.received(count) {
            progress(update);
        }
    }
    ensure!(
        count == pack.size && vision::hex_digest(&hasher.finalize()) == pack.sha256,
        "增强包校验失败"
    );
    out.rewind()?;
    progress(Progress::verified(count));
    Ok(())
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|r| {
            let host = r.url().host_str().unwrap_or("");
            if r.previous().len() < 5
                && r.url().scheme() == "https"
                && matches!(
                    host,
                    "github.com"
                        | "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "raw.githubusercontent.com"
                )
            {
                r.follow()
            } else {
                r.stop()
            }
        }))
        .user_agent(concat!("Golden-Spatula-Buddy/", env!("BUDDY_APP_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(240))
        .build()?)
}
fn fetch(client: &Client, url: &str) -> Result<Box<dyn Read>> {
    let mut req = client.get(url);
    if url == INDEX_URL {
        req = req.timeout(Duration::from_secs(15));
    }
    let response = req.send()?.error_for_status()?;
    ensure!(response.status().is_success());
    Ok(Box::new(response))
}

fn activate(
    root: &Path,
    stage: tempfile::TempDir,
    release: &Release,
    previous: Option<Installed>,
) -> Result<()> {
    let dir = stage
        .path()
        .file_name()
        .context("模型目录")?
        .to_string_lossy()
        .into_owned();
    let mut entries = vec![Installed {
        dir,
        release: release.clone(),
    }];
    entries.extend(previous);
    // The pointer is the only mutable file. The old pack stays usable by in-flight readers.
    data::atomic(&root.join("active.json"), &serde_json::to_vec(&entries)?)?;
    let _ = stage.keep();
    Ok(())
}

// Only reclaim files that belong to the installer. Never follow an unknown directory or remove a user's files.
fn prune(root: &Path) {
    let keep = installed(root);
    if keep.is_empty() {
        return;
    }
    let Ok(children) = fs::read_dir(root) else {
        return;
    };
    for child in children.flatten() {
        let file = child.file_name();
        let Some(name) = file.to_str() else { continue };
        if !managed_name(name)
            || keep.iter().any(|p| p.dir == name)
            || !child
                .file_type()
                .is_ok_and(|f| f.is_dir() && !f.is_symlink())
        {
            continue;
        }
        let path = child.path();
        let files = match fs::read(path.join(".buddy")).as_deref() {
            Ok(b"vision-1") => &[][..],
            Ok(b"vision-2") => CLASSIFIERS,
            _ => continue,
        };
        // A previous DLL can still be mapped on Windows. Retry after the next launch.
        let dll = path.join("onnxruntime.dll");
        if dll.exists() && fs::remove_file(dll).is_err() {
            continue;
        }
        for &file in FILES.iter().chain(files) {
            let _ = fs::remove_file(path.join(file));
        }
        let _ = fs::remove_file(path.join(".buddy"));
        let _ = fs::remove_dir(path);
    }
}

fn managed_name(name: &str) -> bool {
    name.strip_prefix("pack-")
        .is_some_and(|tail| tail.len() == 16 && tail.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn newest(
    seed: Option<Release>,
    online: Option<Release>,
    current: Option<Release>,
) -> Option<Release> {
    // Prefer published-in-binary or installed metadata on ties. Never downgrade a known-good install.
    online
        .into_iter()
        .chain(seed)
        .chain(current)
        .max_by_key(|p| p.revision)
}

const NORMAL: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(15 * 60);
const DEFER: Duration = Duration::from_secs(3);

// The ID list comes from the manifest-checked classifier, never the download index.
type Verified<'a> = (&'a Release, &'a vision::IdentityCoverage);

fn update(
    state: &StateRef,
    db: &Arc<Value>,
    get: impl Fn(&str) -> Result<Box<dyn Read>>,
    show: impl Fn(&str, &str, Option<Progress>, Option<Verified<'_>>),
) -> Result<Duration> {
    update_with_seed(state, db, SEED.as_bytes(), get, show)
}

fn update_with_seed(
    state: &StateRef,
    db: &Arc<Value>,
    seed: &[u8],
    get: impl Fn(&str) -> Result<Box<dyn Read>>,
    show: impl Fn(&str, &str, Option<Progress>, Option<Verified<'_>>),
) -> Result<Duration> {
    let key = key(db)?;
    let models = state.dir.parent().context("安装路径")?.join("models");
    let root = models.join("vision-auto");
    let idle =
        || !state.playing.load(Ordering::Relaxed) && Arc::ptr_eq(&*state.lib.read().unwrap(), db);
    if !idle() {
        return Ok(DEFER);
    }
    show("checking", "检查模型", None, None);
    let rows = installed(&root);
    let (existing, installed_ids) = rows
        .iter()
        .filter(|i| i.release.compatible(&key))
        .find_map(|i| {
            let ids = validate(&root.join(&i.dir), &i.release, db).ok()?;
            Some((Some(i.clone()), ids))
        })
        .unwrap_or_default();
    // If a previously selected directory was damaged between launches, put the
    // verified backup first before trying the network. Keep the old files until repair succeeds.
    if let (Some(active), Some(good)) = (rows.first(), existing.as_ref()) {
        if active.dir != good.dir && active.release.compatible(&key) {
            let now = state.lib.read().unwrap();
            ensure!(Arc::ptr_eq(&*now, db) && !state.playing.load(Ordering::Relaxed));
            data::atomic(
                &root.join("active.json"),
                &serde_json::to_vec(&[good, active])?,
            )?;
            let _ = state.tx.send(Task::Vision);
        }
    }
    ensure!(idle());
    let result = get(INDEX_URL).and_then(|response| {
        let mut bytes = Vec::new();
        response.take(MAX_INDEX + 1).read_to_end(&mut bytes)?;
        select(&bytes, &key)
    });
    let online = result.is_ok();
    let seed = select(seed, &key)?;
    let target = newest(
        seed,
        result.unwrap_or_default(),
        existing.as_ref().map(|i| i.release.clone()),
    );
    let Some(pack) = target else {
        if !online {
            anyhow::bail!("暂时无法检查更新")
        }
        show("waiting", "暂无匹配模型 · 使用本地识别", None, None);
        return Ok(NORMAL);
    };
    let ready = |ids: &vision::IdentityCoverage| {
        let label = if online {
            "已安装"
        } else {
            "已安装 · 稍后检查更新"
        };
        show(
            "ready",
            &format!("第 {} 版 · {label}", pack.revision),
            None,
            Some((&pack, ids)),
        );
        if online {
            NORMAL
        } else {
            RETRY
        }
    };
    ensure!(idle());
    if existing.as_ref().is_some_and(|i| i.release == pack) {
        prune(&root);
        return Ok(ready(&installed_ids));
    }
    // A matching hand-installed archive is already usable. Leave it untouched.
    if existing.is_none()
        || (pack.format == 2 && existing.as_ref().is_some_and(|i| i.release.format == 1))
    {
        if let Ok(ids) = validate(&models.join("vision"), &pack, db) {
            return Ok(ready(&ids));
        }
    }
    show(
        "downloading",
        "下载增强包",
        Some(Progress::start(pack.size)),
        None,
    );
    fs::create_dir_all(&root).context("无法创建模型目录")?;
    let mut zip = tempfile::tempfile_in(&root).context("无法写入模型目录")?;
    let response = get(&pack.url())?;
    download(response, &mut zip, &pack, &idle, |p| {
        show("downloading", "下载增强包", Some(p), None)
    })?;
    show("installing", "校验并安装", None, None);
    let stage = tempfile::Builder::new()
        .prefix("pack-")
        .rand_bytes(16)
        .tempdir_in(&root)?;
    fs::write(
        stage.path().join(".buddy"),
        format!("vision-{}", pack.format),
    )?;
    let ids = unpack(zip, stage.path(), &pack, db, &idle)?;
    ensure!(idle());
    vision::check_models(stage.path(), db)?;
    let previous = existing.or_else(|| rows.into_iter().find(|i| !i.release.compatible(&key)));
    {
        let now = state.lib.read().unwrap();
        ensure!(Arc::ptr_eq(&*now, db) && !state.playing.load(Ordering::Relaxed));
        activate(&root, stage, &pack, previous)?;
    }
    let _ = state.tx.send(Task::Vision);
    prune(&root);
    Ok(ready(&ids))
}

fn progress(
    set: u64,
    phase: &str,
    detail: &str,
    transfer: Option<Progress>,
    verified: Option<Verified<'_>>,
) -> Value {
    let mut event = json!({"set":set,"phase":phase,"detail":detail,"percent":null});
    if let Some(update) = transfer.filter(|_| phase == "downloading") {
        event["percent"] = json!(update.percent());
        event["size"] = json!(update.size);
        event["received"] = json!(update.received);
        event["bytesPerSecond"] = json!(update.bytes_per_second);
    }
    // These are the capabilities of the checked package only. A sidecar may
    // work independently and is reported by the reader after successful use.
    if let Some((pack, ids)) = verified.filter(|(p, _)| phase == "ready" && p.set == set) {
        event["format"] = json!(pack.format);
        event["revision"] = json!(pack.revision);
        event["identity"] = json!(pack.format == 2);
        if pack.format == 2 && !ids.active.is_empty() {
            event["identityIds"] = json!(ids.active);
            if !ids.withdrawn.is_empty() {
                event["withdrawnIds"] = json!(ids.withdrawn);
            }
        }
        event["augments"] = json!(pack.format == 2);
    }
    event
}

pub(crate) fn launch(app: AppHandle, state: StateRef, rx: Receiver<()>) {
    // Smoke and explicit screenshot replay must stay offline and leave the user's models alone.
    if cfg!(feature = "smoke") || std::env::args_os().any(|s| s == "--preview-stdin") {
        return;
    }
    std::thread::spawn(move || {
        crate::low_priority();
        if rx.recv().is_err() {
            return;
        }
        let mut deferred = None;
        loop {
            while rx.try_recv().is_ok() {}
            let db = state.lib.read().unwrap().clone();
            let set = db["set"].as_u64().unwrap_or(0);
            let mut delay = NORMAL;
            if set != 0 {
                let result = if state.playing.load(Ordering::Relaxed) {
                    Ok(DEFER)
                } else {
                    client().and_then(|http| {
                        update(
                            &state,
                            &db,
                            |url| fetch(&http, url),
                            |phase, detail, percent, pack| {
                                post(
                                    &app,
                                    "visionUpdate",
                                    progress(set, phase, detail, percent, pack),
                                )
                            },
                        )
                    })
                };
                if !Arc::ptr_eq(&*state.lib.read().unwrap(), &db) {
                    continue;
                }
                delay = match result {
                    _ if state.playing.load(Ordering::Relaxed) => DEFER,
                    Ok(wait) => wait,
                    Err(_) => {
                        post(
                            &app,
                            "visionUpdate",
                            json!({"set":set,"phase":"error","detail":"更新未完成 · 保留本地识别，稍后重试"}),
                        );
                        RETRY
                    }
                };
                if delay == DEFER {
                    if deferred != Some(set) {
                        post(
                            &app,
                            "visionUpdate",
                            json!({"set":set,"phase":"deferred","detail":"对局结束后自动更新"}),
                        );
                        deferred = Some(set);
                    }
                } else {
                    deferred = None
                }
            }
            match rx.recv_timeout(delay) {
                Err(RecvTimeoutError::Disconnected) => break,
                Ok(()) => deferred = None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, io::Cursor, sync::mpsc};
    fn candidates(models: &Path, db: &Value) -> Vec<PathBuf> {
        model_dirs(models, db).collect()
    }
    fn fixture() -> Value {
        json!({"set":20,"heroes":(0..40).map(|i|json!({"id":i.to_string(),"name":format!("测试{i}")})).collect::<Vec<_>>()})
    }
    fn sample() -> Release {
        let index: Value = serde_json::from_str(SEED).unwrap();
        let legacy = index["packs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["format"] == 1 && r["revision"] == 1 && r["set"] == 19 && r["tag"] == "v1.1.0"
            })
            .expect("retain the S19 legacy release for v1 clients");
        serde_json::from_value(legacy.clone()).unwrap()
    }
    fn test_state(dir: &Path, db: Arc<Value>) -> (StateRef, Receiver<Task>) {
        let (tx, rx) = mpsc::channel();
        let (model_checks, _) = mpsc::sync_channel(1);
        let state = crate::Shared {
            log: crate::diagnostics::Log::new(dir),
            dir: dir.join("data"),
            lib: db.into(),
            tx,
            model_checks,
            hud: Default::default(),
            epoch: Default::default(),
            live: Default::default(),
            busy: Default::default(),
            playing: Default::default(),
        };
        (Arc::new(state), rx)
    }
    #[test]
    fn roster_and_revision_must_match() -> Result<()> {
        let mut db = fixture();
        let current = key(&db)?;
        db["heroes"].as_array_mut().unwrap().reverse();
        assert_eq!(key(&db)?.roster, current.roster);
        let first = Release {
            set: current.set,
            roster: current.roster.clone(),
            ..sample()
        };
        let second = Release {
            revision: first.revision + 1,
            tag: "v1.3.0".into(),
            ..first.clone()
        };
        let other = Release {
            format: 2,
            revision: 10,
            ..first.clone()
        };
        let list = serde_json::to_vec(&json!({"packs":[second,other,first]}))?;
        assert_eq!(select(&list, &current)?, Some(second.clone()));
        let mut future = key(&db)?;
        future.set += 1;
        assert!(select(&list, &future)?.is_none());
        assert_eq!(
            newest(None, Some(first.clone()), Some(second.clone())),
            Some(second)
        );
        db["heroes"][0]["name"] = json!("新名字");
        assert!(select(&list, &key(&db)?)?.is_none());
        db["heroes"][0]["id"] = db["heroes"][1]["id"].clone();
        assert!(key(&db).is_err());
        assert!(!Release {
            tag: "../../other".into(),
            ..first.clone()
        }
        .compatible(&current));
        assert!(!Release {
            size: MAX_ZIP + 1,
            ..first
        }
        .compatible(&current));
        Ok(())
    }

    #[test]
    fn only_active_download_exposes_its_measured_rate() {
        let update = Some(Progress {
            size: 1 << 20,
            received: 1 << 18,
            bytes_per_second: Some(9000),
        });
        let event = progress(19, "downloading", "", update, None);
        assert_eq!(event["received"], 1 << 18);
        assert_eq!(event["size"], 1 << 20);
        assert_eq!(event["percent"], 25);
        assert_eq!(event["bytesPerSecond"], 9000);
        for phase in ["deferred", "error", "ready"] {
            let event = progress(19, phase, "", update, None);
            assert!(event.get("bytesPerSecond").is_none() && event["percent"].is_null());
        }
    }

    #[test]
    fn stream_checks_size_digest_and_game_state() -> Result<()> {
        let raw = vec![47u8; 300000];
        let good = Release {
            size: raw.len() as u64,
            sha256: vision::digest(&raw),
            ..sample()
        };
        let mut out = Cursor::new(Vec::new());
        let pct = RefCell::new(Vec::new());
        download(&raw[..], &mut out, &good, &|| true, |p| {
            pct.borrow_mut().push(p.percent())
        })?;
        assert_eq!(out.position(), 0);
        assert_eq!(pct.borrow().last(), Some(&100));
        assert!(download(&raw[1..], &mut out, &good, &|| true, |_| {}).is_err());
        assert!(download(&raw[..], &mut out, &good, &|| false, |_| {}).is_err());
        assert!(download(
            &raw[..],
            &mut out,
            &Release {
                size: 20,
                ..good.clone()
            },
            &|| true,
            |_| {}
        )
        .is_err());
        assert!(download(
            &raw[..],
            &mut out,
            &Release {
                sha256: "0".repeat(64),
                ..good
            },
            &|| true,
            |p| assert!(p.percent() < 100)
        )
        .is_err());
        Ok(())
    }

    #[test]
    fn idle_only_and_no_cross_season_install() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Arc::new(fixture());
        let (state, _) = test_state(dir.path(), db.clone());
        state.playing.store(true, Ordering::SeqCst);
        assert_eq!(
            update(
                &state,
                &db,
                |_| panic!("network during play"),
                |_, _, _, _| {}
            )?,
            DEFER
        );
        state.playing.store(false, Ordering::SeqCst);
        let end = update(
            &state,
            &db,
            |url| {
                assert_eq!(url, INDEX_URL);
                Ok(Box::new(Cursor::new(br#"{"packs":[]}"#)))
            },
            |_, _, _, _| {},
        )?;
        assert_eq!(end, NORMAL);
        assert_eq!(candidates(dir.path(), &db), [dir.path().join("vision")]);
        assert!(!dir.path().join("models/vision-auto").exists());
        Ok(())
    }

    #[test]
    fn invalid_archive_never_replaces_previous_or_extracts_paths() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Arc::new(fixture());
        let Key { set, roster, .. } = key(&db)?;
        let (state, rx) = test_state(dir.path(), db.clone());
        let root = dir.path().join("models/vision-auto");
        fs::create_dir_all(&root)?;
        fs::write(root.join("active.json"), "[]")?;
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file("../escaped", zip::write::SimpleFileOptions::default())?;
        w.write_all(b"ignored")?;
        let raw = w.finish()?.into_inner();
        let item = Release {
            set,
            roster,
            size: raw.len() as u64,
            sha256: vision::digest(&raw),
            ..sample()
        };
        let index = serde_json::to_vec(&json!({"packs":[item]}))?;
        assert!(update(
            &state,
            &db,
            |url| Ok(Box::new(Cursor::new(if url == INDEX_URL {
                index.clone()
            } else {
                raw.clone()
            }))),
            |_, _, _, _| {}
        )
        .is_err());
        assert_eq!(fs::read(root.join("active.json"))?, b"[]");
        assert_eq!(fs::read_dir(root)?.count(), 1);
        assert!(rx.try_recv().is_err());
        assert!(!managed_name("../vision"));
        Ok(())
    }

    #[test]
    #[ignore = "downloads the published GitHub model for a synchronized library"]
    fn online_install() -> Result<()> {
        let work = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".work");
        let db = Arc::new(data::load(&work.join("sync-test")).context("library")?);
        let dir = tempfile::tempdir_in(&work)?;
        let (state, rx) = test_state(dir.path(), db.clone());
        let http = client()?;
        let calls = RefCell::new(Vec::new());
        let request = |url: &str| {
            calls.borrow_mut().push(url.to_owned());
            fetch(&http, url)
        };
        let trace = |phase: &str, detail: &str, pct: Option<Progress>, _: Option<Verified<'_>>| {
            if pct.is_none_or(|n| n.percent().is_multiple_of(20)) {
                println!("{phase} {detail} {pct:?}");
            }
        };
        assert_eq!(update(&state, &db, request, trace)?, NORMAL);
        assert!(matches!(rx.try_recv(), Ok(Task::Vision)));
        assert_eq!(update(&state, &db, request, trace)?, NORMAL);
        assert!(rx.try_recv().is_err());
        let urls = calls.borrow();
        assert_eq!(urls.len(), 3);
        assert_eq!(urls[0], INDEX_URL);
        assert_eq!(urls[2], INDEX_URL);
        assert!(urls[1]
            .starts_with("https://github.com/iamKyun/Golden-Spatula-Buddy/releases/download/"));
        println!("One install, cached on second check: {}", urls[1]);
        Ok(())
    }

    #[test]
    fn v2_requires_both_exact_rosters_and_only_reports_verified_capabilities() -> Result<()> {
        let mut db = fixture();
        db["hex"] = json!({"30009":"投资++","20009":"投资+"});
        let k = key(&db)?;
        let old = Release {
            set: k.set,
            roster: k.roster.clone(),
            ..sample()
        };
        let new = Release {
            format: 2,
            revision: 2,
            tag: "v1.3.1".into(),
            augments: k.augments.clone(),
            ..old.clone()
        };
        let list = serde_json::to_vec(&json!({"packs":[new,old]}))?;
        assert_eq!(select(&list, &k)?, Some(new.clone()));
        let ids = vision::IdentityCoverage {
            active: vec!["1".to_owned(), "2".to_owned()],
            withdrawn: vec!["3".to_owned()],
        };
        let ready = progress(k.set, "ready", "", None, Some((&new, &ids)));
        assert_eq!(ready["identityIds"], json!(ids.active));
        assert_eq!(ready["withdrawnIds"], json!(ids.withdrawn));
        for phase in ["waiting", "downloading", "error"] {
            assert!(progress(k.set, phase, "", None, Some((&new, &ids)))
                .get("withdrawnIds")
                .is_none());
        }
        assert!(progress(k.set, "ready", "", None, Some((&old, &ids)))
            .get("identityIds")
            .is_none());
        assert!(progress(k.set + 1, "ready", "", None, Some((&new, &ids)))
            .get("identityIds")
            .is_none());
        assert_eq!(ready["revision"], 2);
        assert_eq!(ready["format"], 2);
        assert!(ready["identity"] == true && ready["augments"] == true);
        assert_eq!(
            progress(k.set, "ready", "", None, Some((&old, &Default::default())))["identity"],
            false
        );
        for phase in ["checking", "downloading", "error", "deferred"] {
            assert!(progress(k.set, phase, "", None, Some((&new, &ids)))
                .get("augments")
                .is_none());
        }
        db["hex"]["30009"] = json!("投资+");
        assert_eq!(select(&list, &key(&db)?)?, Some(old.clone()));
        db["hex"] = json!({"30008":"投资++","20009":"投资+"});
        assert_eq!(select(&list, &key(&db)?)?, Some(old.clone()));
        db["hex"] = Value::Null;
        assert_eq!(select(&list, &key(&db)?)?, Some(old));
        db["heroes"][0]["name"] = json!("另一种形态");
        assert!(select(&list, &key(&db)?)?.is_none());
        Ok(())
    }

    #[test]
    fn sources_are_verified_without_writing_them_to_disk() -> Result<()> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file(
            "models/vision/manifest.json",
            zip::write::SimpleFileOptions::default(),
        )?;
        w.write_all(b"{}")?;
        w.start_file(
            "models/vision/source/identity.safetensors",
            zip::write::SimpleFileOptions::default(),
        )?;
        w.write_all(b"weights")?;
        let mut archive = ZipArchive::new(w.finish()?)?;
        let mut manifest = json!({"source/identity.safetensors": vision::digest(b"weights")});
        verify_sources(&mut archive, &manifest, &|| true)?;
        assert!(verify_sources(&mut archive, &manifest, &|| false).is_err());
        manifest["source/identity.safetensors"] = json!(vision::digest(b"other"));
        assert!(verify_sources(&mut archive, &manifest, &|| true).is_err());
        assert!(verify_sources(&mut archive, &json!({}), &|| true).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "offline v2 package, matching library and PC inference fixtures"]
    fn install_v2_archive() -> Result<()> {
        let project = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let work = project.join(".work");
        let packages = std::env::var_os("BUDDY_VISION_TEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| project.join("dist"));
        let library = std::env::var_os("BUDDY_VISION_TEST_LIBRARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| work.join("sync-test"));
        let db = Arc::new(data::load(&library).context("library")?);
        let index = packages.join("index.json");
        let catalog = if index.is_file() {
            fs::read(index)?
        } else {
            SEED.as_bytes().to_vec()
        };
        let key = key(&db)?;
        let new = select(&catalog, &key)?.context("matching v2 release")?;
        ensure!(new.format == 2 && new.revision > 1);
        let old = sample();
        let legacy = serde_json::to_vec(&json!({"packs":[old]}))?;
        let dir = tempfile::tempdir_in(&work)?;
        let (state, rx) = test_state(dir.path(), db.clone());
        let models = dir.path().join("models");
        let icons = dir.path().join("data/img");
        let root = models.join("vision-auto");
        let last = RefCell::new(Value::Null);
        let run = |release: &Release, allow_file: bool| {
            update_with_seed(
                &state,
                &db,
                &legacy,
                |url| {
                    if url == INDEX_URL {
                        let rows = if release.format == 1 {
                            &legacy
                        } else {
                            &catalog
                        };
                        return Ok(Box::new(Cursor::new(rows.clone())));
                    }
                    ensure!(
                        allow_file && url == release.url(),
                        "unexpected package download"
                    );
                    let folder = if release.format == 1 {
                        work.join("download-v110")
                    } else {
                        packages.clone()
                    };
                    Ok(Box::new(fs::File::open(
                        folder.join(url.rsplit('/').next().unwrap()),
                    )?))
                },
                |phase, detail, pct, pack| {
                    *last.borrow_mut() = progress(key.set, phase, detail, pct, pack)
                },
            )
        };
        assert_eq!(run(&old, true)?, NORMAL);
        assert!(matches!(rx.try_recv(), Ok(Task::Vision)));
        let original = candidates(&models, &db);
        assert_eq!(last.borrow()["format"], 1);
        assert_eq!(run(&new, true)?, NORMAL);
        assert!(matches!(rx.try_recv(), Ok(Task::Vision)));
        let upgraded = candidates(&models, &db);
        assert_eq!(&upgraded[1..], &original);
        assert!(!upgraded[0].join("source").exists());
        assert_eq!(last.borrow()["format"], 2);
        assert_eq!(last.borrow()["identity"], true);
        assert_eq!(last.borrow()["augments"], true);
        let spec: Value = serde_json::from_slice(&fs::read(upgraded[0].join("identity.json"))?)?;
        let mut active = spec["ids"].clone();
        if spec["sha256"] == "7ca5198c246767b1d9e19f8d5f5fbfa33c60ea29a7b58b31f964d2fe93ba2841" {
            assert_eq!(last.borrow()["withdrawnIds"], json!(["1550"]));
            active.as_array_mut().unwrap().retain(|v| v != "1550");
            assert_eq!(active.as_array().unwrap().len(), 21);
        }
        assert_eq!(last.borrow()["identityIds"], active);
        vision::check_installed_classifiers(&icons, &db, &work)?;
        assert_eq!(run(&new, false)?, NORMAL);
        assert_eq!(last.borrow()["identityIds"], active);
        assert!(rx.try_recv().is_err());
        let mut wrong = (*db).clone();
        wrong["hex"]["30009"] = json!("档位已变化");
        assert_eq!(candidates(&models, &wrong), original);
        fs::write(upgraded[0].join("identity.onnx"), b"broken")?;
        assert_eq!(candidates(&models, &db), original);
        assert!(run(&new, false).is_err());
        assert_eq!(installed(&root)[0].release, old);
        assert!(matches!(rx.try_recv(), Ok(Task::Vision)));
        state.playing.store(true, Ordering::SeqCst);
        assert_eq!(run(&new, false)?, DEFER);
        state.playing.store(false, Ordering::SeqCst);
        assert_eq!(run(&new, true)?, NORMAL);
        assert!(matches!(rx.try_recv(), Ok(Task::Vision)));
        assert_eq!(installed(&root)[0].release, new);
        vision::check_installed_classifiers(&icons, &db, &work)?;
        let manual = models.join("vision");
        fs::create_dir(&manual)?;
        let installed_dir = candidates(&models, &db).remove(0);
        for name in new.files() {
            fs::copy(installed_dir.join(name), manual.join(name))?;
        }
        // A hand-extracted v2 should not require another download, even when
        // upgrading from the v1 auto-installer.
        let legacy_active = installed(&root).remove(1);
        data::atomic(
            &root.join("active.json"),
            &serde_json::to_vec(&[legacy_active])?,
        )?;
        assert_eq!(run(&new, false)?, NORMAL);
        assert_eq!(last.borrow()["identityIds"], active);
        assert!(rx.try_recv().is_err());
        assert_eq!(last.borrow()["format"], 2);
        vision::check_installed_classifiers(&icons, &db, &work)?;
        validate(&manual, &new, &db)?;
        println!(
            "S{} {} v2: upgrade, inference, reuse, isolation, fallback, deferred repair",
            key.set, db["version"]
        );
        Ok(())
    }

    #[test]
    #[ignore = "uses the official S19 release archive and a local season library"]
    fn install_real_archive() -> Result<()> {
        let work = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(".work");
        let db = Arc::new(data::load(&work.join("sync-test")).context("library")?);
        let first = sample();
        let set = first.set;
        ensure!(first.compatible(&key(&db)?));
        let legacy_seed = serde_json::to_vec(&json!({"packs":[first]}))?;
        let zip = work
            .join("download-v110")
            .join(first.url().rsplit('/').next().unwrap());
        let dir = tempfile::tempdir_in(&work)?;
        let (state, rx) = test_state(dir.path(), db.clone());
        let models = dir.path().join("models");
        let root = models.join("vision-auto");
        fs::create_dir_all(models.join("vision"))?;
        fs::write(models.join("vision/own"), "unchanged")?;
        fs::write(models.join("vision/manifest.json"), b"{}")?;
        fs::write(models.join("vision/onnxruntime.dll"), b"broken legacy file")?;
        assert!(vision::check_models(&models.join("vision"), &db).is_err());
        let run = |release: &Release, allow_file: bool| {
            update_with_seed(
                &state,
                &db,
                &legacy_seed,
                |url| {
                    if url == INDEX_URL {
                        return Ok(Box::new(Cursor::new(serde_json::to_vec(
                            &json!({"packs":[release]}),
                        )?)));
                    }
                    ensure!(allow_file && url == release.url());
                    Ok(Box::new(fs::File::open(&zip)?))
                },
                |_, _, _, _| {},
            )
        };
        assert_eq!(run(&first, true)?, NORMAL);
        assert!(matches!(rx.try_recv(), Ok(Task::Vision)));
        let original = candidates(&models, &db);
        assert_eq!(original.len(), 2);
        validate(&original[0], &first, &db)?;
        assert!(!original[0].join("source").exists());
        assert_eq!(run(&first, false)?, NORMAL);
        assert!(rx.try_recv().is_err());
        let next = Release {
            revision: first.revision + 1,
            tag: "v1.5.0".into(),
            ..first.clone()
        };
        let bad = Release {
            manifest: "1".repeat(64),
            ..next.clone()
        };
        assert!(run(&bad, true).is_err());
        assert_eq!(candidates(&models, &db), original);
        assert_eq!(run(&next, true)?, NORMAL);
        let current = candidates(&models, &db);
        assert_eq!(&current[1..], &original);
        assert_eq!(run(&first, false)?, NORMAL);
        assert_eq!(installed(&root)[0].release, next);
        let mut future = (*db).clone();
        future["set"] = json!(set + 1);
        assert_eq!(candidates(&models, &future), [models.join("vision")]);
        fs::write(current[0].join("names.onnx"), b"damaged")?;
        assert!(run(&next, false).is_err());
        assert_eq!(candidates(&models, &db)[0], original[0]);
        fs::remove_file(current[0].join("names.onnx"))?;
        assert_eq!(candidates(&models, &db), original);
        assert_eq!(run(&next, true)?, NORMAL);
        validate(&candidates(&models, &db)[0], &next, &db)?;
        assert_eq!(fs::read(models.join("vision/own"))?, b"unchanged");
        println!("S{set} verified: install, no-op, corrupt update, upgrade, no downgrade, roster isolation, repair");
        Ok(())
    }
}
