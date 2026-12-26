use crate::{
    capture::{Capture, Pixels},
    post,
    reader::{Frame, Reader},
    Shared,
};
use anyhow::{ensure, Context, Result};
use serde_json::json;
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

#[cfg(not(feature = "smoke"))]
#[path = "clipboard_image.rs"]
mod clipboard_image;

pub enum Task {
    Read {
        epoch: u64,
        force: bool,
    },
    Import {
        epoch: u64,
        image: Option<arboard::ImageData<'static>>,
    },
    Opponent {
        epoch: u64,
        paste: bool,
    },
    Stop,
    Library,
    Interval(u64),
}

fn get_picture() -> Result<arboard::ImageData<'static>> {
    use arboard::Error::{ClipboardOccupied, ContentNotAvailable};
    for attempt in 0..4 {
        #[cfg(feature = "smoke")]
        let read = crate::smoke::picture();
        #[cfg(not(feature = "smoke"))]
        let read = clipboard_image::read();
        match read {
            Ok(image) => return Ok(image),
            Err(ClipboardOccupied) if attempt < 3 => thread::sleep(Duration::from_millis(45)),
            Err(ClipboardOccupied) => anyhow::bail!("剪贴板正忙，请稍后重试"),
            Err(ContentNotAvailable) => anyhow::bail!("剪贴板里没有图片，请先复制一张对局截图"),
            Err(_) => anyhow::bail!("无法读取剪贴板图片，请重新截图"),
        }
    }
    unreachable!()
}

// An explicit local replay can supply the same pixels without replacing whatever
// the user has copied since. Read the pipe off the capture thread, at most once.
#[cfg(not(feature = "smoke"))]
pub fn startup_preview(app: &AppHandle, state: &Shared) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--preview-stdin"))
            || state.epoch.load(Ordering::SeqCst) != 0
        {
            return;
        }
        let app = app.clone();
        let tx = state.tx.clone();
        thread::spawn(move || {
            crate::low_priority();
            if let Some(image) = clipboard_image::preview_png(std::io::stdin().lock()) {
                let _ = tx.send(Task::Import {
                    epoch: 0,
                    image: Some(image),
                });
            } else {
                post(&app, "toast", "无法从标准输入读取 PNG 图片");
            }
        });
    });
}

fn import_picture(state: &Shared, image: arboard::ImageData<'_>) -> Result<Frame> {
    let (width, height) = (image.width, image.height);
    let count = width.checked_mul(height).context("截图尺寸过大")?;
    ensure!(
        count <= 40_000_000 && image.bytes.len() == count * 4,
        "截图尺寸异常，请重新截图"
    );
    // A separate reader preserves all live-region caches if the import fails.
    let db = state.lib.read().unwrap().clone();
    let mut reader = Reader::new(&db, &state.dir.join("img"))?;
    let frame = reader.screenshot(Pixels {
        data: &image.bytes,
        width,
        height,
        stride: width * 4,
        bgra: false,
    })?;
    ensure!(frame.matched, "未识别到棋盘，请复制完整的 PC 版备战截图");
    Ok(frame)
}

