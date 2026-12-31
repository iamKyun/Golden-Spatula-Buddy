//! A closed WebView2 database can be opened from just its LevelDB files.
//! Never copy browser settings, cookies, other stores, or the user's profile.
use anyhow::{anyhow, ensure, Result};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    },
};

const DB: &str = "EBWebView/Default/Local Storage/leveldb";
const LIMIT: u64 = 64 * 1024 * 1024;
const INVALID: &str = "旧版阵容存储不完整或已损坏，未导入";
const UNSTABLE: &str = "旧版阵容存储正被使用或已变化，请关闭旧版搭子后重试";
const LINK: &str = "旧版阵容存储包含链接，请选择原始本地程序目录";
const LARGE: &str = "旧版阵容存储超过读取上限，未导入";

// Keep directory handles open without delete sharing for the full copy.
// OPEN_REPARSE_POINT prevents following a link in the last component.
fn source(root: &Path) -> Result<Option<(PathBuf, Vec<File>)>> {
    let mut path = root.to_path_buf();
    let mut parents = Vec::new();
    for part in ["", "webview"].into_iter().chain(DB.split('/')) {
        if !part.is_empty() {
            path.push(part);
        }
        let dir = match OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&path)
        {
            Ok(dir) => dir,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !part.is_empty() => return Ok(None),
            Err(_) => return Err(anyhow!(UNSTABLE)),
        };
        let meta = dir.metadata().map_err(|_| anyhow!(UNSTABLE))?;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            LINK
        );
        ensure!(meta.is_dir(), INVALID);
        parents.push(dir);
    }
    Ok(Some((path, parents)))
}

fn regular(file: &File) -> Result<()> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: this live File owns the handle for the duration of the call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(|_| anyhow!(UNSTABLE))?;
    ensure!(
        info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 && info.nNumberOfLinks == 1,
        LINK
    );
    Ok(())
}

fn open(path: &Path, share: u32) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(share)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
}

fn numbered(s: &str) -> bool {
    (6..=20).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
}

fn data_file(s: &str) -> bool {
    s.rsplit_once('.')
        .is_some_and(|(stem, ext)| numbered(stem) && matches!(ext, "log" | "ldb" | "sst"))
}

// Record timestamps as well as sizes. Re-scan before releasing the handles
// so a concurrent rotation cannot splice two different snapshots together.
fn files(path: &Path, manifest: &str) -> Result<BTreeMap<String, (u64, u64)>> {
    let mut found = BTreeMap::new();
    let mut bytes = 0;
    for (index, entry) in fs::read_dir(path)
        .map_err(|_| anyhow!(UNSTABLE))?
        .enumerate()
    {
        ensure!(index < 512, LARGE);
        let entry = entry.map_err(|_| anyhow!(UNSTABLE))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name != manifest && !data_file(name) {
            continue;
        }
        let meta = entry.metadata().map_err(|_| anyhow!(UNSTABLE))?;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            LINK
        );
        ensure!(meta.is_file(), INVALID);
        ensure!(meta.len() <= LIMIT - bytes, LARGE);
        bytes += meta.len();
        found.insert(name.to_owned(), (meta.len(), meta.last_write_time()));
    }
    ensure!(
        found.len() > 1 && found.get(manifest).is_some_and(|(size, _)| *size > 0),
        INVALID
    );
    Ok(found)
}

