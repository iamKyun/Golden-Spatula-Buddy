//! Background checks, manual downloads and installation. The WebView supplies a verb, never a URL,
//! package name, destination, version, checksum or command line.
mod auto;
mod release;
use crate::{post, StateRef};
use anyhow::{ensure, Context, Result};
pub(crate) use auto::set_automatic;
use release::Release;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::Ordering, Condvar, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_64KEY},
    RegKey,
};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://github.com/iamKyun/Golden-Spatula-Buddy/releases/latest";
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GoldenSpatulaBuddy";
const REMOVE: &str = "Uninstall-GoldenSpatulaBuddy.exe";

fn registration_marker(file: &Path) -> bool {
    // NSIS uses the Windows INI APIs. A fresh ASCII marker and a UTF-16LE
    // file with a BOM both represent the same application section.
    let Ok(mut f) = File::open(file) else {
        return false;
    };
    let mut bytes = Vec::new();
    if f.by_ref().take(4097).read_to_end(&mut bytes).is_err() || bytes.len() > 4096 {
        return false;
    }
    let text = if let Some(wide) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let (pairs, trailing) = wide.as_chunks::<2>();
        if !trailing.is_empty() {
            return false;
        }
        String::from_utf16(
            &pairs
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect::<Vec<_>>(),
        )
        .ok()
    } else {
        String::from_utf8(bytes).ok()
    };
    let Some(text) = text else { return false };
    let mut active = false;
    let mut found = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            active = line.eq_ignore_ascii_case("[cc.yike.jcchelper]");
        }
        if active {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("state") {
                    if found || value.trim() != "installed" {
                        return false;
                    }
                    found = true;
                }
            }
        }
    }
    found
}

fn installed(root: &Path) -> bool {
    fn registered(root: &Path) -> Option<bool> {
        let app = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(KEY, KEY_READ | KEY_WOW64_64KEY)
            .ok()?;
        let path: String = app.get_value("InstallLocation").ok()?;
        let uninstaller: String = app.get_value("UninstallString").ok()?;
        let title: String = app.get_value("DisplayName").ok()?;
        Some(
            title == "金铲铲搭子"
                && uninstaller == format!(r#""{}\{}""#, path, REMOVE)
                && root.canonicalize().ok()? == Path::new(&path).canonicalize().ok()?
                && root.join(REMOVE).is_file()
                && registration_marker(&root.join(".GoldenSpatulaBuddy.ini")),
        )
    }
    registered(root) == Some(true)
}

#[derive(Clone, Debug)]
struct Ready {
    file: PathBuf,
    size: u64,
    hash: String,
}

impl Ready {
    fn matches(&self, release: &Release) -> bool {
        release.newer
            && release.asset.as_ref().is_some_and(|asset| {
                self.file.file_name().and_then(|n| n.to_str()) == Some(&asset.name)
                    && self.size == asset.size
                    && asset.digest.as_ref() == Some(&self.hash)
            })
    }
    // Keep a handle denying writes and deletion until CreateProcess succeeds.
    fn verify(&self) -> Result<File> {
        let mut f = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&self.file)
            .context("更新包已移动或正在写入，请重新检查更新")?;
        let meta = f.metadata().context("无法读取更新包信息")?;
        ensure!(
            meta.is_file() && meta.len() == self.size && meta.file_attributes() & 0x400 == 0,
            "更新包大小或位置已变化，请重新下载"
        );
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            let n = f.read(&mut buf).context("无法读取更新包")?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        let hash = release::hex(&h.finalize());
        ensure!(hash == self.hash, "更新包校验失败，未运行安装程序");
        Ok(f)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    #[default]
    Idle,
    Checking,
    Latest,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

#[derive(Default)]
struct State {
    phase: Phase,
    installed: bool,
    remote: Option<Release>,
    ready: Option<Ready>,
    received: u64,
    message: String,
    checked_at: u64,
    automatic: auto::Schedule,
}
impl State {
    fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking | Phase::Downloading | Phase::Installing
        )
    }
    fn snapshot(&self, playing: bool) -> Value {
        let r = self.remote.as_ref();
        let asset = r.and_then(|r| r.asset.as_ref());
        json!({"phase":self.phase,"current":CURRENT,"installed":self.installed,
            "version":r.map_or("",|r|r.version.as_str()),"notes":r.map_or("",|r|r.notes.as_str()),
            "name":asset.map_or("",|a|a.name.as_str()),"size":asset.map_or(0,|a|a.size),
            "checkedAt":self.checked_at,"automaticChecking":self.automatic.checking(),
            "received":self.received,"message":self.message,"playing":playing})
    }
    fn checked(&mut self, release: Release) {
        self.checked_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.automatic.success();
        self.message.clear();
        self.received = 0;
        self.phase = if release.newer {
            Phase::Available
        } else {
            Phase::Latest
        };
        if release.newer && release.asset.is_none() {
            self.message = "新版还没有适用的更新包或校验文件，请查看发布页".into();
        }
        self.remote = Some(release);
    }
    fn failed(&mut self, message: String) {
        if self.phase == Phase::Checking {
            self.automatic.retry();
        }
        self.phase = Phase::Error;
        self.message = message;
        self.ready = None;
    }
    fn start(&mut self, kind: &str, playing: bool) -> Result<Job> {
        ensure!(!self.busy(), "更新任务正在进行");
        let job = match kind {
            "checkAppUpdate" => {
                self.phase = Phase::Checking;
                self.remote = None;
                self.received = 0;
                if self.automatic.adopt() {
                    Job::Adopt
                } else {
                    Job::Check(self.installed, self.ready.take())
                }
            }
            "downloadAppUpdate" => {
                ensure!(self.phase == Phase::Available, "请先检查应用更新");
                let r = self
                    .remote
                    .as_ref()
                    .filter(|r| r.newer && r.asset.is_some())
                    .context("没有适用的更新包")?;
                self.phase = Phase::Downloading;
                self.received = 0;
                Job::Download(r.clone())
            }
            "installAppUpdate" => {
                ensure!(!playing, "对局结束后再安装更新");
                ensure!(
                    self.installed && self.phase == Phase::Ready,
                    "请先下载安装版更新"
                );
                let ready = self.ready.clone().context("未找到安装包")?;
                self.phase = Phase::Installing;
                Job::Install(ready)
            }
            _ => anyhow::bail!("未知更新请求"),
        };
        self.automatic.cancel();
        self.message.clear();
        Ok(job)
    }
}

