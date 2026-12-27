// Only compiled with --features smoke. Captures are restricted to the test application's own HWND.
use crate::{
    capture::{Capture, Pixels},
    post,
    reader::Reader,
    StateRef,
};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{fs, thread, time::Duration};
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::HWND,
    System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
};

pub fn mock_server(app: &AppHandle) -> Result<()> {
    use crate::coach::mock;
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let handle = app.clone();
    thread::spawn(move || {
        for (i, connection) in listener.incoming().take(5).enumerate() {
            let Ok(socket) = connection else { break };
            let Ok(payload) = mock::request(&socket) else {
                break;
            };
            let messages = crate::data::list(&payload["messages"]);
            let tools = crate::data::list(&payload["tools"]);
            let has = |name: &str| tools.iter().any(|t| t["function"]["name"] == name);
            let result = |id: &str| {
                messages
                    .iter()
                    .find(|m| m["role"] == "tool" && m["tool_call_id"] == id)
                    .map(|m| m["content"].to_string())
                    .unwrap_or_default()
            };
            let check = match i {
                0 | 3 => {
                    has("read_state")
                        && !payload["messages"].to_string().contains("凯尔")
                        && payload["tool_choice"] == "required"
                }
                1 => {
                    has("economy_plan")
                        && has("plan_rounds")
                        && result("state").contains("三回合规划")
                        && has("validate_action")
                        && has("lookup_guide")
                        && has("rank_comps")
                        && result("state").contains("凯尔")
                        && result("state").contains("知识库")
                        && result("state").contains("4-2")
                }
                2 => {
                    payload["tool_choice"] == "none"
                        && result("cost").contains("剩余")
                        && result("cost").contains("48")
                        && result("check").contains("valid")
                        && result("alt").contains("阵容")
                }
                // The second analysis gets its own full tool budget, even after three calls.
                4 => {
                    result("state").contains("4-3")
                        && has("economy_plan")
                        && has("validate_action")
                        && payload["tool_choice"] != "none"
                }
                _ => false,
            };
            let _ = handle.get_webview_window("main").unwrap().eval(format!(
                "window.__calls={};window.__clean=(window.__clean!==false && {});(window.__steps??=[]).push({});",i+1,check,check));
            thread::sleep(Duration::from_millis(if i == 1 { 850 } else { 80 }));
            let call = |id: &str, name: &str, args: Value| json!({"type":"function","id":id,"function":{"name":name,"arguments":args.to_string()}});
            let message = match i {
                0 | 3 => {
                    json!({"role":"assistant","content":null,"tool_calls":[call("state","read_state",json!({}))]})
                }
                1 => json!({"role":"assistant","content":null,"tool_calls":[
                    call("cost","economy_plan",json!({"buy":"凯尔"})),
                    call("alt","rank_comps",json!({"goal":"uncontested"})),
                    call("check","validate_action",json!({"action":"hold","reason":"先存钱"}))
                ]}),
                2 => {
                    json!({"role":"assistant","content":json!({"action":"hold","reason":"先稳住利息，等主力来牌再调整。"}).to_string()})
                }
                _ => {
                    json!({"role":"assistant","content":json!({"action":"buy","target":"凯尔","amount":1,"reason":"凯尔是当前阵容主力。买完剩 48 金，先别刷新。"}).to_string()})
                }
            };
            let finish = if message["tool_calls"].is_array() {
                "tool_calls"
            } else {
                "stop"
            };
            let body = json!({"id":"chatcmpl-local","object":"chat.completion","created":1,"model":"test",
                "choices":[{"index":0,"message":message,"finish_reason":finish}]});
            let _ = mock::respond(&socket, 200, &body);
        }
    });
    app.get_webview_window("main")
        .unwrap()
        .eval(format!("window.__port={port}"))?;
    Ok(())
}

// Keep the smoke test isolated from any running game.
pub fn lineup(db: &Value) -> Result<Vec<String>> {
    let path = std::env::current_exe()?
        .with_file_name("data")
        .join("lineup-2k.png");
    if !path.exists() {
        return Ok(vec!["4558".into(), "1554".into(), "1551".into()]);
    }
    let img = image::open(path)?.to_rgba8();
    crate::reader::lineup::read(
        crate::capture::Pixels {
            data: img.as_raw(),
            width: img.width() as usize,
            height: img.height() as usize,
            stride: img.width() as usize * 4,
            bgra: false,
        },
        db,
        false,
    )
}

// Feed the production import pipeline an empty clipboard, unrelated image, then a board.
pub fn picture() -> std::result::Result<arboard::ImageData<'static>, arboard::Error> {
    use std::sync::atomic::{AtomicU8, Ordering};
    static STEP: AtomicU8 = AtomicU8::new(0);
    let img = match STEP.fetch_add(1, Ordering::SeqCst) {
        0 => return Err(arboard::Error::ContentNotAvailable),
        1 => image::RgbaImage::new(1280, 720),
        _ => {
            let exe = std::env::current_exe().expect("test executable");
            image::open(exe.with_file_name("data").join("clipboard.png"))
                .expect("test clipboard fixture")
                .to_rgba8()
        }
    };
    Ok(arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: img.into_raw().into(),
    })
}

