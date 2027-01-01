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
    #[serde(flatten)]
    reasoning: reasoning::Settings,
    // Legacy files store this flag alongside the endpoint. New files keep
    // the single live-analysis switch on the profile collection.
    #[serde(skip_serializing)]
    enabled: bool,
}
struct Flight {
    id: u64,
    test: bool,
    cancel: Option<futures::channel::oneshot::Sender<()>>,
}
static FLIGHT: Mutex<Option<Flight>> = Mutex::new(None);

fn cancel(request: Option<u64>) {
    if let Some(current) = FLIGHT.lock().unwrap().as_mut() {
        if request.is_none_or(|id| !current.test && id == current.id) {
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
mod builder;
mod formation;
mod models;
mod poster;
mod poster_import;
mod poster_local;
mod profiles;
mod reasoning;
mod search;
pub(crate) use poster_import::{
    cancel_all as cancel_poster, dispatch as dispatch_poster, reset_session as reset_poster_session,
};
use profiles::Profiles;
static CONFIG_LOCK: Mutex<()> = Mutex::new(());

fn public(c: &Config) -> Value {
    let mut form =
        json!({"base":c.base,"model":c.model,"hasKey":!c.token.is_empty(),"enabled":c.enabled});
    if let (Some(out), Value::Object(fields)) = (form.as_object_mut(), json!(c.reasoning)) {
        out.extend(fields);
    }
    form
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
    ensure!(!base.is_empty(), "请先填写接口 URL");
    ensure!(
        base.len() <= 500
            && key.len() <= 4096
            && (msg["type"] == "listCoachModels" || models::valid_id(&model)),
        "请填写有效的 URL 和模型 ID"
    );
    endpoint(&base)?;
    let keep = base == old.base && !msg["clearKey"].as_bool().unwrap_or(false);
    let token = if key.is_empty() && keep {
        old.token.clone()
    } else {
        protect(key.as_bytes(), true)?
    };
    let enabled = msg["enabled"].as_bool().unwrap_or(false);
    let same = keep && old.model == model && key.is_empty();
    let reasoning = reasoning::Settings::from_form(same.then_some(&old.reasoning), msg)?;
    Ok(Config {
        base,
        model,
        token,
        reasoning,
        enabled,
    })
}
mod agent;
pub(crate) mod economy;
#[cfg(any(test, feature = "smoke"))]
pub(crate) mod mock;
mod official;
mod tools;

pub fn dispatch(app: &tauri::AppHandle, dir: &Path, msg: &Value) -> Result<()> {
    let mode = msg["type"].as_str().unwrap_or("");
    let id = msg["request"].as_u64().unwrap_or(0);
    if mode == "cancelBuilder" {
        builder::cancel(Some(id));
        return Ok(());
    }
    if mode == "strategySource" {
        return builder::open(app, msg["url"].as_str().unwrap_or_default());
    }
    if mode == "cancelCoach" {
        cancel(Some(id));
        return Ok(());
    }
    // Serialize the read/modify/write with request registration. A stale
    // form must not apply its key to a newly selected profile.
    let _guard = CONFIG_LOCK.lock().unwrap();
    let mut profiles = Profiles::load(dir)?;
    let c = match mode {
        "config" => {
            post(app, "coachConfig", profiles.public());
            return Ok(());
        }
        "saveCoach" | "selectCoach" | "enableCoach" | "disableCoach" | "resetCoach" => {
            profiles.update(mode, msg)?;
            profiles.persist(dir)?;
            builder::cancel(None);
            cancel_poster();
            cancel(None);
            let mut view = profiles.public();
            view["change"] = json!(mode);
            post(app, "coachConfig", view);
            return Ok(());
        }
        "listCoachModels" => {
            let config = profiles.form(msg)?;
            models::request(app.clone(), config, id);
            return Ok(());
        }
        "testCoach" => profiles.form(msg)?,
        "buildRoster" | "searchRoster" => {
            profiles.check_active(msg)?;
            let db = app.state::<crate::StateRef>().lib.read().unwrap().clone();
            return builder::start(
                app.clone(),
                profiles.current(),
                db,
                msg,
                id,
                mode == "searchRoster",
            );
        }
        "ask" => {
            profiles.check_active(msg)?;
            let c = profiles.current();
            ensure!(c.enabled, "请先启用实时 AI");
            c
        }
        _ => anyhow::bail!("未知教练操作"),
    };
    let test = mode == "testCoach";
    let mut busy = FLIGHT.lock().unwrap();
    ensure!(busy.is_none(), "上次分析尚未结束");
    let (tx, rx) = futures::channel::oneshot::channel();
    *busy = Some(Flight {
        id,
        test,
        cancel: Some(tx),
    });
    drop(busy);
    let log_serial = msg["serial"].as_u64();
    let game = if !test && msg["auto"] == true {
        app.state::<crate::StateRef>().log.ask(log_serial, id)
    } else {
        None
    };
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
        let mut data = json!({"request":id,"test":test,"ms":begin.elapsed().as_millis(),"calls":meter.used(),"tools":meter.trace.names(),"managed":meter.managed,"reasoningFallback":meter.reasoning_fallback,"reasoningSent":meter.reasoning_sent});
        match response {
            Ok(text) => {
                data["text"] = text.into();
                if let Some(review) = meter.trace.take_review() {
                    data["review"] = json!(review);
                }
                if let Some(mark) = meter.trace.take_mark() {
                    data["mark"] = json!(mark);
                }
            }
            Err(e) => data["error"] = e.to_string().into(),
        }
        if !test {
            if let Some(serial) = log_serial {
                client
                    .state::<crate::StateRef>()
                    .hud
                    .accept_review(serial, id, &data);
            }
        }
        if let Some(game) = game {
            client
                .state::<crate::StateRef>()
                .log
                .reply(game, log_serial, &data);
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