enum Job {
    Adopt,
    Check(bool, Option<Ready>),
    Download(Release),
    Install(Ready),
}

pub(crate) struct Updates {
    state: Mutex<State>,
    wake: Condvar,
}

impl Updates {
    pub fn new(root: &Path) -> Self {
        Self {
            state: Mutex::new(State {
                installed: installed(root),
                ..State::default()
            }),
            wake: Condvar::new(),
        }
    }
    fn publish(&self, app: &AppHandle, state: &State) {
        post(app, "appUpdate", state.snapshot(playing(app)));
        self.wake.notify_one();
    }
}

fn playing(app: &AppHandle) -> bool {
    app.state::<StateRef>().playing.load(Ordering::SeqCst)
}
fn change(app: &AppHandle, f: impl FnOnce(&mut State)) {
    let updates = app.state::<Updates>();
    let mut state = updates.state.lock().unwrap();
    f(&mut state);
    updates.publish(app, &state);
}
pub fn notify(app: &AppHandle) {
    change(app, |s| {
        if playing(app) {
            s.automatic.cancel();
        }
    });
}

fn run(app: &AppHandle, job: Job) -> Result<()> {
    match job {
        Job::Adopt => return Ok(()),
        Job::Check(setup, previous) => {
            let release = release::check(CURRENT, setup)?;
            let reusable =
                previous.filter(|ready| ready.matches(&release) && ready.verify().is_ok());
            change(app, |s| {
                s.checked(release);
                if let Some(ready) = reusable {
                    s.received = ready.size;
                    s.ready = Some(ready);
                    s.phase = Phase::Ready;
                }
            });
        }
        Job::Download(release) => {
            let asset = release.asset.as_ref().context("缺少更新附件")?;
            let downloads = app.path().download_dir().context("未找到系统下载目录")?;
            let group = downloads.join("金铲铲搭子");
            fs::create_dir_all(&group).context("无法写入系统下载目录")?;
            // Each successful update has its own folder. A pre-existing file
            // with the same name is never silently replaced or reused.
            let folder = tempfile::Builder::new()
                .prefix(&format!("v{}-", release.version))
                .tempdir_in(&group)
                .context("无法创建下载文件夹")?;
            let file = folder.path().join(&asset.name);
            // Progress events carry the complete release notes. Keep the
            // first and final updates but cap intermediate UI traffic.
            let mut last = None;
            let hash = release::download(&release, &file, |n| {
                if n == asset.size
                    || last.is_none_or(|at: Instant| at.elapsed() >= Duration::from_millis(200))
                {
                    last = Some(Instant::now());
                    change(app, |s| s.received = n);
                }
            })?;
            let _ = folder.keep();
            let ready = Ready {
                file,
                size: asset.size,
                hash,
            };
            change(app, |s| {
                s.ready = Some(ready);
                s.phase = Phase::Ready
            });
        }
        Job::Install(ready) => {
            let state = app.state::<StateRef>();
            let root = state.dir.parent().context("安装目录不存在")?;
            ensure!(installed(root), "安装位置已改变，请手动打开发布页检查");
            let _guard = ready.verify()?;
            if playing(app) {
                change(app, |s| s.phase = Phase::Ready);
                return Ok(());
            }
            if Command::new(&ready.file).current_dir(root).spawn().is_err() {
                change(app, |s| {
                    s.phase = Phase::Ready;
                    s.message = "未能启动安装向导，请重试或打开下载目录。".into();
                });
                return Ok(());
            }
            app.exit(0);
        }
    }
    Ok(())
}

