//! Read one season from a private snapshot. WebView2 may upgrade its user data
//! folder on open, so it must never be given the player's original folder.
mod snapshot;

use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::Value;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent},
    AppHandle, WebviewUrl, WebviewWindowBuilder,
};

const PAGE: &str = "http://tauri.localhost/roster-reader.html";
const INVALID: &str = "旧版阵容记录已损坏，未导入";
const UNAVAILABLE: &str = "无法读取旧版阵容，请关闭旧版搭子后重试";
const TIMEOUT: &str = "读取旧版阵容超时，请关闭旧版搭子后重试";

// The only interpolation is a Rust integer. Return the stored string as a
// field, since WebView2 already JSON-encodes the result of ExecuteScript.
fn script(set: u64) -> String {
    format!(
        r#"(() => {{
        try {{
            if (location.href !== '{PAGE}' || document.body?.id !== 'roster-reader') return null;
            const value = localStorage.getItem('buddyGameRosters1:{set}');
            return {{value}};
        }} catch {{ return null; }}
    }})()"#
    )
}

fn decode(reply: &str) -> Result<Option<Vec<Value>>> {
    ensure!(reply.len() <= 32 * 1024 * 1024, INVALID);
    let response: Value = serde_json::from_str(reply).map_err(|_| anyhow!(UNAVAILABLE))?;
    let Some(value) = response.get("value") else {
        bail!(UNAVAILABLE);
    };
    if value.is_null() {
        return Ok(None);
    }
    let value = value.as_str().context(INVALID)?;
    let mut rows: Vec<Value> = serde_json::from_str(value).map_err(|_| anyhow!(INVALID))?;
    ensure!(rows.len() <= 200, INVALID);
    // An invalid row should not block recovery of its valid neighbours.
    // Only forward a placeholder for the rejected row count.
    for row in rows.iter_mut().filter(|r| !r.is_object()) {
        *row = Value::Null;
    }
    Ok(Some(rows))
}

fn read_snapshot(app: &AppHandle, folder: &Path, set: u64) -> Result<Option<Vec<Value>>> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let label = format!("roster-reader-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let (tx, rx) = mpsc::sync_channel(1);
    let window =
        WebviewWindowBuilder::new(app, label, WebviewUrl::App("roster-reader.html".into()))
            .visible(false)
            .focused(false)
            .focusable(false)
            .skip_taskbar(true)
            .devtools(false)
            .disable_drag_drop_handler()
            .data_directory(folder.to_owned())
            .additional_browser_args("--disable-background-networking --disable-component-update --disable-gpu-shader-disk-cache")
            .on_navigation(|url| url.as_str() == PAGE)
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_download(|_, _| false)
            .on_page_load(move |window, event| {
                if !matches!(event.event(), PageLoadEvent::Finished) {
                    return;
                }
                let reply = tx.clone();
                if event.url().as_str() != PAGE
                    || window
                        .eval_with_callback(script(set), move |raw| {
                            let _ = reply.try_send(raw);
                        })
                        .is_err()
                {
                    let _ = tx.try_send(String::new());
                }
            })
            .build()
            .map_err(|_| anyhow!(UNAVAILABLE))?;
    let reply = rx.recv_timeout(Duration::from_secs(12));
    window.destroy().map_err(|_| anyhow!(UNAVAILABLE))?;
    drop(window);
    match reply {
        Ok(raw) => decode(&raw),
        Err(mpsc::RecvTimeoutError::Timeout) => bail!(TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected) => bail!(UNAVAILABLE),
    }
}

/// Call from a worker thread. Building a window inside a synchronous Tauri
/// command would block WebView2's own message loop on Windows.
pub(crate) fn read_legacy(app: &AppHandle, root: &Path, set: u64) -> Result<Option<Vec<Value>>> {
    let temp = tempfile::Builder::new()
        .prefix("buddy-roster-")
        .tempdir()
        .map_err(|_| anyhow!("无法创建阵容读取临时目录"))?;
    if !snapshot::copy(root, temp.path())? {
        return Ok(None);
    }
    let result = read_snapshot(app, temp.path(), set);
    // Destroy queues a window message. Give the private browser process time
    // to release its files before TempDir performs its final removal attempt.
    for _ in 0..60 {
        if std::fs::remove_dir_all(temp.path()).is_ok() {
            return result;
        }
        thread::sleep(Duration::from_millis(200));
    }
    temp.close()
        .map_err(|_| anyhow!("清理阵容读取临时目录失败，请退出搭子后重试"))?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_reply_preserves_text_and_empty_arrays() -> Result<()> {
        let rows = vec![
            serde_json::json!({"title":"换人\n与出装 🪙","notes":{"我的备注":"引号 \" 和斜线 \\"}}),
        ];
        let reply = serde_json::json!({"value":serde_json::to_string(&rows)?});
        assert_eq!(decode(&reply.to_string())?, Some(rows));
        assert_eq!(decode(r#"{"value":"[]"}"#)?, Some(vec![]));
        assert_eq!(
            decode(r#"{"value":"[1,{}]"}"#)?,
            Some(vec![Value::Null, serde_json::json!({})])
        );
        assert_eq!(decode(r#"{"value":null}"#)?, None);
        for bad in [
            "",
            "null",
            "{}",
            r#"{"value":"null"}"#,
            r#"{"value":"{}"}"#,
            r#"{"value":"["}"#,
        ] {
            assert!(decode(bad).is_err());
        }
        Ok(())
    }
}
