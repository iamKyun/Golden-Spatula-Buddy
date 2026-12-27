use crate::{data, post};
use anyhow::{ensure, Context, Result};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::Instant,
};
use tauri::Manager;
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::*,
    },
};

#[derive(Default, Deserialize, Serialize, Clone)]
#[serde(default)]
struct Config {
    base: String,
    model: String,
    token: Vec<u8>,
    enabled: bool,
    seconds: u64,
}
struct Flight {
    id: u64,
    cancel: Option<futures::channel::oneshot::Sender<()>>,
}
static FLIGHT: Mutex<Option<Flight>> = Mutex::new(None);
static RATE: Mutex<Option<Instant>> = Mutex::new(None);

fn cancel(request: Option<u64>) {
    if let Some(current) = FLIGHT.lock().unwrap().as_mut() {
        if request.is_none_or(|id| id == current.id) {
            if let Some(tx) = current.cancel.take() {
                let _ = tx.send(());
            }
        }
    }
}

fn protect(bytes: &[u8], lock: bool) -> Result<Vec<u8>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if lock {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut blob,
            )?;
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut blob,
            )?;
        }
        let slice = std::slice::from_raw_parts_mut(blob.pbData, blob.cbData as usize);
        let result = slice.to_vec();
        slice.fill(0);
        let _ = LocalFree(Some(HLOCAL(blob.pbData.cast())));
        Ok(result)
    }
}
fn endpoint(base: &str) -> Result<Url> {
    let mut url = Url::parse(base.trim()).context("请填写完整的 Base URL")?;
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "接口地址请勿包含账号、密钥及查询参数"
    );
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    ensure!(
        url.scheme() == "https" || (local && url.scheme() == "http"),
        "在线接口请使用 HTTPS，本机接口可使用 HTTP"
    );
    let path = url.path().trim_end_matches('/');
    let dest = if path.ends_with("/chat/completions") {
        path.to_owned()
    } else {
        format!("{path}/chat/completions")
    };
    url.set_path(&dest);
    Ok(url)
}
fn settings(root: &Path) -> PathBuf {
    root.parent().unwrap_or(root).join("profile/coach.json")
}
fn load(root: &Path) -> Config {
    std::fs::read(settings(root))
        .ok()
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_else(|| Config {
            seconds: 12,
            ..Default::default()
        })
}
fn save(root: &Path, c: &Config) -> Result<()> {
    let file = settings(root);
    std::fs::create_dir_all(file.parent().unwrap())?;
    data::atomic(&file, &serde_json::to_vec(c)?)
}
fn public(c: &Config) -> Value {
    json!({"base":c.base,"model":c.model,"hasKey":!c.token.is_empty(),"enabled":c.enabled,"seconds":c.seconds})
}
fn from_msg(old: &Config, msg: &Value) -> Result<Config> {
    let base = msg["base"]
        .as_str()
        .unwrap_or("")
        .trim()
        .trim_end_matches('/')
        .to_string();
    let model = msg["model"].as_str().unwrap_or("").trim().to_string();
    let key = msg["key"].as_str().unwrap_or("").trim();
    ensure!(
        base.len() <= 500 && model.len() <= 150 && !model.is_empty() && key.len() <= 4096,
        "请填写接口地址与模型名"
    );
    endpoint(&base)?;
    let keep = base == old.base && !msg["clearKey"].as_bool().unwrap_or(false);
    let token = if key.is_empty() && keep {
        old.token.clone()
    } else {
        protect(key.as_bytes(), true)?
    };
    let enabled = msg["enabled"].as_bool().unwrap_or(false);
    let seconds = msg["seconds"].as_u64().unwrap_or(12).clamp(5, 90);
    Ok(Config {
        base,
        model,
        token,
        enabled,
        seconds,
    })
}
mod agent;
#[cfg(any(test, feature = "smoke"))]
pub(crate) mod mock;
mod tools;