// Exactly one recognition job in flight. Sleeping on a channel costs no timer ticks
// while paused, and missed ticks never queue catch-up work.
pub fn launch(app: AppHandle, state: Arc<Shared>, rx: Receiver<Task>) {
    thread::Builder::new()
        .name("yike-vision".into())
        .spawn(move || {
            crate::low_priority();
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                post(&app, "error", "无法初始化 Windows 识别服务");
                return;
            }
            run(&app, &state, rx);
            unsafe {
                RoUninitialize();
            }
        })
        .expect("无法启动识别线程");
}
fn run(app: &AppHandle, state: &Shared, rx: Receiver<Task>) {
    let mut capture = None;
    let mut reader: Option<Reader> = None;
    let mut interval = 2000;
    let mut next: Option<Instant> = None;
    let mut current = 0;
    loop {
        let task = if let Some(at) = next {
            match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(t) => t,
                Err(RecvTimeoutError::Timeout) => Task::Read {
                    epoch: current,
                    force: false,
                },
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(t) = rx.recv() else { break };
            t
        };
        let (epoch, force) = match task {
            Task::Interval(ms) => {
                interval = ms;
                if next.is_some() {
                    next = Some(Instant::now() + Duration::from_millis(ms));
                }
                continue;
            }
            Task::Stop => {
                capture = None;
                reader = None;
                next = None;
                continue;
            }
            Task::Library => {
                reader = None;
                continue;
            }
            Task::Read { epoch, force } => (epoch, force),
            Task::Opponent { epoch, paste } => {
                let read = (|| -> Result<Frame> {
                    if paste {
                        return import_picture(state, get_picture()?);
                    }
                    let mut snapshot = None;
                    Capture::refresh(&mut snapshot, interval)?;
                    let db = state.lib.read().unwrap().clone();
                    let mut eye = Reader::new(&db, &state.dir.join("img"))?;
                    let frame = snapshot
                        .as_ref()
                        .context("请先切到对手的棋盘")?
                        .read(|pixels| eye.scan(pixels, true))?;
                    ensure!(frame.matched, "未识别到对手棋盘");
                    Ok(frame)
                })();
                if state.epoch.load(Ordering::SeqCst) == epoch {
                    match read {
                        Ok(frame) => post(
                            app,
                            "rival",
                            json!({"traits":frame.traits,"units":frame.units}),
                        ),
                        Err(e) => post(app, "rival", json!({"error":e.to_string()})),
                    }
                }
                continue;
            }
            Task::Import { epoch, image } => {
                let replay = image.is_some();
                if epoch != state.epoch.load(Ordering::SeqCst) {
                    if !replay {
                        post(app, "importDone", "");
                    }
                    continue;
                }
                let result = image
                    .map_or_else(get_picture, Ok)
                    .and_then(|i| import_picture(state, i));
                if epoch != state.epoch.load(Ordering::SeqCst) {
                    if !replay {
                        post(app, "importDone", "");
                    }
                    continue;
                }
                match result {
                    Ok(frame) => {
                        state.live.store(false, Ordering::SeqCst);
                        capture = None;
                        reader = None;
                        next = None;
                        post(app, "frame", json!({"source":"clipboard","frame":frame}));
                        post(
                            app,
                            "importDone",
                            if replay {
                                "已导入截图"
                            } else {
                                "已从剪贴板导入棋盘"
                            },
                        );
                    }
                    Err(error) => post(app, "importDone", error.to_string()),
                }
                continue;
            }
        };
        if epoch != state.epoch.load(Ordering::SeqCst) {
            continue;
        }
        current = epoch;
        let live = state.live.load(Ordering::SeqCst);
        let from = if live { "live" } else { "once" };
        let begin = Instant::now();
        let result = (|| -> Result<Frame> {
            // Do not reload the OCR engine or icon templates when no game is running.
            Capture::refresh(&mut capture, interval)?;
            if reader.is_none() {
                let db = state.lib.read().unwrap().clone();
                reader = Some(Reader::new(&db, &state.dir.join("img"))?);
            }
            let r = reader.as_mut().unwrap();
            capture
                .as_ref()
                .context("游戏窗口不可用")?
                .read(|pixels| r.scan(pixels, force))
        })();
        if !live || result.is_err() {
            capture = None;
        }
        if result.is_err() || !live {
            reader = None;
        }
        next = if live {
            Some(
                (begin + Duration::from_millis(interval))
                    .max(Instant::now() + Duration::from_millis(125)),
            )
        } else {
            None
        };
        if epoch == state.epoch.load(Ordering::SeqCst) {
            match result {
                Ok(frame) => post(app, "frame", json!({"source":from,"frame":frame})),
                Err(e) => post(app, "error", format!("{e}")),
            }
        }
    }
}
