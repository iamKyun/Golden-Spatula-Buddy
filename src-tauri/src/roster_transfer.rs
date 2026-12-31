//! The source is chosen by a native folder picker or explicitly by the installer.
//! A renderer cannot provide paths, registry values or storage keys.
use crate::{app_update, roster_reader, StateRef};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::Mutex,
};
use tauri::{Manager, WebviewWindow};
use windows::{
    core::PCWSTR,
    Win32::Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT},
};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY},
    RegKey,
};

const VALUE: &str = "RosterSource";
const SELECT: &str = "请选择包含 GoldenSpatulaBuddy.exe 的原程序目录";
const LOCAL: &str = "请选择本机磁盘上的原程序目录，不能使用网络路径或链接";
const CHANGED: &str = "赛季资料已变化，请重新导入";
static READING: Mutex<()> = Mutex::new(());

// This value exists only for a one-time import explicitly selected in setup.
// Consume it once even if the source has since moved. A later launch must not
// unexpectedly import another profile from a reused path.
fn take_source(root: &Path) -> Result<Option<PathBuf>> {
    if !app_update::installed(root) {
        return Ok(None);
    }
    let Some(key) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(app_update::KEY, KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY)
        .ok()
    else {
        return Ok(None);
    };
    let Ok(path) = key.get_value::<String, _>(VALUE) else {
        return Ok(None);
    };
    key.delete_value(VALUE)
        .context("无法确认迁移来源，请在设置里手动导入")?;
    Ok(Some(PathBuf::from(path)))
}

fn validate(root: &Path, source: &Path) -> Result<()> {
    let mut parts = source.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        anyhow::bail!(LOCAL)
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        anyhow::bail!(LOCAL)
    };
    ensure!(parts.next() == Some(Component::RootDir), LOCAL);
    let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: drive is a NUL-terminated UTF-16 drive root. Allow only
    // DRIVE_REMOVABLE and DRIVE_FIXED, never a mapped network drive.
    ensure!(
        matches!(unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) }, 2 | 3),
        LOCAL
    );
    let mut path = PathBuf::from(format!("{}:\\", letter as char));
    for part in parts {
        ensure!(matches!(part, Component::Normal(_)), LOCAL);
        path.push(part);
        let meta = fs::symlink_metadata(&path).context(SELECT)?;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            LOCAL
        );
        ensure!(meta.is_dir(), SELECT);
    }
    ensure!(
        path.canonicalize().context(SELECT)? != root.canonicalize().context(SELECT)?,
        "已在使用这个目录，请选择旧版搭子的目录"
    );
    let exe = fs::symlink_metadata(path.join("GoldenSpatulaBuddy.exe")).context(SELECT)?;
    ensure!(
        exe.is_file() && exe.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
        SELECT
    );
    Ok(())
}

fn read(window: WebviewWindow, set: u64, automatic: bool) -> Result<Option<Vec<Value>>> {
    let _guard = READING
        .try_lock()
        .map_err(|_| anyhow::anyhow!("正在读取旧版阵容"))?;
    let state = window.state::<StateRef>();
    let root = state.dir.parent().context(SELECT)?;
    let current = || {
        state
            .lib
            .read()
            .is_ok_and(|db| db["set"].as_u64() == Some(set))
    };
    ensure!(set > 0 && current(), CHANGED);
    let source = if automatic {
        take_source(root)?
    } else {
        rfd::FileDialog::new()
            .set_parent(&window)
            .set_title("导入本赛季自定义阵容 · 选择旧版搭子的程序目录")
            .pick_folder()
    };
    let Some(source) = source else {
        return Ok(None);
    };
    validate(root, &source)?;
    let rows = roster_reader::read_legacy(window.app_handle(), &source, set)?
        .context("原目录未找到可读取的本赛季自定义阵容")?;
    ensure!(current(), CHANGED);
    Ok(Some(rows))
}

#[tauri::command]
pub(crate) async fn read_rosters(
    window: WebviewWindow,
    set: u64,
    automatic: bool,
) -> Result<Option<Vec<Value>>, String> {
    if window.label() != "main" {
        return Err("仅限主窗口操作".into());
    }
    tauri::async_runtime::spawn_blocking(move || read(window, set, automatic))
        .await
        .map_err(|_| "无法读取旧版自定义阵容".to_owned())?
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_separate_local_app_folders_are_accepted() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let folder = temp.path().join("旧版目录");
        fs::create_dir(&folder)?;
        for invalid in [
            r"..\outside",
            r"\\example\share\game",
            r"\\?\C:\game",
            r"C:relative",
        ] {
            assert!(validate(temp.path(), Path::new(invalid)).is_err());
        }
        assert!(validate(temp.path(), &folder).is_err());
        fs::write(folder.join("GoldenSpatulaBuddy.exe"), [])?;
        assert!(validate(&folder, &folder).is_err());
        assert!(validate(temp.path(), &folder.join("..").join("旧版目录")).is_err());
        validate(temp.path(), &folder)
    }
}
