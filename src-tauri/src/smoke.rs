// Only compiled with --features smoke. Captures are restricted to the test application's own HWND.
use crate::{
    capture::{Capture, Pixels, Read},
    post,
    reader::Reader,
    viewport::Viewport,
    StateRef,
};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{fs, thread, time::Duration};
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::HWND,
    System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
    UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE},
};

mod poster;

pub fn mock_server(app: &AppHandle) -> Result<()> {
    use crate::coach::mock;
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    // A separate loopback endpoint tests loading a different model and its
    // own encrypted key. The regular analysis endpoint must stay keyless.
    let probe = TcpListener::bind("127.0.0.1:0")?;
    let probe_port = probe.local_addr()?.port();
    thread::spawn(move || {
        // Discovery works before the draft has a model, and again with
        // the saved key after switching profiles. No chat content is sent.
        for delay in [0, 0, 550] {
            let Ok((socket, _)) = probe.accept() else {
                return;
            };
            if mock::model_list(&socket, Some("Bearer smoke-only")).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(delay));
            let _ = mock::respond(
                &socket,
                200,
                &json!({"data":[{"id":"local-alt","supported_reasoning_efforts":["low","medium","high"]},{"id":"local-mini","supported_parameters":["enable_thinking"]},{"id":"local-alt"},{"id":""},{"id":"deep/fast:7b"}]}),
            );
        }
        for attempt in 0..2 {
            let Ok((socket, _)) = probe.accept() else {
                return;
            };
            let Ok(payload) = mock::request_with_auth(&socket, Some("Bearer smoke-only")) else {
                return;
            };
            if payload["model"] == "local-alt"
                && payload["messages"].to_string().contains("连接测试")
            {
                if attempt == 1 {
                    thread::sleep(Duration::from_millis(600));
                }
                let body = json!({"id":"chatcmpl-probe","object":"chat.completion","created":1,"model":"local-alt",
                "choices":[{"index":0,"message":{"role":"assistant","content":"连接正常"},"finish_reason":"stop"}]});
                let _ = mock::respond(&socket, 200, &body);
            }
        }
    });
    let handle = app.clone();
    thread::spawn(move || {
        let mut calls = 0;
        // A poster request is handled separately and does not consume a
        // scripted coach response. End after all sixteen coach requests.
        for connection in listener.incoming() {
            let Ok(socket) = connection else { break };
            let payload = match mock::request(&socket) {
                Ok(payload) => payload,
                Err(_) => {
                    let _ = handle
                        .get_webview_window("main")
                        .unwrap()
                        .eval("window.__clean=false");
                    break;
                }
            };
            let messages = crate::data::list(&payload["messages"]);
            if payload["messages"][1]["content"][1]["type"] == "image_url" {
                let state = handle.state::<StateRef>();
                let db = state.lib.read().unwrap().clone();
                let reply = poster::reply(&payload, &db);
                let _ = mock::respond(&socket, 200, &reply);
                continue;
            }
            let i = calls;
            calls += 1;
            let tools = crate::data::list(&payload["tools"]);
            let has = |name: &str| tools.iter().any(|t| t["function"]["name"] == name);
            let result = |id: &str| {
                messages
                    .iter()
                    .find(|m| m["role"] == "tool" && m["tool_call_id"] == id)
                    .map(|m| m["content"].to_string())
                    .unwrap_or_default()
            };
            let facts = payload["messages"].to_string();
            let check = match i {
                0 | 2 => {
                    !has("read_state")
                        && has("economy_plan")
                        && has("plan_rounds")
                        && has("compare_tempo")
                        && has("validate_action")
                        && has("mark_board")
                        && has("mark_augment")
                        && has("mark_bench")
                        && has("compare_traits")
                        && has("unlock_routes")
                        && has("check_swap")
                        && has("mark_shop")
                        && has("lookup_guide")
                        && has("rank_comps")
                        && facts.contains("凯尔")
                        && facts.contains("三回合规划")
                        && facts.contains("教练策略")
                        && facts.contains("本阵容运营")
                        && facts.contains("优先补强")
                        && facts.contains("取舍与停手")
                        && facts.contains("知识库")
                        && facts.contains(if i == 0 { "4-2" } else { "4-3" })
                        && payload["tool_choice"] != "required"
                }
                1 => {
                    result("cost").contains("剩余")
                        && result("cost").contains("48")
                        && result("tempo").contains("有限刷新")
                        && result("check").contains("valid")
                        && result("mark").contains("待标记")
                        && result("routes").contains("本轮任务")
                        && !result("traits").is_empty()
                        && !result("swap").is_empty()
                        && result("alt").contains("阵容")
                }
                3 => {
                    has("mark_shop")
                        && facts.contains("买后换下")
                        && facts.contains("永恩")
                        && facts.contains("吉格斯")
                }
                4 | 6 | 9 => {
                    result("link").contains("待标记")
                        && result("link").contains(if i == 9 { "吉格斯" } else { "永恩" })
                }
                5 => has("mark_board") && facts.contains("下吉格斯，上永恩"),
                7 => facts.contains("史密奇") && !facts.contains("下永恩，上吉格斯"),
                8 => {
                    has("mark_board")
                        && facts.contains("解锁后换回")
                        && facts.contains("下永恩，上吉格斯")
                        && !facts.contains("\"recovery\"")
                        && !facts.contains("\"before\"")
                }
                10 => {
                    has("compare_plans")
                        && !has("compare_tempo")
                        && payload["tool_choice"]["function"]["name"] == "compare_plans"
                        && facts.contains("5-2")
                        && facts.contains("本地首选")
                }
                11 => {
                    result("options").contains("约里克")
                        && result("options").contains("莫德凯撒")
                        && result("options").contains("空刷停手余额")
                        && result("options").contains("54")
                }
                12 => has("mark_augment") && facts.contains("甜点") && facts.contains("原位"),
                13 => result("augment").contains("待标记") && result("augment").contains("甜点"),
                14 => has("mark_bench") && facts.contains("留在备战席") && facts.contains("奥拉夫"),
                15 => result("bench").contains("待标记") && result("bench").contains("奥拉夫"),
                _ => false,
            };
            let _ = handle.get_webview_window("main").unwrap().eval(format!(
                "window.__calls={};window.__clean=(window.__clean!==false && {});(window.__steps??=[]).push({});",i+1,check,check));
            thread::sleep(Duration::from_millis(if i == 0 { 850 } else { 80 }));
            let call = |id: &str, name: &str, args: Value| json!({"type":"function","id":id,"function":{"name":name,"arguments":args.to_string()}});
            let message = match i {
                0 => json!({"role":"assistant","content":null,"tool_calls":[
                    call("tempo","compare_tempo",json!({})),
                    call("cost","economy_plan",json!({"buy":"凯尔"})),
                    call("traits","compare_traits",json!({"trait":"五杀乐队"})),
                    call("routes","unlock_routes",json!({})),
                    call("swap","check_swap",json!({"hero":"凯尔","off":"斯维因"})),
                    call("mark","mark_board",json!({"kind":"position","hero":"斯维因","row":3,"col":2})),
                    call("alt","rank_comps",json!({"goal":"uncontested"})),
                    call("check","validate_action",json!({"action":"hold","reason":"留50金吃利息"}))
                ]}),
                1 => {
                    json!({"role":"assistant","content":json!({"action":"hold","reason":"斯维因移到左侧补防，先留钱等凯尔。","reviewAfter":20}).to_string()})
                }
                3 | 5 | 8 => {
                    let mark = match i {
                        3 => call("link", "mark_shop", json!({"hero":"永恩"})),
                        5 => call("link", "mark_board", json!({"kind":"deploy","hero":"永恩"})),
                        _ => call(
                            "link",
                            "mark_board",
                            json!({"kind":"deploy","hero":"吉格斯"}),
                        ),
                    };
                    json!({"role":"assistant","content":null,"tool_calls":[mark]})
                }
                10 => json!({"role":"assistant","content":null,
                    "tool_calls":[call("options","compare_plans",json!({}))]}),
                11 => json!({"role":"assistant","content":json!({
                    "action":"roll","plan":"roll","amount":1,
                    "reason":"约里克有对子，花两金找一张，空刷到56金就停，不再追加。"
                }).to_string()}),
                12 => json!({"role":"assistant","content":null,
                    "tool_calls":[call("augment","mark_augment",json!({"augment":"甜点"}))]}),
                13 => json!({"role":"assistant","content":json!({
                    "action":"augment","target":"甜点","reason":"第三项更适合当前的过渡阵容。"
                }).to_string()}),
                14 => json!({"role":"assistant","content":null,
                    "tool_calls":[call("bench","mark_bench",json!({"hero":"奥拉夫"}))]}),
                15 => json!({"role":"assistant","content":json!({
                    "action":"hold","reason":"奥拉夫先留在备战席，等升人口再核对羁绊。"
                }).to_string()}),
                4 | 6 | 7 | 9 => {
                    let action = match i {
                        4 => {
                            json!({"action":"buy","target":"永恩","reason":"永恩可补心之钢，拿到手后再核对换人"})
                        }
                        6 => {
                            json!({"action":"deploy","reason":"用永恩补心之钢，吉格斯先留在备战席"})
                        }
                        7 => json!({"action":"hold","reason":"羁绊已达标，等任务结算再换回"}),
                        _ => {
                            json!({"action":"deploy","reason":"确认史密奇解锁，换回备战席的吉格斯"})
                        }
                    };
                    json!({"role":"assistant","content":action.to_string()})
                }
                _ => {
                    json!({"role":"assistant","content":json!({"action":"buy","target":"凯尔","amount":1,"reason":"主力优先，掉一档利息也拿。买后停刷。","reviewAfter":0}).to_string()})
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
            if calls == 16 {
                break;
            }
        }
    });
    app.get_webview_window("main").unwrap().eval(format!(
        "window.__port={port};window.__probePort={probe_port}"
    ))?;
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
// Compare the actual D3D11 shop copy to a full frame of the same static
// WebView. Test both directions of a black-bar change without resizing.
fn verify_shop_crop(handle: usize, image: &image::RgbaImage, fixture: bool) -> Result<Value> {
    let src = Pixels {
        data: image.as_raw(),
        width: image.width() as usize,
        height: image.height() as usize,
        stride: image.width() as usize * 4,
        bgra: false,
    };
    let area = Viewport::detect(&src);
    let expected = area.shop_pixels(&src);
    let mut verified = false;
    let mut stale_rejected = false;
    if !fixture {
        let capture = || Capture::open(HWND(handle as _), 65);
        let probe = capture()?;
        for _ in 0..70 {
            match probe.shop(area, |sample| {
                Ok(
                    (sample.width, sample.height) == (expected.width, expected.height)
                        && (0..sample.height).all(|y| {
                            (0..sample.width).all(|x| {
                                let a = y * sample.stride + x * 4;
                                let b = y * expected.stride + x * 4;
                                sample.data[a] == expected.data[b + 2]
                                    && sample.data[a + 1] == expected.data[b + 1]
                                    && sample.data[a + 2] == expected.data[b]
                            })
                        }),
                )
            })? {
                Read::Idle => thread::sleep(Duration::from_millis(15)),
                Read::Resized => anyhow::bail!("快读与整盘画面边界不同"),
                Read::Frame(matches) => {
                    verified = matches;
                    break;
                }
            }
        }
        drop(probe);
        anyhow::ensure!(verified, "商店快读和当前完整画面的像素不符");
        let stale = if area.client == (1920, 1200) && area.y == 0 {
            Viewport {
                y: 60,
                height: 1080,
                ..area
            }
        } else if area.client == (1366, 768) {
            Viewport::from((1920, 1080))
        } else {
            Viewport::from(area.client)
        };
        let probe = capture()?;
        for _ in 0..70 {
            match probe.shop(stale, |_| Ok(()))? {
                Read::Idle => thread::sleep(Duration::from_millis(15)),
                Read::Frame(_) => anyhow::bail!("旧画面坐标仍然生效"),
                Read::Resized => {
                    stale_rejected = true;
                    break;
                }
            }
        }
        anyhow::ensure!(stale_rejected, "没有取得用于核对旧坐标的画面");
    }
    Ok(json!({
        "content":[area.x,area.y,area.width,area.height],
        "shop":area.shop(),"verified":verified,"staleRejected":stale_rejected,
    }))
}

pub fn report(app: &AppHandle, msg: &Value) -> Result<()> {
    let state = app.state::<StateRef>();
    let dir = state.dir.parent().unwrap().to_owned();
    if msg["poster"] == true {
        let db = state.lib.read().unwrap().clone();
        let picture = poster::guide(&state.dir.join("img"), &db)?;
        let window = app.get_webview_window("main").context("test window")?;
        window.eval(format!("window.__buddyGuide('{picture}')"))?;
        return Ok(());
    }
    if let Some(plan) = msg.get("tempo") {
        return crate::overlay::tempo_preview(
            &dir.join("data/img"),
            &dir.join("hud-tempo.png"),
            plan,
        );
    }
    if let Some(plans) = msg.get("linked") {
        crate::overlay::linked_preview(
            &dir.join("data/img"),
            &dir.join("hud-linked.png"),
            crate::data::list(plans),
        )?;
        return Ok(());
    }
    if let Some(plan) = msg.get("diagnostic") {
        let sample = crate::diagnostics::Log::sample(plan).context("invalid diagnostic event")?;
        fs::write(
            dir.join("diagnostic-sample.json"),
            serde_json::to_vec(&sample)?,
        )?;
        return Ok(());
    }
    if let Some(data) = msg.get("finish") {
        fs::write(dir.join("smoke.json"), serde_json::to_vec_pretty(data)?)?;
        app.exit(0);
        return Ok(());
    }
    let stage = msg["step"].as_str().context("stage")?.to_owned();
    if !matches!(
        stage.as_str(),
        "main"
            | "preferences"
            | "preferencesSmall"
            | "dataSettings"
            | "about"
            | "aboutSmall"
            | "buttons"
            | "help"
            | "pick"
            | "settingsExpanded"
            | "glassGuide"
            | "glassList"
            | "glassOverview"
            | "detail"
            | "champion"
            | "championMatch"
            | "guideSmall"
            | "match"
            | "matchHex"
            | "sharedLineup"
            | "myRosters"
            | "posterImport"
            | "posterSmall"
            | "libraryView"
            | "librarySmall"
            | "rosterPanel"
            | "rosterBoard"
            | "scanTarget"
            | "rosterEdit"
            | "mainPool"
            | "daylight"
            | "notebook"
            | "studio"
            | "matchPick"
            | "matchPivot"
            | "matchLockOffer"
            | "decisions"
            | "carousel"
            | "review"
            | "reviewSmall"
            | "buildGuide"
            | "wideGuide"
            | "boardHD"
            | "boardLetter"
            | "boardPillar"
            | "boardNative"
            | "board"
            | "restored"
            | "coach"
            | "timeline"
            | "transition"
            | "tactics"
            | "glassMatch"
            | "markerTurn"
            | "rosterLocked"
            | "loading"
            | "waiting"
            | "narrow"
            | "preview"
            | "gear"
            | "settings"
            | "profiles"
            | "modelPicker"
            | "hex"
            | "vision"
            | "rivals"
            | "seaBridge"
            | "traitOptions"
            | "traitLookup"
            | "traitNearbyCard"
            | "traitNarrow"
            | "traitBench"
            | "knowledge"
            | "coachSettings"
    ) {
        return Ok(());
    }
    let app = app.clone();
    let window = app.get_webview_window("main").context("test window")?;
    let hwnd = window.hwnd()?;
    if stage == "main" {
        use windows::Win32::{
            Foundation::WPARAM,
            UI::WindowsAndMessaging::{SendMessageW, ICON_BIG, ICON_SMALL, WM_GETICON},
        };
        for size in [ICON_SMALL, ICON_BIG] {
            let icon = unsafe {
                SendMessageW(HWND(hwnd.0), WM_GETICON, Some(WPARAM(size as usize)), None)
            };
            anyhow::ensure!(icon.0 != 0, "主窗口或任务栏缺少图标");
        }
    }
    // A minimized test window has a 144 × 19 client rect and no capture surface.
    // Restore only this harness window without activating it. The explicit
    // minimize/restore assertions run separately, before requesting a snapshot.
    if window.is_minimized()? {
        unsafe {
            let _ = ShowWindow(HWND(hwnd.0), SW_SHOWNOACTIVATE);
        }
    }
    let handle = hwnd.0 as usize;
    thread::spawn(move || {
        let go = || -> Result<Value> {
            unsafe {
                RoInitialize(RO_INIT_MULTITHREADED)?;
            }
            // An inactive Windows desktop has no WGC surface. Opt in explicitly
            // to testing geometry and the fixture reader, never hide capture errors.
            let fixture = std::env::var("BUDDY_SMOKE_FIXTURE").as_deref() == Ok("1");
            let layout = matches!(
                stage.as_str(),
                "boardHD" | "boardLetter" | "boardPillar" | "boardNative"
            );
            let b = if fixture {
                let win = app.get_webview_window("main").context("test window")?;
                let size = win.inner_size()?;
                if stage != "board" && !layout {
                    return Ok(json!({"width":size.width,"height":size.height,"fixture":true}));
                }
                let mut img = image::open(dir.join("data/fixture.png"))?.to_rgba8();
                if layout {
                    let (w, h) = match stage.as_str() {
                        "boardLetter" | "boardPillar" => (1920, 1080),
                        _ => (size.width, size.height),
                    };
                    let tile =
                        image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
                    img = image::RgbaImage::from_pixel(
                        size.width,
                        size.height,
                        image::Rgba([0, 0, 0, 255]),
                    );
                    image::imageops::replace(
                        &mut img,
                        &tile,
                        i64::from(size.width.saturating_sub(w) / 2),
                        i64::from(size.height.saturating_sub(h) / 2),
                    );
                }
                anyhow::ensure!(
                    img.dimensions() == (size.width, size.height),
                    "测试窗口和棋盘尺寸不符"
                );
                img
            } else {
                // The smoke harness needs one frame after a resize or window mode change.
                // Keep the frame interval well below the first-frame timeout.
                let c = Capture::open(HWND(handle as _), 120)?;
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
            if layout {
                info["crop"] = verify_shop_crop(handle, &b, fixture)?;
            }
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
                        if let crate::capture::Read::Frame(probe) =
                            quick.shop((f.width, f.height).into(), |p| r.probe(&p, f.pc))?
                        {
                            info["quick"] = json!(probe);
                            break;
                        }
                        thread::sleep(Duration::from_millis(15));
                    }
                    drop(quick);
                }
                post(&app, "frame", json!({"source":"file","frame":f}));
                let plans = crate::overlay::tactics_preview(
                    &dir.join("data/img"),
                    &dir.join("hud-plans.png"),
                    &b,
                    &dir.join("hud-focus.png"),
                )?;
                info["hud"] = crate::overlay::smoke(handle, &f, b, &dir)?;
                info["hud"]["plans"] = json!(plans);
                info["hud"]["missions"] = json!(crate::overlay::mission_preview(
                    &dir.join("data/img"),
                    &dir.join("hud-missions.png")
                )?);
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
