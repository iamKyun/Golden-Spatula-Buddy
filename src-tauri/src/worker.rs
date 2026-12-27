use crate::{
    capture::{Capture, Pixels},
    post,
    reader::{shop::Strip, Frame, Reader},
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
    ArchiveLineups(bool),
    ScanTarget(u64),
    Lineup {
        request: u64,
        paste: bool,
    },
    Opponent {
        epoch: u64,
        paste: bool,
    },
    Stop,
    Library,
    Vision,
    Interval(u64),
    RefreshOverlay,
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

fn picture_pixels<'a>(image: &'a arboard::ImageData<'_>) -> Result<Pixels<'a>> {
    let (width, height) = (image.width, image.height);
    let count = width.checked_mul(height).context("截图尺寸过大")?;
    ensure!(
        width >= 8 && height >= 8 && count <= 40_000_000 && image.bytes.len() == count * 4,
        "截图尺寸异常，请重新截图"
    );
    Ok(Pixels {
        data: &image.bytes,
        width,
        height,
        stride: width * 4,
        bgra: false,
    })
}

fn import_picture(state: &Shared, image: arboard::ImageData<'_>) -> Result<Frame> {
    let pixels = picture_pixels(&image)?;
    // A separate reader preserves all live-region caches if the import fails.
    let db = state.lib.read().unwrap().clone();
    let mut reader = Reader::new(&db, &state.dir.join("img"))?;
    let frame = reader.screenshot(pixels)?;
    if let Some(season) = frame.season_mismatch {
        anyhow::bail!("疑似 S{season} 截图，与当前 S{} 资料不符", db["set"]);
    }
    ensure!(frame.matched, "未识别到棋盘，请复制完整的 PC 版备战截图");
    Ok(frame)
}

// Exactly one recognition job in flight. Sleeping on a channel costs no timer ticks
// while paused, and missed ticks never queue catch-up work.
pub fn launch(app: AppHandle, state: Arc<Shared>, rx: Receiver<Task>) {
    thread::Builder::new()
        .name("buddy-vision".into())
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
    let mut pace = Schedule::default();
    let mut last_match = None;
    let mut model_pending = false;
    let mut archive_enabled = false;
    let mut target: Option<(u64, Instant)> = None;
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
            Task::ScanTarget(request) => {
                target = (request != 0 && state.live.load(Ordering::SeqCst))
                    .then(|| (request, Instant::now() + Duration::from_secs(30)));
                if let Some(r) = &mut reader {
                    r.archive.reset();
                }
                if target.is_some() && next.is_some() {
                    state.hud.reset();
                    pace.full = None;
                    next = Some(Instant::now());
                }
                continue;
            }
            Task::ArchiveLineups(enabled) => {
                archive_enabled = enabled;
                if let Some(r) = &mut reader {
                    r.archive.reset();
                }
                continue;
            }
            Task::Interval(ms) => {
                interval = ms;
                if next.is_some() {
                    pace.full = None;
                    next = Some(Instant::now());
                }
                continue;
            }
            Task::RefreshOverlay => {
                // Wake only an already running reader. Keep caches, live epoch and AI session.
                if next.is_some() && state.live.load(Ordering::SeqCst) {
                    pace.full = None;
                    next = Some(Instant::now());
                }
                continue;
            }
            Task::Vision => {
                model_pending = state.playing.load(Ordering::Relaxed);
                if !model_pending {
                    reader = None;
                }
                continue;
            }
            Task::Stop => {
                target = None;
                last_match = None;
                state.playing.store(false, Ordering::Relaxed);
                pace = Schedule::default();
                state.hud.reset();
                capture = None;
                reader = None;
                next = None;
                continue;
            }
            Task::Library => {
                target = None;
                pace = Schedule::default();
                state.hud.reset();
                reader = None;
                continue;
            }
            Task::Read { epoch, force } => (epoch, force),
            Task::Lineup { request, paste } => {
                // Explicit one-shot read. No live frame, tracking, learning or AI event.
                let db = state.lib.read().unwrap().clone();
                let result = (|| {
                    if paste {
                        let image = get_picture()?;
                        return crate::reader::lineup::read(picture_pixels(&image)?, &db, true);
                    }
                    #[cfg(feature = "smoke")]
                    return crate::smoke::lineup(&db);
                    #[cfg(not(feature = "smoke"))]
                    Capture::refresh(&mut None, 1000)?
                        .read(|px| crate::reader::lineup::read(px, &db, false))
                })();
                let data = match result {
                    Ok(ids) => json!({"request":request, "ids":ids}),
                    Err(e) => json!({"request":request, "error":e.to_string()}),
                };
                post(app, "lineupRead", data);
                continue;
            }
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
                target = None;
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
                        pace = Schedule::default();
                        state.hud.reset();
                        state.live.store(false, Ordering::SeqCst);
                        last_match = None;
                        state.playing.store(false, Ordering::Relaxed);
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
        let mut delay = interval;
        if force || !live || target.is_some_and(|(_, until)| begin >= until) {
            target = None;
        }
        let mut selection = None;
        let mut suspended = false;
        let mut serial = 0;
        let mut rolling = false;
        let result = (|| -> Result<Option<Frame>> {
            let fast = live && state.hud.fast();
            let c = Capture::refresh(
                &mut capture,
                if pace.away {
                    2000
                } else if fast && pace.ready {
                    pace.poll(begin)
                } else {
                    interval
                },
            )?;
            if live && !c.foreground() {
                suspended = true;
                delay = 550;
                if !pace.away {
                    if let Some(r) = &mut reader {
                        r.archive.reset();
                    }
                    post(app, "suspended", "");
                }
                pace = Schedule {
                    away: true,
                    ..Default::default()
                };
                state.hud.reset();
                return Ok(None);
            }
            let game = c.target();
            if pace.game.is_some_and(|old| old != game) {
                target = None;
                reader = None;
                state.hud.reset();
                pace = Schedule::default();
            }
            if reader.is_none() {
                let db = state.lib.read().unwrap().clone();
                reader = Some(Reader::new(&db, &state.dir.join("img"))?);
            }
            let r = reader.as_mut().unwrap();
            let full = force
                || pace.away
                || !fast
                || !pace.ready
                || pace.full.is_none_or(|at| begin >= at);
            if !full {
                if let Some(strip) = c.shop(|px| r.probe(&px, pace.strip.pc))? {
                    if !c.foreground() || epoch != state.epoch.load(Ordering::SeqCst) {
                        state.hud.hide();
                        return Ok(None);
                    }
                    if pace.strip != strip {
                        r.observe_roll(&strip);
                        if !pace.dirty {
                            post(app, "shopDirty", "");
                            pace.dirty = true;
                        }
                        if pace.strip.ids != strip.ids {
                            pace.burst = Some(begin + Duration::from_millis(1400));
                            if removed_one(&pace.strip, &strip) {
                                pace.full =
                                    pace.full.map(|f| f.min(begin + Duration::from_millis(115)));
                            }
                        }
                        pace.strip = strip.clone();
                    }
                    // A static shop can yield no new capture until the next full scan.
                    let remaining = pace.full.map_or(0, |at| {
                        at.saturating_duration_since(Instant::now()).as_millis() as u64
                    });
                    state
                        .hud
                        .publish(game, pace.size, strip, false, remaining + 650);
                }
                delay = pace.poll(Instant::now());
                return Ok(None);
            }
            let picking = target.is_some();
            let db = (live && (picking || archive_enabled && !pace.ready))
                .then(|| state.lib.read().unwrap().clone());
            let frame =
                c.read(|pixels| r.scan_game(pixels, force || pace.away, db.as_deref(), picking))?;
            if epoch != state.epoch.load(Ordering::SeqCst) {
                return Ok(None);
            }
            if live && !c.foreground() {
                state.hud.hide();
                delay = 120;
                pace.away = true;
                post(app, "suspended", "");
                return Ok(None);
            }
            if let Some(record) = r.archive.take() {
                if let Some((request, until)) = target {
                    if Instant::now() < until {
                        selection = Some(json!({"request":request,"record":record}));
                    }
                } else if archive_enabled {
                    post(app, "lineupSaved", record);
                }
            }
            if r.archive.pending() {
                delay = delay.min(650);
            }
            pace.away = false;
            pace.dirty = false;
            pace.size = (frame.width, frame.height);
            pace.game = Some(game);
            if frame.finished || frame.replay || frame.season_mismatch.is_some() {
                target = None;
            }
            let show = live
                && !picking
                && !frame.replay
                && !frame.scout
                && !frame.finished
                && frame.season_mismatch.is_none()
                && (frame.matched || frame.draft);
            pace.ready = show && !frame.combat && !frame.draft && frame.choices.is_empty();
            if picking {
                // Speed up only while the drawer is visible. No extra board
                // inference before it opens, and no OCR on fast shop probes.
                if frame.lineup_page.is_some() {
                    delay = delay.min(850);
                }
            } else if frame.combat {
                delay = interval.max(3200);
            } else if fast && pace.ready {
                if pace.strip.ids != frame.strip.ids && pace.strip.ids.iter().any(Option::is_some) {
                    pace.burst = Some(begin + Duration::from_millis(1400));
                }
                delay = pace.poll(Instant::now());
                pace.full = Some(begin + Duration::from_millis(interval));
            }
            rolling = fast
                && pace.ready
                && pace
                    .burst
                    .is_some_and(|u| u > begin + Duration::from_millis(950));
            pace.strip = frame.strip.clone();
            if show {
                serial = state.hud.publish(
                    game,
                    pace.size,
                    frame.strip.clone(),
                    frame.combat,
                    if fast && pace.ready {
                        interval + 650
                    } else {
                        delay + 600
                    },
                );
                state.hud.prime(serial, &frame);
            } else if live
                && target.is_some()
                && (frame.lineup_page.is_some() || frame.matched)
                && !frame.scout
            {
                // Give the drawer its own epoch. It can carry only the scan status,
                // never the last buy action, board labels or shop fingerprints.
                state.hud.reset();
                serial = state.hud.publish(
                    game,
                    pace.size,
                    Strip {
                        pc: true,
                        ..Default::default()
                    },
                    false,
                    delay + 650,
                );
            } else {
                state.hud.reset();
            }
            Ok(Some(frame))
        })();
        if epoch == state.epoch.load(Ordering::SeqCst) {
            match &result {
                _ if !live => last_match = None,
                Ok(Some(frame)) if frame.finished || frame.replay => last_match = None,
                Ok(Some(frame))
                    if frame.matched
                        || frame.draft
                        || frame.combat
                        || frame.scout
                        || frame.season_mismatch.is_some() =>
                {
                    last_match = Some(begin)
                }
                Ok(Some(_)) | Err(_)
                    if last_match
                        .is_some_and(|t| begin.duration_since(t) > Duration::from_secs(40)) =>
                {
                    last_match = None
                }
                _ => {}
            }
            state.playing.store(last_match.is_some(), Ordering::Relaxed);
            if model_pending && last_match.is_none() {
                reader = None;
                model_pending = false;
            }
        }
        if !live || result.is_err() {
            capture = None;
            reader = None;
            pace = Schedule::default();
            state.hud.reset();
        }
        if result.is_ok() {
            if let Some(c) = &mut capture {
                c.set_interval(if suspended { 2000 } else { delay });
            }
        }
        next = live.then(|| {
            (begin + Duration::from_millis(delay))
                .max(Instant::now() + Duration::from_millis(if delay < 800 { 18 } else { 125 }))
        });
        if epoch == state.epoch.load(Ordering::SeqCst) {
            match result {
                Ok(Some(frame)) => post(
                    app,
                    "frame",
                    json!({"source":from,"frame":frame,"serial":serial,"rolling":rolling,"target":selection,"scanRequest":target.map(|(id,_)| id)}),
                ),
                Ok(None) => {}
                Err(e) => post(app, "error", format!("{e}")),
            }
        }
    }
}
#[derive(Default)]
struct Schedule {
    ready: bool,
    away: bool,
    dirty: bool,
    full: Option<Instant>,
    burst: Option<Instant>,
    strip: Strip,
    size: (usize, usize),
    game: Option<(isize, u32)>,
}
impl Schedule {
    fn poll(&self, now: Instant) -> u64 {
        if self.burst.is_some_and(|t| t > now) {
            65
        } else {
            165
        }
    }
}
fn removed_one(a: &Strip, b: &Strip) -> bool {
    let mut n = 0;
    for (old, new) in a.ids.iter().zip(&b.ids) {
        if old != new {
            if new.is_some() {
                return false;
            }
            n += 1;
        }
    }
    n == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn burst_expires_and_holes_are_not_rerolls() {
        let t = Instant::now();
        let pace = Schedule {
            burst: Some(t + Duration::from_millis(1400)),
            ..Default::default()
        };
        assert_eq!(
            (pace.poll(t), pace.poll(t + Duration::from_secs(2))),
            (65, 165)
        );
        let mut a = Strip::default();
        a.ids[0] = Some("3".into());
        a.ids[2] = Some("3".into());
        let mut b = a.clone();
        b.ids[0] = None;
        assert!(removed_one(&a, &b));
        b.ids[2] = Some("4".into());
        assert!(!removed_one(&a, &b));
    }
}
