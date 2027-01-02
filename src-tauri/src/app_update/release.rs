//! Public stable releases only. The caller chooses the distribution, never a URL.
mod index;
mod routes;
pub(super) use index::Unavailable;
use routes::active;
pub(super) use routes::LocalFailure;
pub(super) use routes::Source;

use crate::download::{Meter, Progress};
use anyhow::{anyhow, bail, ensure, Context, Result};
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    header::{ACCEPT, LOCATION},
    redirect::Policy,
    StatusCode, Url,
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};

const LATEST: &str = "https://api.github.com/repos/iamKyun/Golden-Spatula-Buddy/releases/latest";
const RELEASES: &str = "https://github.com/iamKyun/Golden-Spatula-Buddy/releases";
// GitHub's signed asset URLs include the numeric repository ID.
const CDN_PATH: &str = "/github-production-release-asset/1512245356/";
const MAX_METADATA: u64 = 512 * 1024;
const MAX_NOTES: usize = 16 * 1024;
const TRUNCATED: &str = "\n\n（内容较长，完整说明请查看发布页）";
const MAX_PACKAGE: u64 = 128 * 1024 * 1024;
const MAX_CHECKSUM: u64 = 1024;
const SHORT_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Debug)]
pub(super) struct Release {
    pub(super) version: String,
    pub(super) notes: String,
    pub(super) newer: bool,
    pub(super) asset: Option<Asset>,
    pub(super) from_index: bool,
    pub(super) retry_after: Option<Duration>,
}

#[derive(Clone, Debug)]
pub(super) struct Asset {
    pub(super) name: String,
    pub(super) size: u64,
    pub(super) digest: Option<String>,
    checksum_size: u64,
    checksum_digest: Option<String>,
}

impl Asset {
    fn can_relay(&self) -> bool {
        self.digest.is_some() && self.checksum_digest.is_some()
    }

    // A cached index can add absent digests but never change an API pin.
    pub(super) fn completed_by(&self, other: &Asset) -> bool {
        !self.can_relay()
            && other.can_relay()
            && self.name == other.name
            && self.size == other.size
            && self.checksum_size == other.checksum_size
            && (self.digest.is_none() || self.digest == other.digest)
            && (self.checksum_digest.is_none() || self.checksum_digest == other.checksum_digest)
    }
}

#[derive(Deserialize)]
struct Metadata {
    draft: bool,
    prerelease: bool,
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Option<Vec<Value>>,
    #[serde(flatten)]
    extra: std::collections::BTreeMap<String, serde::de::IgnoredAny>,
}

pub(super) fn version_number(s: &str) -> Result<[u32; 3]> {
    let mut parts = s.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next().context("版本号不完整")?;
        ensure!(
            (1..=6).contains(&part.len())
                && part.bytes().all(|c| c.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0')),
            "版本号格式不正确"
        );
        *number = part.parse()?;
    }
    ensure!(parts.next().is_none(), "版本号格式不正确");
    Ok(numbers)
}

fn name(version: &str, installed: bool) -> String {
    let suffix = if installed { "-Setup.exe" } else { ".zip" };
    format!("GoldenSpatulaBuddy-v{version}-Windows-x64{suffix}")
}

fn url(version: &str, name: &str) -> String {
    format!("{RELEASES}/download/v{version}/{name}")
}

