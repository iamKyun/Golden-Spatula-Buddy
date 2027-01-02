//! Background checks, manual downloads and installation. The WebView supplies a verb, never a URL,
//! package name, destination, version, checksum or command line.
mod auto;
mod backoff;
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
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::Ordering, Condvar, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{CreateEventW, ResetEvent, WaitForMultipleObjects},
    },
};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_64KEY},
    RegKey,
};

const CURRENT: &str = env!("BUDDY_APP_VERSION");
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

fn registered_root(root: &Path) -> Option<PathBuf> {
    let app = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(KEY, KEY_READ | KEY_WOW64_64KEY)
        .ok()?;
    let path: String = app.get_value("InstallLocation").ok()?;
    let uninstaller: String = app.get_value("UninstallString").ok()?;
    let title: String = app.get_value("DisplayName").ok()?;
    (title == "金铲铲搭子"
        && Path::new(&path).is_absolute()
        && uninstaller == format!(r#""{}\{}""#, path, REMOVE)
        && root.canonicalize().ok()? == Path::new(&path).canonicalize().ok()?
        && root.join(REMOVE).is_file()
        && registration_marker(&root.join(".GoldenSpatulaBuddy.ini")))
    .then(|| PathBuf::from(path))
}

fn installed(root: &Path) -> bool {
    registered_root(root).is_some()
}

fn installer_command(setup: &Path, root: &Path, pid: u32) -> Command {
    let mut cmd = Command::new(setup);
    // No shell, /D= override or WebView-supplied argument. NSIS independently
    // checks this registration against the process it actually opens.
    cmd.current_dir(root)
        .args(["/S", "/BUDDYUPDATE"])
        .env("BUDDY_UPDATE_ROOT", root)
        .env("BUDDY_UPDATE_PID", pid.to_string());
    cmd
}

fn acceptance_event(name: &str) -> Result<OwnedHandle> {
    let name = HSTRING::from(name);
    // The process-local owner keeps the event alive only while awaiting setup.
    let (event, exists) = unsafe {
        let handle = CreateEventW(None, true, false, &name).context("无法准备更新交接")?;
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        (OwnedHandle::from_raw_handle(handle.0), exists)
    };
    ensure!(!exists, "更新交接正在进行，请稍后重试");
    Ok(event)
}

fn handoff_error(code: Option<i32>) -> &'static str {
    match code {
        Some(1 | 2) => "请检查 Windows 版本及 WebView2 运行时，再重试更新。",
        Some(3) => "更新文件被占用，请关闭相关程序后重试。",
        Some(4 | 5) => "安装位置或登记信息不符，请打开下载目录手动检查。",
        Some(7) => "无法准备更新文件，请检查剩余磁盘空间和安装目录权限。",
        Some(9) => "已有较新版本或无法核对版本，请重新检查更新。",
        _ => "安装程序未接管更新，请重试或打开下载目录手动检查。",
    }
}