pub fn ready(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let _ = win.eval(include_str!("../checks/webview.js"));
}
pub fn report(app: &AppHandle, msg: &Value) -> Result<()> {
    let state = app.state::<StateRef>();
    let dir = state.dir.parent().unwrap().to_owned();
    if let Some(data) = msg.get("finish") {
        fs::write(dir.join("smoke.json"), serde_json::to_vec_pretty(data)?)?;
        app.exit(0);
        return Ok(());
    }
    let stage = msg["step"].as_str().context("stage")?.to_owned();
    if !matches!(
        stage.as_str(),
        "main"
            | "palette"
            | "preferencesSmall"
            | "buttons"
            | "help"
            | "pick"
            | "settingsDark"
            | "jade"
            | "violet"
            | "ocean"
            | "detail"
            | "champion"
            | "championLight"
            | "guideSmall"
            | "match"
            | "matchHex"
            | "sharedLineup"
            | "myRosters"
            | "rosterPanel"
            | "rosterBoard"
            | "scanTarget"
            | "rosterEdit"
            | "matchPick"
            | "matchPivot"
            | "decisions"
            | "carousel"
            | "review"
            | "buildGuide"
            | "wideGuide"
            | "mini"
            | "board"
            | "restored"
            | "coach"
            | "dockFold"
            | "dock"
            | "timeline"
            | "night"
            | "loading"
            | "waiting"
            | "narrow"
            | "preview"
            | "gear"
            | "settings"
            | "hex"
            | "vision"
            | "rivals"
            | "knowledge"
    ) {
        return Ok(());
    }
    let app = app.clone();
    let handle = app.get_webview_window("main").unwrap().hwnd()?.0 as usize;
    thread::spawn(move || {
        let go = || -> Result<Value> {
            unsafe {
                RoInitialize(RO_INIT_MULTITHREADED)?;
            }
            // An inactive Windows desktop has no WGC surface. Opt in explicitly
            // to testing geometry and the fixture reader, never hide capture errors.
            let fixture = std::env::var("BUDDY_SMOKE_FIXTURE").as_deref() == Ok("1");
            let b = if fixture {
                let win = app.get_webview_window("main").context("test window")?;
                let size = win.inner_size()?;
                if stage != "board" {
                    return Ok(json!({"width":size.width,"height":size.height,"fixture":true}));
                }
                let img = image::open(dir.join("data/fixture.png"))?.to_rgba8();
                anyhow::ensure!(
                    img.dimensions() == (size.width, size.height),
                    "测试窗口和棋盘尺寸不符"
                );
                img
            } else {
                let c = Capture::open(HWND(handle as _), 1000)?;
                let b = c.read(|p: Pixels| {
                    let mut img = image::RgbaImage::new(p.width as u32, p.height as u32);
                    for (y, row) in img.rows_mut().enumerate() {
                        for (x, pixel) in row.enumerate() {
                            let i = y * p.stride + x * 4;
                            *pixel = image::Rgba([p.data[i + 2], p.data[i + 1], p.data[i], 255]);
                        }
                    }
                    Ok(img)
                })?;
                drop(c);
                b
            };
            if !fixture {
                b.save(dir.join(format!("{stage}.png")))?;
            }
            let mut info = json!({"width":b.width(),"height":b.height(),"fixture":fixture});
            if stage == "board" {
                let state = app.state::<StateRef>();
                let mut r = Reader::new(&state.lib.read().unwrap(), &state.dir.join("img"))?;
                let f = r.scan(
                    Pixels {
                        data: b.as_raw(),
                        width: b.width() as usize,
                        height: b.height() as usize,
                        stride: b.width() as usize * 4,
                        bgra: false,
                    },
                    true,
                )?;
                if fixture {
                    let top = b.height() as usize * 730 / 1000;
                    let stride = b.width() as usize * 4;
                    info["quick"] = json!(r.probe(
                        &Pixels {
                            data: &b.as_raw()[top * stride..],
                            width: b.width() as usize,
                            height: b.height() as usize - top,
                            stride,
                            bgra: false,
                        },
                        f.pc
                    )?);
                } else {
                    let quick = Capture::open(HWND(handle as _), 65)?;
                    for _ in 0..60 {
                        if let Some(probe) = quick.shop(|p| r.probe(&p, f.pc))? {
                            info["quick"] = json!(probe);
                            break;
                        }
                        thread::sleep(Duration::from_millis(15));
                    }
                    drop(quick);
                }
                post(&app, "frame", json!({"source":"file","frame":f}));
                info["hud"] = crate::overlay::smoke(handle, &f, b, &dir)?;
                info["frame"] = json!(f);
            }
            Ok(info)
        };
        thread::sleep(Duration::from_millis(160));
        let outcome = go().unwrap_or_else(|e| json!({"error":format!("{e:#}")}));
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.eval(format!("window.__buddySnapshot({outcome})"));
        }
    });
    Ok(())
}