pub fn dispatch(app: &tauri::AppHandle, dir: &Path, msg: &Value) -> Result<()> {
    let mode = msg["type"].as_str().unwrap_or("");
    let id = msg["request"].as_u64().unwrap_or(0);
    if mode == "cancelCoach" {
        cancel(Some(id));
        return Ok(());
    }
    if matches!(mode, "disableCoach" | "saveCoach" | "resetCoach") {
        cancel(None);
    }
    let mut c = load(dir);
    match mode {
        "config" => {
            post(app, "coachConfig", public(&c));
            return Ok(());
        }
        "saveCoach" | "testCoach" => {
            c = from_msg(&c, msg)?;
            if mode == "saveCoach" {
                save(dir, &c)?;
                post(app, "coachConfig", public(&c));
                return Ok(());
            }
        }
        "disableCoach" => {
            c.enabled = false;
            save(dir, &c)?;
            post(app, "coachConfig", public(&c));
            return Ok(());
        }
        "resetCoach" => {
            let path = settings(dir);
            if path.is_file() {
                std::fs::remove_file(path)?;
            }
            post(app, "coachConfig", public(&load(dir)));
            return Ok(());
        }
        "ask" => {
            ensure!(c.enabled, "请先启用实时 AI");
        }
        _ => anyhow::bail!("未知教练操作"),
    }
    let test = mode == "testCoach";
    let mut busy = FLIGHT.lock().unwrap();
    ensure!(busy.is_none(), "上次分析尚未结束");
    if !test && msg["auto"] == true {
        let mut rate = RATE.lock().unwrap();
        ensure!(
            rate.is_none_or(|t| t.elapsed().as_millis() + 100 >= c.seconds as u128 * 1000),
            "等待下次分析间隔"
        );
        *rate = Some(Instant::now());
    }
    let (tx, rx) = futures::channel::oneshot::channel();
    *busy = Some(Flight {
        id,
        cancel: Some(tx),
    });
    drop(busy);
    let input = msg["context"].clone();
    // This bounds one Rig tool conversation. There is no match-wide quota.
    const MAX_REQUESTS_PER_ANALYSIS: usize = 3;
    let db = app.state::<crate::StateRef>().lib.read().unwrap().clone();
    let dir = dir.to_owned();
    let client = app.clone();
    thread::spawn(move || {
        crate::low_priority();
        let begin = Instant::now();
        let mut meter = agent::Meter {
            cancel: Some(rx),
            ..Default::default()
        };
        if !test {
            let window = client.clone();
            meter.trace = tools::Trace::observe(move |stage, details| {
                post(
                    &window,
                    "coachProgress",
                    json!({"request":id,"stage":stage,"details":details}),
                );
            });
        }
        let response = agent::run(
            &c,
            dir,
            db,
            input,
            MAX_REQUESTS_PER_ANALYSIS,
            test,
            &mut meter,
        );
        *FLIGHT.lock().unwrap() = None;
        let mut data = json!({"request":id,"test":test,"ms":begin.elapsed().as_millis(),"calls":meter.used(),"tools":meter.trace.names(),"managed":meter.managed});
        match response {
            Ok(text) => data["text"] = text.into(),
            Err(e) => data["error"] = e.to_string().into(),
        }
        post(&client, "coachReply", data);
    });
    Ok(())
}
#[test]
fn private_settings() -> Result<()> {
    let key = b"test-only";
    let wrapped = protect(key, true)?;
    assert_ne!(wrapped, key);
    assert_eq!(protect(&wrapped, false)?, key);
    let c = Config {
        base: "https://example.com/v1".into(),
        token: wrapped,
        ..Default::default()
    };
    let other = from_msg(
        &c,
        &json!({"base":"https://other.example/v1","model":"small"}),
    )?;
    assert!(other.token.is_empty());
    assert!(public(&c)["token"].is_null());
    assert!(endpoint("http://example.org/v1").is_err());
    assert!(endpoint("https://api.example/v1?key=abc").is_err());
    assert_eq!(
        endpoint("https://api.example/v1/chat/completions")?.path(),
        "/v1/chat/completions"
    );
    Ok(())
}

#[cfg(test)]
mod tests;