fn hash(text: &str) -> Result<String> {
    ensure!(
        text.len() == 64 && text.bytes().all(|c| c.is_ascii_hexdigit()),
        "SHA-256 格式不正确"
    );
    Ok(text.to_ascii_lowercase())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut digest = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

fn attachment(
    rows: &[Value],
    version: &str,
    expected: &str,
    limit: u64,
) -> Result<(u64, Option<String>)> {
    let mut matches = rows.iter().filter(|row| row["name"] == expected);
    let row = matches
        .next()
        .with_context(|| format!("发布页缺少 {expected}"))?;
    ensure!(
        matches.next().is_none()
            && row["state"] == "uploaded"
            && row["browser_download_url"] == url(version, expected),
        "发布附件的名称、状态或下载地址异常"
    );
    let size = row["size"]
        .as_u64()
        .filter(|n| (1..=limit).contains(n))
        .context("发布附件大小异常")?;
    let digest = match &row["digest"] {
        Value::Null => None,
        Value::String(value) => Some(hash(
            value
                .strip_prefix("sha256:")
                .context("不支持的附件校验方式")?,
        )?),
        _ => bail!("发布附件校验信息异常"),
    };
    Ok((size, digest))
}

fn select(bytes: &[u8], current: &str, installed: bool) -> Result<Release> {
    parse_release(bytes, current, installed, false)
}

fn parse_release(
    bytes: &[u8],
    current: &str,
    installed: bool,
    from_index: bool,
) -> Result<Release> {
    ensure!(bytes.len() as u64 <= MAX_METADATA, "版本信息过大");
    let data: Metadata = serde_json::from_slice(bytes).context("无法读取 GitHub 版本信息")?;
    let version = data.tag_name.strip_prefix('v').context("版本标签无效")?;
    ensure!(
        !data.draft && !data.prerelease && data.html_url == format!("{RELEASES}/tag/v{version}"),
        "未找到本项目的正式版本"
    );
    // Only the local build may carry a preview suffix. Its matching stable
    // release is an upgrade, but a release with a lower number never is.
    let published = version_number(version)?;
    if from_index {
        index::validate(&data, version)?;
    }
    let newer = match current.split_once('-') {
        Some((base, "alpha" | "beta")) => published >= version_number(base)?,
        _ => published > version_number(current)?,
    };
    let rows = data.assets.unwrap_or_default();
    let name = name(version, installed);
    let sidecar = format!("{name}.sha256");
    let asset = if newer
        && rows.iter().any(|r| r["name"] == name)
        && rows.iter().any(|r| r["name"] == sidecar)
    {
        let (size, digest) = attachment(&rows, version, &name, MAX_PACKAGE)?;
        let (checksum_size, checksum_digest) = attachment(&rows, version, &sidecar, MAX_CHECKSUM)?;
        Some(Asset {
            name,
            size,
            digest,
            checksum_size,
            checksum_digest,
        })
    } else {
        None
    };
    let body = data.body.unwrap_or_default();
    let mut chars = body.trim().chars().filter(|c| {
        matches!(*c, '\n' | '\t')
            || (!c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    });
    let mut notes: String = chars.by_ref().take(MAX_NOTES).collect();
    if chars.next().is_some() {
        notes.push_str(TRUNCATED);
    }
    Ok(Release {
        version: version.to_owned(),
        notes,
        newer,
        asset,
        from_index,
        retry_after: None,
    })
}

fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .referer(false)
        .no_gzip()
        .user_agent("Golden-Spatula-Buddy")
        .connect_timeout(Duration::from_secs(8))
        .timeout(SHORT_TIMEOUT)
        .build()
        .map_err(|_| anyhow!("无法初始化 GitHub 连接"))
}

// Do not return or log reqwest errors containing signed URLs, proxy details or paths.
fn send(request: RequestBuilder) -> Result<Response> {
    request.send().map_err(|error| {
        if error.is_timeout() {
            anyhow!("连接 GitHub 超时，请稍后重试")
        } else {
            anyhow!("无法连接 GitHub，请检查网络后重试")
        }
    })
}

fn ok(response: Response) -> Result<Response> {
    match response.status() {
        StatusCode::OK => Ok(response),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            bail!("GitHub 暂时限制了请求，请稍后重试")
        }
        StatusCode::NOT_FOUND => bail!("GitHub 未找到正式版本或对应的更新包"),
        status => bail!("GitHub 请求失败（HTTP {}）", status.as_u16()),
    }
}

fn read_capped(response: Response, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| anyhow!("读取下载响应失败"))?;
    Ok(bytes)
}

fn bounded(response: Response, limit: u64) -> Result<Vec<u8>> {
    let bytes = read_capped(response, limit)?;
    ensure!(bytes.len() as u64 <= limit, "下载响应过大");
    Ok(bytes)
}

pub(super) fn check(current: &str, installed: bool) -> Result<Release> {
    check_if(current, installed, || true)
}

pub(super) fn check_if(
    current: &str,
    installed: bool,
    still_wanted: impl FnOnce() -> bool,
) -> Result<Release> {
    let client = client()?;
    let request = client
        .get(LATEST)
        .timeout(SHORT_TIMEOUT)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2026-03-10");
    let primary = send(request).and_then(read_api);
    index::resolve(primary, current, installed, || {
        ensure!(still_wanted(), "本次检查已取消");
        index::fetch(&client)
    })
}

fn read_api(response: Response) -> Result<Vec<u8>> {
    if matches!(
        response.status(),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
    ) {
        if let Some(wait) =
            super::backoff::Limited::parse(response.headers(), std::time::SystemTime::now())
        {
            return Err(wait.into());
        }
    }
    // Keep an oversized 200 response distinct from transport failures. The
    // extra byte goes to parse_release, where it fails without a fallback.
    read_capped(ok(response)?, MAX_METADATA)
}

