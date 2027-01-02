//! Same repository, same public release assets. Only the metadata can fall back.
use super::{
    attachment, bounded, name, ok, parse_release, select, send, Client, Metadata, Release,
    MAX_CHECKSUM, MAX_METADATA, MAX_NOTES, MAX_PACKAGE, SHORT_TIMEOUT,
};
use crate::app_update::backoff::Limited;
use anyhow::{ensure, Context, Result};
use std::time::Instant;

const URL: &str =
    "https://raw.githubusercontent.com/iamKyun/Golden-Spatula-Buddy/main/updates/latest.json";

// Transport errors may preserve a previously checked release. Do not use
// these for a successful but malformed response from the primary API.
#[derive(Debug)]
pub(in crate::app_update) struct Unavailable(pub(in crate::app_update) String);

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unavailable {}

pub(super) fn fetch(client: &Client) -> Result<Vec<u8>> {
    // Use the same HTTPS-only, no-redirect client as the GitHub API.
    bounded(
        ok(send(client.get(URL).timeout(SHORT_TIMEOUT))?)?,
        MAX_METADATA,
    )
}

pub(super) fn resolve(
    primary: Result<Vec<u8>>,
    current: &str,
    installed: bool,
    fallback: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Release> {
    let error = match primary {
        // A malformed, oversized or otherwise untrusted API response is final.
        Ok(bytes) => return select(&bytes, current, installed),
        Err(error) => error,
    };
    let started = Instant::now();
    let result = fallback().and_then(|bytes| parse_release(&bytes, current, installed, true));
    let remaining = error
        .downcast_ref::<Limited>()
        .map(|limit| limit.0.saturating_sub(started.elapsed()));
    match result {
        Ok(mut release) => {
            release.retry_after = remaining.filter(|wait| !wait.is_zero());
            Ok(release)
        }
        // Retain the primary error and rate limit even if the index also fails.
        Err(_) => Err(match remaining {
            Some(wait) => Limited(wait).into(),
            None => Unavailable(error.to_string()).into(),
        }),
    }
}

pub(super) fn validate(data: &Metadata, version: &str) -> Result<()> {
    ensure!(
        data.extra.is_empty()
            && data
                .body
                .as_ref()
                .is_some_and(|s| s.chars().count() <= MAX_NOTES),
        "备用版本清单格式不正确"
    );
    let rows = data.assets.as_deref().context("备用版本清单缺少附件")?;
    ensure!(
        rows.len() == 4
            && rows.iter().all(|row| {
                row.as_object().is_some_and(|fields| fields.len() == 5)
                    && row["digest"]
                        .as_str()
                        .is_some_and(|s| !s.bytes().any(|b| b.is_ascii_uppercase()))
            }),
        "备用版本清单的附件信息不完整"
    );
    // Even a same-version check must authenticate both distributions, including
    // the two sidecars. Unlike older GitHub releases, the index requires hashes.
    for installed in [true, false] {
        let file = name(version, installed);
        let sidecar = format!("{file}.sha256");
        for (expected, limit) in [(&file, MAX_PACKAGE), (&sidecar, MAX_CHECKSUM)] {
            let (_, digest) = attachment(rows, version, expected, limit)?;
            ensure!(digest.is_some(), "备用版本清单缺少附件摘要");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{read_api, tests::metadata};
    use super::*;
    use anyhow::anyhow;
    use serde_json::{json, Value};
    use std::time::Duration;

    fn reply(status: u16, body: Vec<u8>) -> Result<Vec<u8>> {
        let response = tauri::http::Response::builder()
            .status(status)
            .header("Retry-After", "2400")
            .body(body)?;
        read_api(response.into())
    }

    #[test]
    fn an_api_response_never_retries_invalid_metadata() -> Result<()> {
        for bytes in [
            vec![],
            vec![b' '; MAX_METADATA as usize + 1],
            b"{".to_vec(),
            br#"{"draft":true}"#.to_vec(),
        ] {
            assert!(resolve(reply(200, bytes), "1.0.0", true, || panic!()).is_err());
        }
        let mut api = metadata();
        api["author"] = json!({"login":"public"});
        let release = resolve(
            reply(200, serde_json::to_vec(&api)?),
            "1.0.0",
            true,
            || panic!(),
        )?;
        assert!(release.newer && !release.from_index && release.retry_after.is_none());
        Ok(())
    }

    #[test]
    fn network_and_http_errors_can_read_the_repo_index_without_losing_limits() -> Result<()> {
        let bytes = include_bytes!("../../../../updates/latest.json");
        for installed in [true, false] {
            for status in [0, 403, 404, 429, 503] {
                let failed = if status == 0 {
                    Err(anyhow!("连接失败"))
                } else {
                    reply(status, vec![])
                };
                let release = resolve(failed, "0.0.0", installed, || Ok(bytes.to_vec()))?;
                assert!(release.from_index && release.newer);
                let asset = release.asset.unwrap();
                assert_eq!(asset.name, name(&release.version, installed));
                assert!(asset.digest.is_some() && asset.checksum_digest.is_some());
                if matches!(status, 403 | 429) {
                    let wait = release.retry_after.unwrap();
                    assert!(!wait.is_zero() && wait <= Duration::from_secs(2401));
                } else {
                    assert!(release.retry_after.is_none());
                }
            }
        }
        let error = resolve(reply(429, vec![]), "1.0.0", true, || Ok(vec![])).unwrap_err();
        assert!(error.downcast_ref::<Limited>().is_some());
        Ok(())
    }

    #[test]
    fn an_unavailable_check_and_invalid_metadata_have_different_recovery_paths() {
        let offline = resolve(Err(anyhow!("timeout")), "1.0.0", false, || {
            Err(anyhow!("offline"))
        })
        .unwrap_err();
        assert!(offline.is::<Unavailable>());
        let invalid = resolve(Ok(b"{}".to_vec()), "1.0.0", false, || panic!()).unwrap_err();
        assert!(!invalid.is::<Unavailable>());
    }

    #[test]
    fn both_distributions_require_exact_assets_even_when_the_index_is_not_newer() -> Result<()> {
        let check = |data: &Value| parse_release(&serde_json::to_vec(data)?, "1.10.0", true, true);
        assert!(!check(&metadata())?.newer);
        for (key, value) in [
            ("draft", json!(true)),
            ("prerelease", json!(true)),
            ("url", json!("unexpected")),
            ("tag_name", json!("v1.10.0-beta")),
            (
                "html_url",
                json!("https://github.com/other/repo/releases/tag/v1.10.0"),
            ),
            ("body", Value::Null),
        ] {
            let mut data = metadata();
            data[key] = value;
            assert!(check(&data).is_err(), "{key}");
        }
        let mut data = metadata();
        data["assets"].as_array_mut().unwrap().pop();
        assert!(check(&data).is_err());
        let mut data = metadata();
        data["assets"][2] = data["assets"][1].clone();
        assert!(check(&data).is_err());
        for i in 0..4 {
            for (key, value) in [
                ("digest", Value::Null),
                ("digest", json!(format!("sha256:{}", "A".repeat(64)))),
                ("digest", json!("sha256:1234")),
                ("size", json!(0)),
                ("state", json!("pending")),
                ("browser_download_url", json!("https://example.invalid/")),
                ("extra", json!(true)),
            ] {
                let mut data = metadata();
                data["assets"][i][key] = value;
                assert!(check(&data).is_err(), "asset {i} {key}");
            }
        }
        Ok(())
    }
}