pub(super) fn copy(root: &Path, temp: &Path) -> Result<bool> {
    let Some((path, _parents)) = source(root)? else {
        return Ok(false);
    };
    // Do not create a LOCK in the source. A live LevelDB writer already has
    // it open. Missing LOCK is allowed on a previously copied database.
    let _lock = match open(&path.join("LOCK"), 0) {
        Ok(lock) => {
            regular(&lock)?;
            Some(lock)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => return Err(anyhow!(UNSTABLE)),
    };
    let mut current =
        open(&path.join("CURRENT"), FILE_SHARE_READ.0).map_err(|_| anyhow!(INVALID))?;
    regular(&current)?;
    let mut pointer = String::new();
    current
        .by_ref()
        .take(65)
        .read_to_string(&mut pointer)
        .map_err(|_| anyhow!(INVALID))?;
    let manifest = pointer.strip_suffix('\n').ok_or_else(|| anyhow!(INVALID))?;
    ensure!(
        manifest.strip_prefix("MANIFEST-").is_some_and(numbered),
        INVALID
    );
    let entries = files(&path, manifest)?;
    let output = temp.join(DB);
    fs::create_dir_all(&output).map_err(|_| anyhow!("无法创建阵容读取临时目录"))?;
    let mut held = Vec::new();
    for (name, &(size, modified)) in &entries {
        let mut file = open(&path.join(name), FILE_SHARE_READ.0).map_err(|_| anyhow!(UNSTABLE))?;
        regular(&file)?;
        let meta = file.metadata().map_err(|_| anyhow!(UNSTABLE))?;
        ensure!(
            (meta.len(), meta.last_write_time()) == (size, modified),
            UNSTABLE
        );
        let mut out =
            File::create_new(output.join(name)).map_err(|_| anyhow!("无法创建阵容临时副本"))?;
        let copied = io::copy(&mut file.by_ref().take(size), &mut out)
            .map_err(|_| anyhow!("无法复制旧版阵容存储"))?;
        ensure!(copied == size, UNSTABLE);
        held.push(file);
    }
    ensure!(entries == files(&path, manifest)?, UNSTABLE);
    fs::write(output.join("CURRENT"), pointer).map_err(|_| anyhow!("无法写入阵容临时副本"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &Path) -> Result<PathBuf> {
        let db = root.join("webview").join(DB);
        fs::create_dir_all(&db)?;
        fs::write(db.join("CURRENT"), "MANIFEST-000002\n")?;
        fs::write(db.join("MANIFEST-000002"), b"synthetic")?;
        fs::write(db.join("000003.log"), b"synthetic")?;
        fs::write(db.join("LOCK"), b"")?;
        Ok(db)
    }

    #[test]
    fn only_uses_the_current_manifest_and_database_files() -> Result<()> {
        let source = tempfile::tempdir()?;
        let target = tempfile::tempdir()?;
        assert!(!copy(source.path(), target.path())?);
        let db = fixture(source.path())?;
        for name in [
            "README",
            "LOG",
            "MANIFEST-000001",
            "other.log",
            "000004.ldb",
            "000005.sst",
        ] {
            fs::write(db.join(name), b"synthetic")?;
        }
        assert!(copy(source.path(), target.path())?);
        let out = target.path().join(DB);
        assert_eq!(fs::read_dir(&out)?.count(), 5);
        for name in [
            "CURRENT",
            "MANIFEST-000002",
            "000003.log",
            "000004.ldb",
            "000005.sst",
        ] {
            assert_eq!(fs::read(out.join(name))?, fs::read(db.join(name))?);
        }
        Ok(())
    }

    #[test]
    fn rejects_active_databases_unsafe_pointers_and_links() -> Result<()> {
        let source = tempfile::tempdir()?;
        let target = tempfile::tempdir()?;
        let db = fixture(source.path())?;
        let busy = File::open(db.join("LOCK"))?;
        assert!(copy(source.path(), target.path()).is_err());
        drop(busy);
        for pointer in [
            "MANIFEST-../000002\n",
            "MANIFEST-000001\n",
            "MANIFEST-000002\nextra",
        ] {
            fs::write(db.join("CURRENT"), pointer)?;
            assert!(copy(source.path(), target.path()).is_err());
        }
        fs::write(db.join("CURRENT"), "MANIFEST-000002\n")?;
        fs::hard_link(db.join("000003.log"), source.path().join("other"))?;
        assert!(copy(source.path(), target.path()).is_err());
        Ok(())
    }
}