fn signed_url(raw: &str) -> Result<Url> {
    let target = Url::parse(raw).map_err(|_| anyhow!("GitHub 附件跳转无效"))?;
    let id = target.path().strip_prefix(CDN_PATH).unwrap_or_default();
    ensure!(
        target.scheme() == "https"
            && matches!(
                target.host_str(),
                Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
            )
            && target.port().is_none()
            && target.username().is_empty()
            && target.password().is_none()
            && target.fragment().is_none()
            && target.query().is_some_and(|q| !q.is_empty())
            && raw == target.as_str()
            && id.len() == 36
            && id.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_hexdigit(),
            }),
        "拒绝非本项目的附件跳转"
    );
    Ok(target)
}

fn fetch_from(
    client: &Client,
    source: Source,
    url: &str,
    size: u64,
    package: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<Response> {
    active(cancelled)?;
    // Never forward signed links, API URLs, headers or credentials to relays.
    if source != Source::GitHub {
        let request = client.get(source.address(url));
        let response = (if package {
            request
        } else {
            request.timeout(SHORT_TIMEOUT)
        })
        .send()
        .map_err(|_| anyhow!("无法连接加速站或连接超时"))?;
        ensure!(
            response.status() == StatusCode::OK,
            "加速站暂不可用（HTTP {}）",
            response.status().as_u16()
        );
        ensure!(
            response.content_length().is_none_or(|n| n == size),
            "加速站返回的附件长度不符"
        );
        return Ok(response);
    }
    // The first URL is reconstructed from the checked tag and distribution. GitHub
    // normally returns one 302 to its CDN. Neither hop may follow further redirects.
    // A RequestBuilder deadline also covers the entire response body. For a
    // package use the blocking client's per-read timeout, plus an overall
    // size-based deadline in save(). Retain the short deadline for checksums.
    let request = |builder: RequestBuilder| {
        send(if package {
            builder
        } else {
            builder.timeout(SHORT_TIMEOUT)
        })
    };
    let mut response = request(client.get(url))?;
    if response.status() == StatusCode::FOUND {
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .context("缺少 GitHub 附件跳转地址")?;
        active(cancelled)?;
        response = request(client.get(signed_url(location)?))?;
    }
    let response = ok(response)?;
    ensure!(
        response.content_length().is_none_or(|n| n == size),
        "附件长度与发布记录不符"
    );
    Ok(response)
}

fn checksum(bytes: &[u8], asset: &Asset) -> Result<String> {
    ensure!(
        bytes.len() as u64 == asset.checksum_size
            && asset
                .checksum_digest
                .as_ref()
                .is_none_or(|d| *d == hex(&Sha256::digest(bytes))),
        "校验文件与 GitHub 记录不符"
    );
    let text = std::str::from_utf8(bytes).context("校验文件不是有效文本")?;
    let line = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    let (digest, file) = line
        .split_once("  ")
        .or_else(|| line.split_once(" *"))
        .context("校验文件格式不正确")?;
    let digest = hash(digest)?;
    ensure!(file == asset.name, "校验文件中的更新包名称不符");
    ensure!(
        asset.digest.as_ref().is_none_or(|d| *d == digest),
        "校验文件与更新包摘要不符"
    );
    Ok(digest)
}

fn transfer_limit(size: u64) -> Duration {
    // Budget one minute of overhead plus a 100 KiB/s transfer. Small
    // releases keep their previous allowance. Even a trickle has a limit.
    Duration::from_secs((60 + size.div_ceil(100 * 1024)).clamp(240, 1200))
}

fn check_speed(elapsed: Duration, bytes: u64, size: u64, can_switch: bool) -> Result<()> {
    // Only move a barely started automatic download that would already miss
    // its deadline. Manual sources and nearly complete files get the full budget.
    if can_switch && elapsed >= Duration::from_secs(15) && bytes < size / 20 {
        ensure!(
            u128::from(bytes) * transfer_limit(size).as_millis()
                >= u128::from(size) * elapsed.as_millis(),
            "当前下载源过慢"
        );
    }
    Ok(())
}

#[cfg(test)]
fn save(
    input: impl Read,
    destination: &Path,
    size: u64,
    expected: &str,
    progress: impl FnMut(Progress),
) -> Result<()> {
    let started = Instant::now();
    save_timed(
        input,
        destination,
        size,
        expected,
        progress,
        |_| Ok(started.elapsed()),
        &|| false,
    )
}

fn save_timed(
    mut input: impl Read,
    destination: &Path,
    size: u64,
    expected: &str,
    mut progress: impl FnMut(Progress),
    mut elapsed: impl FnMut(u64) -> Result<Duration>,
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    active(cancelled)?;
    let limit = transfer_limit(size);
    // Only expose the requested filename after verification. Never replace a
    // destination that appeared while the download was in flight.
    let mut file = tempfile::NamedTempFile::new_in(
        destination.parent().context(LocalFailure("更新目录无效"))?,
    )
    .map_err(|_| LocalFailure("无法创建更新文件，请检查目录写入权限"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    let mut count = 0;
    let mut meter = Meter::new(size);
    loop {
        active(cancelled)?;
        let n = input
            .read(&mut buffer)
            .map_err(|_| anyhow!("下载中断，请重试"))?;
        active(cancelled)?;
        ensure!(
            elapsed(count + n as u64)? <= limit,
            "下载超时，请检查网络后重试"
        );
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(
            count <= size && count <= MAX_PACKAGE,
            "更新包超过发布记录中的大小"
        );
        file.write_all(&buffer[..n])
            .map_err(|_| LocalFailure("写入更新包失败，请检查可用空间"))?;
        hasher.update(&buffer[..n]);
        if let Some(update) = meter.received(count) {
            progress(update);
        }
    }
    ensure!(
        count == size && hex(&hasher.finalize()) == expected,
        "更新包大小或 SHA-256 校验失败"
    );
    file.as_file()
        .sync_all()
        .map_err(|_| LocalFailure("保存更新包失败"))?;
    active(cancelled)?;
    file.persist_noclobber(destination)
        .map_err(|_| LocalFailure("更新文件已存在或无法保存"))?;
    progress(Progress::verified(count));
    Ok(())
}

pub(super) fn download(
    release: &Release,
    destination: &Path,
    source: Source,
    cancelled: &dyn Fn() -> bool,
    mut progress: impl FnMut(Source, bool, Progress),
) -> Result<String> {
    let asset = release.asset.as_ref().context("当前没有可下载的更新")?;
    let version = &release.version;
    version_number(version)?;
    ensure!(
        release.newer
            && (asset.name == name(version, true) || asset.name == name(version, false))
            && (1..=MAX_PACKAGE).contains(&asset.size)
            && (1..=MAX_CHECKSUM).contains(&asset.checksum_size),
        "更新包信息不正确"
    );
    let client = client()?;
    let package = url(version, &asset.name);
    let started = Instant::now();
    let limit = transfer_limit(asset.size);
    let remaining = || -> Result<()> {
        ensure!(
            started.elapsed() < limit,
            LocalFailure("下载超时，请检查网络后重试")
        );
        Ok(())
    };
    routes::try_routes(source, release, cancelled, |route, switched| {
        remaining()?;
        let mut report = |p| progress(route, switched, p);
        report(Progress::start(asset.size));
        let sidecar = fetch_from(
            &client,
            route,
            &format!("{package}.sha256"),
            asset.checksum_size,
            false,
            cancelled,
        )?;
        active(cancelled)?;
        let digest = checksum(&bounded(sidecar, asset.checksum_size)?, asset)?;
        remaining()?;
        let response = fetch_from(&client, route, &package, asset.size, true, cancelled)?;
        let received_at = Instant::now();
        let can_switch = source == Source::Auto && asset.can_relay() && route != Source::GhProxyNet;
        save_timed(
            response,
            destination,
            asset.size,
            &digest,
            report,
            |count| {
                check_speed(received_at.elapsed(), count, asset.size, can_switch)?;
                Ok(started.elapsed())
            },
            cancelled,
        )?;
        Ok(digest)
    })
}

#[cfg(test)]
pub(super) fn fixture() -> Result<Release> {
    tests::parse(&tests::metadata(), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VERSION: &str = "1.10.0";
    const PAYLOAD: &[u8] = b"fixture package";
    const CDN: &str = "https://release-assets.githubusercontent.com/github-production-release-asset/1512245356/00000000-0000-0000-0000-000000000001?signature=test";

    pub(super) fn metadata() -> Value {
        let mut assets = Vec::new();
        for installed in [true, false] {
            let file = name(VERSION, installed);
            let line = format!("{}  {file}\r\n", hex(&Sha256::digest(PAYLOAD)));
            for (file, bytes) in [
                (file.clone(), PAYLOAD),
                (format!("{file}.sha256"), line.as_bytes()),
            ] {
                assets.push(json!({
                    "name": file, "size": bytes.len(), "state": "uploaded",
                    "browser_download_url": url(VERSION, &file),
                    "digest": format!("sha256:{}", hex(&Sha256::digest(bytes))),
                }));
            }
        }
        json!({
            "tag_name": format!("v{VERSION}"), "html_url": format!("{RELEASES}/tag/v{VERSION}"),
            "draft": false, "prerelease": false, "assets": assets,
            "body": "更新\r\n\u{202e}".to_owned() + &"金".repeat(1300)
        })
    }

    pub(super) fn parse(data: &Value, installed: bool) -> Result<Release> {
        select(&serde_json::to_vec(data)?, "1.9.9", installed)
    }

    #[test]
    fn stable_versions_and_exact_distribution() -> Result<()> {
        let mut data = metadata();
        for installed in [true, false] {
            let release = parse(&data, installed)?;
            assert!(release.newer);
            assert_eq!(release.version, VERSION);
            assert_eq!(release.notes.chars().count(), 1303);
            assert!(release.notes.starts_with("更新\n金"));
            let asset = release.asset.unwrap();
            assert_eq!(asset.size as usize, PAYLOAD.len());
            assert_eq!(
                asset.name,
                if installed {
                    "GoldenSpatulaBuddy-v1.10.0-Windows-x64-Setup.exe"
                } else {
                    "GoldenSpatulaBuddy-v1.10.0-Windows-x64.zip"
                }
            );
        }
        data["assets"].as_array_mut().unwrap().drain(..2);
        let setup = parse(&data, true)?;
        assert!(setup.newer && setup.asset.is_none());
        assert!(parse(&data, false)?.newer);
        for current in [VERSION, "1.10.1", "2.0.0"] {
            let release = select(&serde_json::to_vec(&data)?, current, true)?;
            assert!(!release.newer && release.asset.is_none());
        }
        Ok(())
    }

    #[test]
    fn local_previews_can_download_the_same_stable_version_but_never_downgrade() -> Result<()> {
        use super::super::{Job, State};

        let bytes = serde_json::to_vec(&metadata())?;
        for installed in [true, false] {
            for channel in ["alpha", "beta"] {
                let current = format!("{VERSION}-{channel}");
                let mut state = State {
                    installed,
                    ..State::default()
                };
                state.checked(select(&bytes, &current, installed)?);
                let Job::Download(release) = state.start("downloadAppUpdate", false)? else {
                    panic!("expected a download for {current}");
                };
                assert_eq!(release.version, VERSION);
                assert_eq!(release.asset.unwrap().name, name(VERSION, installed));
                assert!(select(&bytes, &format!("1.9.9-{channel}"), installed)?.newer);
                for base in ["1.10.1", "2.0.0"] {
                    let release = select(&bytes, &format!("{base}-{channel}"), installed)?;
                    assert!(!release.newer && release.asset.is_none());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn preview_suffixes_are_strict_and_local_only() -> Result<()> {
        let bytes = serde_json::to_vec(&metadata())?;
        for invalid in [
            "1.10.0-alpha.1",
            "1.10.0-beta.2",
            "1.10.0-alpha-beta",
            "1.10.0-BETA",
            "1.10.0-rc",
            "1.10.0-beta+build",
            "1.10.0-alpha ",
            "1.10.0-",
            "1.010.0-alpha",
            "v1.10.0-beta",
        ] {
            assert!(select(&bytes, invalid, true).is_err(), "{invalid}");
        }
        for channel in ["alpha", "beta"] {
            let mut data = metadata();
            let tag = format!("v{VERSION}-{channel}");
            data["tag_name"] = json!(tag);
            data["html_url"] = json!(format!("{RELEASES}/tag/{tag}"));
            assert!(parse(&data, true).is_err());
        }
        Ok(())
    }

    #[test]
    fn markdown_and_unicode_are_preserved_with_an_explicit_truncation_notice() -> Result<()> {
        let mut data = metadata();
        let header = "## 更新说明\n\n- 运营\n\t- 过渡\n\n";
        let exact = format!(
            "{header}{}",
            "金".repeat(MAX_NOTES - header.chars().count())
        );
        data["body"] = json!(exact);
        assert_eq!(parse(&data, true)?.notes, exact);
        data["body"] = json!(format!("{exact}更多内容"));
        assert_eq!(parse(&data, true)?.notes, format!("{exact}{TRUNCATED}"));
        Ok(())
    }

    #[test]
    fn reuse_requires_the_exact_published_asset_and_digest() -> Result<()> {
        let mut data = metadata();
        let setup = parse(&data, true)?;
        let asset = setup.asset.as_ref().unwrap();
        let ready = super::super::Ready {
            file: Path::new(&asset.name).to_owned(),
            size: PAYLOAD.len() as u64,
            hash: hex(&Sha256::digest(PAYLOAD)),
        };
        assert!(ready.matches(&setup));
        assert!(!ready.matches(&parse(&data, false)?));
        data["assets"][0]["size"] = json!(ready.size + 1);
        assert!(!ready.matches(&parse(&data, true)?));
        data["assets"][0]["size"] = json!(ready.size);
        data["assets"][0]["digest"] = json!(format!("sha256:{}", "a".repeat(64)));
        assert!(!ready.matches(&parse(&data, true)?));
        data["assets"][0]["digest"] = Value::Null;
        assert!(!ready.matches(&parse(&data, true)?));
        data["assets"].as_array_mut().unwrap().remove(1);
        assert!(parse(&data, true)?.asset.is_none());
        assert!(parse(&data, false)?.asset.is_some());
        Ok(())
    }

    #[test]
    fn invalid_or_misplaced_release() {
        for invalid in [
            "",
            "+1.2.3",
            "1.02.3",
            "1.2",
            "1.2.3.4",
            "1.2.3-rc",
            "1.2.3+build",
            "1.2.3/../4",
            "１.2.3",
        ] {
            assert!(version_number(invalid).is_err(), "{invalid}");
        }
        for (field, value) in [
            ("draft", json!(true)),
            ("prerelease", json!(true)),
            ("tag_name", json!(VERSION)),
            (
                "html_url",
                json!("https://github.com/other/project/releases/tag/v1.10.0"),
            ),
        ] {
            let mut data = metadata();
            data[field] = value;
            assert!(parse(&data, true).is_err());
        }
        let mut data = metadata();
        let dup = data["assets"][0].clone();
        data["assets"].as_array_mut().unwrap().push(dup);
        assert!(parse(&data, true).is_err());
        for (index, field, value) in [
            (0, "name", json!(format!("{}.exe", name(VERSION, true)))),
            (0, "state", json!("open")),
            (0, "size", json!(MAX_PACKAGE + 1)),
            (
                0,
                "browser_download_url",
                json!(format!("{}?query", url(VERSION, &name(VERSION, true)))),
            ),
            (1, "name", json!("other.sha256")),
            (1, "size", json!(MAX_CHECKSUM + 1)),
            (1, "digest", json!("sha1:1234")),
            (
                1,
                "browser_download_url",
                json!("https://github.com/other/repo/releases/latest"),
            ),
        ] {
            let mut data = metadata();
            data["assets"][index][field] = value;
            if field == "name" {
                assert!(parse(&data, true)
                    .is_ok_and(|release| release.newer && release.asset.is_none()));
            } else {
                assert!(parse(&data, true).is_err());
            }
        }
    }

    #[test]
    fn one_official_repository_cdn_redirect_only() {
        assert!(signed_url(CDN).is_ok());
        for other in [
            CDN.replace("https:", "http:"),
            CDN.replace(".com/", ".com.example.org/"),
            CDN.replace(".com/", ".com:444/"),
            CDN.replace("https://", "https://user@"),
            CDN.replace("1512245356/", "1512245357/"),
            CDN.replace("1512245356/", "1512245356/extra/../"),
            CDN.replace("1512245356/", ""),
            CDN.replace("signature=test", ""),
            format!("{CDN}#fragment"),
        ] {
            assert!(signed_url(&other).is_err());
        }
    }

    #[test]
    fn exact_checksum_and_github_digest() -> Result<()> {
        let mut asset = parse(&metadata(), true)?.asset.unwrap();
        let digest = hex(&Sha256::digest(PAYLOAD));
        let line = format!("{digest}  {}\r\n", asset.name);
        assert_eq!(checksum(line.as_bytes(), &asset)?, digest);
        let different = line.replace("  ", " *");
        assert!(checksum(different.as_bytes(), &asset).is_err());
        asset.checksum_digest = None;
        assert_eq!(checksum(different.as_bytes(), &asset)?, digest);
        for bad in [
            line.replace("Setup.exe", "Wrong.exe"),
            line.replace(&digest, &"0".repeat(64)),
            line.replace(&digest, &"g".repeat(64)),
            format!("{line}{line}"),
        ] {
            asset.checksum_size = bad.len() as u64;
            assert!(checksum(bad.as_bytes(), &asset).is_err());
        }
        let mut data = metadata();
        for item in data["assets"].as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("digest");
        }
        let optional = parse(&data, true)?.asset.unwrap();
        assert_eq!(checksum(line.as_bytes(), &optional)?, digest);
        Ok(())
    }

    #[test]
    fn verifies_before_publish_and_never_replaces_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("下载测试.zip");
        let digest = hex(&Sha256::digest(PAYLOAD));
        let size = PAYLOAD.len() as u64;
        for (size, want) in [
            (size - 1, &digest),
            (size + 1, &digest),
            (size, &"0".repeat(64)),
        ] {
            assert!(save(PAYLOAD, &path, size, want, |n| assert!(n.received < size)).is_err());
            assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
        }
        let mut progress = Vec::new();
        save(PAYLOAD, &path, size, &digest, |n| progress.push(n.received))?;
        assert_eq!(progress, [size]);
        assert_eq!(std::fs::read(&path)?, PAYLOAD);
        std::fs::write(&path, "unrelated")?;
        assert!(save(PAYLOAD, &path, size, &digest, |_| {}).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, "unrelated");
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn steady_package_reads_can_outlast_the_idle_timeout() -> Result<()> {
        use std::{net::TcpListener, thread};
        let socket = TcpListener::bind(("127.0.0.1", 0))?;
        let url = format!("http://{}/", socket.local_addr()?);
        let server = thread::spawn(move || -> std::io::Result<()> {
            let (mut conn, _) = socket.accept()?;
            conn.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut request = [0u8; 2048];
            assert!(conn.read(&mut request)? > 0);
            conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n")?;
            for byte in b"abcde" {
                thread::sleep(Duration::from_millis(200));
                conn.write_all(&[*byte])?;
            }
            Ok(())
        });
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(800))
            .build()?;
        let body = fetch_from(&client, Source::GitHub, &url, 5, true, &|| false)?;
        assert_eq!(bounded(body, 5)?, b"abcde");
        server.join().unwrap()?;
        Ok(())
    }

    #[test]
    fn only_an_early_slow_automatic_route_switches() -> Result<()> {
        let size = 80 * 1024 * 1024;
        let elapsed = Duration::from_secs(15);
        check_speed(Duration::from_secs(14), 10, size, true)?;
        check_speed(elapsed, 10, size, false)?;
        check_speed(elapsed, 15 * 128 * 1024, size, true)?;
        check_speed(Duration::from_secs(230), size / 20, size, true)?;
        assert!(check_speed(elapsed, 15 * 10 * 1024, size, true).is_err());
        Ok(())
    }

    #[test]
    fn bundled_download_allows_steady_progress_but_limits_slow_trickles() -> Result<()> {
        let size = 80 * 1024 * 1024;
        let limit = transfer_limit(size);
        assert!(limit > Duration::from_secs(size / (128 * 1024)));
        assert_eq!(transfer_limit(1), Duration::from_secs(240));
        assert_eq!(transfer_limit(MAX_PACKAGE), Duration::from_secs(1200));
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("large.zip");
        let mut times = [Duration::from_secs(300), limit + Duration::from_secs(1)].into_iter();
        let mut seen = Vec::new();
        let input = PAYLOAD.chain(PAYLOAD);
        let err = save_timed(
            input,
            &target,
            size,
            "",
            |p| seen.push(p.received),
            |_| Ok(times.next().unwrap()),
            &|| false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("下载超时"));
        assert_eq!(seen, [PAYLOAD.len() as u64]);
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn interrupted_transfer_leaves_no_partial_or_success_progress() -> Result<()> {
        struct Interrupted;
        impl Read for Interrupted {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("package.exe");
        let mut bytes = vec![0x42; 256 * 1024];
        let size = bytes.len() as u64;
        let digest = hex(&Sha256::digest(&bytes));
        bytes.truncate(bytes.len() / 2);
        let mut seen = Vec::new();
        let transfer = bytes.as_slice().chain(Interrupted);
        assert!(save(transfer, &target, size, &digest, |n| seen.push(n.received)).is_err());
        assert_eq!(seen, [size / 2]);
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn cancelled_transfer_removes_partial_bytes_before_a_retry() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("package");
        let body = vec![47; 320 * 1024];
        let hash = hex(&Sha256::digest(&body));
        let cancelled = std::cell::Cell::new(false);
        let result = save_timed(
            body.as_slice(),
            &file,
            body.len() as u64,
            &hash,
            |p| {
                assert!(p.received > 0 && p.received < body.len() as u64);
                cancelled.set(true);
            },
            |_| Ok(Duration::ZERO),
            &|| cancelled.get(),
        );
        assert!(result.unwrap_err().is::<LocalFailure>());
        assert!(dir.path().read_dir()?.next().is_none());
        save(body.as_slice(), &file, body.len() as u64, &hash, |_| {})?;
        assert_eq!(std::fs::read(file)?, body);
        Ok(())
    }

    #[test]
    fn an_index_may_complete_a_digest_but_never_replace_a_known_one() -> Result<()> {
        let full = fixture()?.asset.unwrap();
        let mut partial = full.clone();
        partial.checksum_digest = None;
        assert!(partial.completed_by(&full));
        assert!(!full.completed_by(&partial));
        assert!(!full.completed_by(&full));
        partial.digest = Some("7".repeat(64));
        assert!(!partial.completed_by(&full));
        partial.digest = None;
        partial.size += 1;
        assert!(!partial.completed_by(&full));
        Ok(())
    }

    #[test]
    fn retry_discards_a_corrupt_checksum_and_package_before_success() -> Result<()> {
        let release = fixture()?;
        let asset = release.asset.as_ref().unwrap();
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(&asset.name);
        let mut verified = Vec::new();
        let route = routes::try_routes(Source::Auto, &release, &|| false, |source, _| {
            assert!(dir.path().read_dir()?.next().is_none());
            let mut line =
                format!("{}  {}\r\n", hex(&Sha256::digest(PAYLOAD)), asset.name).into_bytes();
            if source == Source::GitHub {
                line[0] ^= 1;
            }
            let digest = checksum(&line, asset)?;
            let mut data = PAYLOAD.to_vec();
            if source == Source::GhProxy {
                data[0] ^= 1;
            }
            save(&data[..], &file, asset.size, &digest, |p| {
                if p.received == asset.size {
                    verified.push(source);
                }
            })?;
            Ok(source)
        })?;
        assert_eq!(route, Source::GhProxyNet);
        assert_eq!(verified, [route]);
        assert_eq!(std::fs::read(file)?, PAYLOAD);
        Ok(())
    }

    fn verify_download(release: &Release, source: Source, prefix: &[u8]) -> Result<()> {
        use std::io::Seek;
        let asset = release.asset.as_ref().context("缺少更新包或校验文件")?;
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(&asset.name);
        let mut received = 0;
        let mut attempts = 0;
        let hash = download(release, &file, source, &|| false, |actual, switched, p| {
            if source != Source::Auto {
                assert_eq!(actual, source);
                assert!(!switched);
            }
            if p.received == 0 {
                assert_eq!(switched, attempts > 0);
                attempts += 1;
                received = 0;
                println!("{actual:?} · {}", asset.name);
                return;
            }
            assert!(p.received > received && p.received <= asset.size);
            received = p.received;
        })?;
        assert!((1..=3).contains(&attempts));
        assert_eq!(received, asset.size);
        let ready = super::super::Ready {
            file,
            size: received,
            hash,
        };
        let mut verified = ready.verify()?;
        verified.rewind()?;
        let mut header = vec![0; prefix.len()];
        verified.read_exact(&mut header)?;
        assert_eq!(header, prefix);
        println!("{} · {} bytes · {}", asset.name, received, ready.hash);
        Ok(())
    }

    #[test]
    #[ignore = "downloads the public portable package into a temporary directory, never runs it"]
    fn github_portable_download() -> Result<()> {
        verify_download(&check("0.0.0", false)?, Source::GitHub, b"PK\x03\x04")
    }

    #[test]
    #[ignore = "read the public fallback index and verify both packages in a temp dir without executing them"]
    fn public_update_source_pair() -> Result<()> {
        let value = std::env::var("BUDDY_TEST_UPDATE_SOURCE").unwrap_or_else(|_| "github".into());
        let source = Source::parse(Some(&Value::String(value)))?;
        let bytes = index::fetch(&client()?)?;
        for installed in [true, false] {
            let release = parse_release(&bytes, "0.0.0", installed, true)?;
            verify_download(
                &release,
                source,
                if installed { b"MZ" } else { b"PK\x03\x04" },
            )?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "read-only check of the public GitHub release and package checksums"]
    fn github_latest() -> Result<()> {
        for installed in [false, true] {
            let release = check("0.0.0", installed)?;
            if installed && version_number(&release.version)? < [1, 3, 0] {
                println!("v{} 早于安装版，跳过安装包校验", release.version);
                continue;
            }
            let asset = release.asset.context("缺少安装版或便携版及其校验文件")?;
            let sidecar = fetch_from(
                &client()?,
                Source::GitHub,
                &format!("{}.sha256", url(&release.version, &asset.name)),
                asset.checksum_size,
                false,
                &|| false,
            )?;
            checksum(&bounded(sidecar, asset.checksum_size)?, &asset)?;
            println!(
                "GitHub v{} · {} · {} bytes",
                release.version, asset.name, asset.size
            );
        }
        Ok(())
    }
}