fn handoff(setup: &Path, root: &Path, playing: impl FnOnce() -> bool) -> Result<()> {
    let pid = std::process::id();
    let accepted = acceptance_event(&format!(r"Local\GoldenSpatulaBuddy.Update.{pid}"))?;
    let mut child = installer_command(setup, root, pid)
        .spawn()
        .context("未能启动更新，请重试或打开下载目录。")?;
    // A successful CreateProcess alone is not an acknowledgement. Keep the
    // app running on early failure, including an unexpected zero exit code.
    let handles = [
        HANDLE(child.as_raw_handle()),
        HANDLE(accepted.as_raw_handle()),
    ];
    let result = unsafe { WaitForMultipleObjects(&handles, false, 90_000) };
    if result == WAIT_OBJECT_0 {
        anyhow::bail!(handoff_error(
            child.try_wait().ok().flatten().and_then(|s| s.code())
        ));
    }
    ensure!(result != WAIT_TIMEOUT, "等待安装程序超时，请稍后重试。");
    ensure!(
        result.0 == WAIT_OBJECT_0.0 + 1,
        "无法确认更新交接，请重试。"
    );
    // Setup can take several seconds to unpack. A match may have started
    // since the initial confirmation. Retract the signal before staying open.
    if playing() {
        unsafe { ResetEvent(handles[1]) }.context("无法取消交接，请保持应用运行")?;
        anyhow::bail!("对局已开始，本次更新已取消。对局结束后可重试。");
    }
    Ok(())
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
    // Deny writes and deletion through verification and the setup handshake.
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
        let retry_at = self
            .automatic
            .blocked()
            .and_then(|left| SystemTime::now().checked_add(left))
            .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
            .map(|t| t.as_millis() as u64);
        json!({"retryAt":retry_at,"phase":self.phase,"current":CURRENT,"installed":self.installed,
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
        self.ready = None;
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
    fn failed(&mut self, error: anyhow::Error) {
        if self.phase == Phase::Checking {
            self.automatic.retry(&error);
            // A temporary limit says nothing about a package we already
            // verified. Installation still rechecks the file and game state.
            if self.automatic.blocked().is_some() && self.ready.is_some() && self.remote.is_some() {
                self.phase = Phase::Ready;
                return;
            }
            self.remote = None;
        }
        self.phase = Phase::Error;
        self.message = error.to_string();
        self.ready = None;
    }
    fn start(&mut self, kind: &str, playing: bool) -> Result<Job> {
        ensure!(!self.busy(), "更新任务正在进行");
        let job = match kind {
            "checkAppUpdate" => {
                ensure!(
                    self.automatic.blocked().is_none(),
                    "GitHub 暂时限制检查更新，请稍后重试"
                );
                self.phase = Phase::Checking;
                if self.ready.is_none() {
                    self.remote = None;
                    self.received = 0;
                }
                if self.automatic.adopt() {
                    Job::Adopt
                } else {
                    Job::Check(self.installed, self.ready.clone())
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
            let _guard = ready.verify()?;
            let registered =
                registered_root(root).context("安装位置已改变，请手动打开发布页检查")?;
            if playing(app) {
                change(app, |s| s.phase = Phase::Ready);
                return Ok(());
            }
            if let Err(error) = handoff(&ready.file, &registered, || playing(app)) {
                change(app, |s| {
                    s.phase = Phase::Ready;
                    s.message = error.to_string();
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
    let failed = |app: &AppHandle, error| change(app, |s| s.failed(error));
    if thread::Builder::new()
        .name("app-update".into())
        .spawn(move || {
            crate::low_priority();
            if let Err(e) = run(&client, job) {
                failed(&client, e);
            }
        })
        .is_err()
    {
        failed(app, anyhow::anyhow!("无法启动应用更新任务"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_command_keeps_paths_out_of_switches() {
        let directory = Path::new(r"D:\游戏 & 应用\搭子 (测试) %TEMP%");
        let package = Path::new(r"D:\下载 文件夹\GoldenSpatulaBuddy-v1.4.0-Windows-x64-Setup.exe");
        let command = installer_command(package, directory, 12345);
        assert_eq!(command.get_program(), package.as_os_str());
        assert_eq!(command.get_current_dir(), Some(directory));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["/S", "/BUDDYUPDATE"]
        );
        let env = command
            .get_envs()
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(env.len(), 2);
        assert_eq!(
            env[std::ffi::OsStr::new("BUDDY_UPDATE_ROOT")],
            Some(directory.as_os_str())
        );
        assert_eq!(
            env[std::ffi::OsStr::new("BUDDY_UPDATE_PID")],
            Some(std::ffi::OsStr::new("12345"))
        );
    }

    #[test]
    fn installer_command_needs_a_fresh_acknowledgement() -> Result<()> {
        let name = format!(
            r"Local\GoldenSpatulaBuddy.Test.Update.{}",
            std::process::id()
        );
        let event = acceptance_event(&name)?;
        assert!(acceptance_event(&name).is_err());
        drop(event);
        drop(acceptance_event(&name)?);
        assert!(handoff_error(Some(9)).contains("版本"));
        assert!(handoff_error(Some(5)).contains("登记"));
        assert!(handoff_error(Some(0)).contains("未接管"));
        Ok(())
    }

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
        assert_eq!(state.snapshot(false)["current"], env!("BUDDY_APP_VERSION"));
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
