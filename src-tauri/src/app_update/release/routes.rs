//! Only the two release files are routed. The WebView cannot supply an address,
//! and a third-party route cannot establish the digest it must match.
use super::{Asset, Release};
use anyhow::{bail, ensure, Result};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(in crate::app_update) enum Source {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "github")]
    GitHub,
    #[serde(rename = "gh-proxy")]
    GhProxy,
    #[serde(rename = "ghproxy-net")]
    GhProxyNet,
}

impl Source {
    pub(in crate::app_update) fn parse(value: Option<&Value>) -> Result<Self> {
        match value {
            None => Ok(Self::Auto),
            Some(Value::String(s)) => match s.as_str() {
                "auto" => Ok(Self::Auto),
                "github" => Ok(Self::GitHub),
                "gh-proxy" => Ok(Self::GhProxy),
                "ghproxy-net" => Ok(Self::GhProxyNet),
                _ => bail!("请选择列表中的下载源"),
            },
            _ => bail!("下载源格式无效"),
        }
    }

    pub(super) fn address(self, official: &str) -> String {
        match self {
            Self::GitHub => official.to_owned(),
            Self::GhProxy => format!("https://gh-proxy.com/{official}"),
            Self::GhProxyNet => format!("https://ghproxy.net/{official}"),
            Self::Auto => unreachable!("automatic selection is not a server"),
        }
    }

    fn routes(self, asset: &Asset) -> Result<&'static [Source]> {
        let verified = asset.can_relay();
        match self {
            Self::Auto if verified => Ok(&[Self::GitHub, Self::GhProxy, Self::GhProxyNet]),
            Self::GitHub | Self::Auto => Ok(&[Self::GitHub]),
            _ if !verified => bail!("发布记录缺少附件摘要，请选择 GitHub 直连"),
            Self::GhProxy => Ok(&[Self::GhProxy]),
            Self::GhProxyNet => Ok(&[Self::GhProxyNet]),
        }
    }
}

#[derive(Debug)]
pub(in crate::app_update) struct LocalFailure(pub(super) &'static str);

impl std::fmt::Display for LocalFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for LocalFailure {}

pub(super) fn active(cancelled: &dyn Fn() -> bool) -> Result<()> {
    ensure!(!cancelled(), LocalFailure("已取消下载"));
    Ok(())
}

pub(super) fn try_routes<T>(
    source: Source,
    release: &Release,
    cancelled: &dyn Fn() -> bool,
    mut attempt: impl FnMut(Source, bool) -> Result<T>,
) -> Result<T> {
    let asset = release
        .asset
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("缺少更新包"))?;
    let routes = source.routes(asset)?;
    for (i, &route) in routes.iter().enumerate() {
        active(cancelled)?;
        match attempt(route, i != 0) {
            Ok(value) => return Ok(value),
            Err(e) if e.is::<LocalFailure>() => return Err(e),
            Err(e) if routes.len() == 1 => return Err(e),
            Err(e) if i + 1 == routes.len() => {
                active(cancelled)?;
                bail!("所有下载源均未成功。最后一次尝试失败，{e}")
            }
            Err(_) => continue,
        }
    }
    unreachable!("each source has at least one route")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;
    #[test]
    fn only_named_routes_can_receive_fixed_public_urls() -> Result<()> {
        assert_eq!(Source::parse(None)?, Source::Auto);
        for invalid in [
            json!(null),
            json!(123),
            json!(false),
            json!(""),
            json!({"source":"auto"}),
            json!("https://mirror.example/"),
            json!("github/other"),
            json!("GitHub"),
        ] {
            assert!(Source::parse(Some(&invalid)).is_err());
        }
        let official = super::super::url("1.2.3", "example.zip");
        for (name, prefix) in [
            ("github", ""),
            ("gh-proxy", "https://gh-proxy.com/"),
            ("ghproxy-net", "https://ghproxy.net/"),
        ] {
            let route = Source::parse(Some(&json!(name)))?;
            assert_eq!(json!(route), name);
            assert_eq!(route.address(&official), format!("{prefix}{official}"));
        }
        Ok(())
    }

    #[test]
    fn auto_retries_in_order_and_manual_selection_stays_on_one_server() -> Result<()> {
        let r = super::super::fixture()?;
        use Source::*;
        for (choice, expected) in [
            (Auto, vec![GitHub, GhProxy, GhProxyNet]),
            (GitHub, vec![GitHub]),
            (GhProxy, vec![GhProxy]),
            (GhProxyNet, vec![GhProxyNet]),
        ] {
            let mut seen = Vec::new();
            let result: Result<()> = try_routes(choice, &r, &|| false, |s, switched| {
                assert_eq!(switched, !seen.is_empty());
                seen.push(s);
                bail!("连接超时")
            });
            assert!(result.is_err());
            assert_eq!(seen, expected);
        }
        let mut attempts = 0;
        let source = try_routes(Auto, &r, &|| false, |s, _| {
            attempts += 1;
            if attempts == 1 {
                bail!("校验失败")
            }
            Ok(s)
        })?;
        assert_eq!((source, attempts), (GhProxy, 2));
        Ok(())
    }

    #[test]
    fn require_both_official_digests_before_contacting_any_relay() -> Result<()> {
        for remove_package_digest in [false, true] {
            let mut r = super::super::fixture()?;
            let asset = r.asset.as_mut().unwrap();
            if remove_package_digest {
                asset.digest = None
            } else {
                asset.checksum_digest = None
            }
            let mut seen = Vec::new();
            for source in [Source::Auto, Source::GhProxy, Source::GhProxyNet] {
                let result: Result<()> = try_routes(source, &r, &|| false, |s, _| {
                    seen.push(s);
                    bail!("unreachable")
                });
                assert!(result.is_err());
            }
            assert_eq!(seen, [Source::GitHub]);
        }
        Ok(())
    }

    #[test]
    fn cancellation_and_local_failures_never_contact_another_server() -> Result<()> {
        let r = super::super::fixture()?;
        for local in [false, true] {
            let cancel = Cell::new(false);
            let mut attempts = 0;
            let result: Result<()> = try_routes(Source::Auto, &r, &|| cancel.get(), |_, _| {
                attempts += 1;
                if local {
                    bail!(LocalFailure("磁盘空间不足"))
                }
                cancel.set(true);
                bail!("断开")
            });
            assert!(result.unwrap_err().is::<LocalFailure>());
            assert_eq!(attempts, 1);
        }
        Ok(())
    }
}