pub fn dispatch(app: &AppHandle, kind: &str) -> Result<()> {
    if kind == "appUpdateState" {
        notify(app);
        return Ok(());
    }
    // The UI regression suite can only observe local state. Even a failed
    // mock must never execute, browse or download anything on this machine.
    ensure!(!cfg!(feature = "smoke"), "桌面测试禁用外部更新操作");
    if kind == "openAppRelease" {
        Command::new("explorer.exe")
            .arg(LATEST)
            .spawn()
            .context("无法打开 GitHub 发布页")?;
        return Ok(());
    }
    let updates = app.state::<Updates>();
    let mut state = updates.state.lock().unwrap();
    if kind == "showAppUpdate" {
        let ready = state
            .ready
            .as_ref()
            .filter(|_| state.phase == Phase::Ready)
            .context("请先下载更新")?;
        let folder = ready
            .file
            .parent()
            .filter(|p| p.is_dir())
            .context("下载文件夹已移动")?;
        Command::new("explorer.exe")
            .arg(folder)
            .spawn()
            .context("无法打开下载文件夹")?;
        return Ok(());
    }
    let job = state.start(kind, playing(app))?;
    updates.publish(app, &state);
    drop(state);
    if matches!(job, Job::Adopt) {
        return Ok(());
    }
    let client = app.clone();
    let failed = |app: &AppHandle, message: String| change(app, |s| s.failed(message));
    if thread::Builder::new()
        .name("app-update".into())
        .spawn(move || {
            crate::low_priority();
            if let Err(e) = run(&client, job) {
                failed(&client, e.to_string());
            }
        })
        .is_err()
    {
        failed(app, "无法启动应用更新任务".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn package(path: PathBuf) -> Ready {
        Ready {
            file: path,
            size: 3,
            hash: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        }
    }

    #[test]
    fn only_live_nsis_installations_have_a_valid_marker() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(".GoldenSpatulaBuddy.ini");
        let ini = "[cc.yike.jcchelper]\r\nState=installed\r\n";
        assert!(!registration_marker(&file));
        fs::write(&file, ini)?;
        assert!(registration_marker(&file));
        fs::write(
            &file,
            format!("\u{feff}{ini}")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )?;
        assert!(registration_marker(&file));
        let mut truncated = fs::read(&file)?;
        truncated.pop();
        fs::write(&file, truncated)?;
        assert!(!registration_marker(&file));
        for invalid in [
            "[other]\nState=installed",
            "[cc.yike.jcchelper]\nState=preserved",
            "[cc.yike.jcchelper]\n[other]\nState=installed",
            "[cc.yike.jcchelper]\nState=installed\nState=preserved",
        ] {
            fs::write(&file, invalid)?;
            assert!(!registration_marker(&file));
        }
        Ok(())
    }

    #[test]
    fn verified_installation_rechecks_content_and_holds_the_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("test.exe");
        let ready = package(file.clone());
        assert!(!installed(dir.path()));
        assert!(ready.verify().is_err());
        fs::write(&file, b"abc")?;
        let guard = ready.verify()?;
        assert!(fs::write(&file, b"def").is_err());
        drop(guard);
        fs::write(&file, b"def")?;
        assert!(ready.verify().is_err());
        fs::write(&file, b"abcd")?;
        assert!(ready.verify().is_err());
        Ok(())
    }

    #[test]
    fn idle_is_local_and_unavailable_packages_only_offer_release_notes() -> Result<()> {
        let mut state = State::default();
        assert_eq!(state.snapshot(false)["phase"], "idle");
        assert!(state.start("downloadAppUpdate", false).is_err());
        assert!(matches!(
            state.start("checkAppUpdate", true)?,
            Job::Check(false, None)
        ));
        assert!(state.start("checkAppUpdate", true).is_err());
        state.checked(Release {
            version: "9.9.9".into(),
            notes: "已发布，等待上传".into(),
            asset: None,
            newer: true,
        });
        let result = state.snapshot(false);
        assert_eq!(result["phase"], "available");
        assert_eq!(result["name"], "");
        assert_eq!(result["notes"], "已发布，等待上传");
        assert!(state.start("downloadAppUpdate", false).is_err());
        assert!(state.start("installAppUpdate", false).is_err());
        state.start("checkAppUpdate", false)?;
        state.checked(Release {
            version: "1.0.0".into(),
            notes: String::new(),
            asset: None,
            newer: false,
        });
        assert_eq!(state.snapshot(false)["phase"], "latest");
        Ok(())
    }

    #[test]
    fn a_portable_copy_or_live_match_cannot_start_setup() -> Result<()> {
        let mut state = State {
            phase: Phase::Ready,
            ready: Some(package(PathBuf::from("private-path"))),
            ..State::default()
        };
        assert!(state.start("installAppUpdate", false).is_err());
        state.installed = true;
        assert!(state.start("installAppUpdate", true).is_err());
        assert_eq!(state.phase, Phase::Ready);
        assert!(!state.snapshot(true).to_string().contains("private-path"));
        assert!(matches!(
            state.start("installAppUpdate", false)?,
            Job::Install(_)
        ));
        assert!(state.start("installAppUpdate", false).is_err());
        assert!(state.start("checkAppUpdate", false).is_err());
        Ok(())
    }
}
