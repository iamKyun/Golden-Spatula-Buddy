//! Read-only, non-activating native HUD. No webview, hooks, mouse or keyboard events.
use crate::reader::shop::{center, Strip};
use serde_json::Value;
use std::{
    sync::{
        mpsc::{sync_channel, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    },
};

#[derive(Clone, Default, PartialEq, Debug)]
struct Target {
    name: String,
    id: String,
    price: u16,
    priority: bool,
    recruit: bool,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct Hint {
    x: i32,
    y: i32,
    label: String,
    key: bool,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct Plan {
    hints: Vec<Hint>,
    title: String,
    heading: String,
    traits: Option<u8>,
    from_task: bool,
    season: u16,
    focus: Focus,
    transfer: bool,
    watch: String,
    round: String,
    step: String,
    ai: String,
    targets: Vec<Target>,
}
#[derive(Default, Clone, PartialEq, Debug)]
struct View {
    hwnd: isize,
    pid: u32,
    width: usize,
    height: usize,
    strip: Strip,
    combat: bool,
    theme: String,
    plan: Plan,
}
#[derive(Default)]
struct State {
    serial: u64,
    view: View,
    until: Option<Instant>,
    enabled: bool,
    fast: bool,
}
#[derive(Default)]
pub struct Hub {
    state: Arc<Mutex<State>>,
    wake: std::sync::OnceLock<SyncSender<()>>,
}
fn short(v: &Value, limit: usize) -> String {
    v.as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}
impl Hub {
    pub fn launch(&self, dir: std::path::PathBuf, app: tauri::AppHandle) {
        let (tx, rx) = sync_channel(1);
        if self.wake.set(tx).is_err() {
            return;
        }
        let state = self.state.clone();
        std::thread::spawn(move || {
            crate::low_priority();
            let mut hud = Windows::with_icons(dir);
            let mut anchor = None;
            loop {
                let delay = if hud.visible() { 48 } else { 900 };
                if let Err(RecvTimeoutError::Disconnected) =
                    rx.recv_timeout(Duration::from_millis(delay))
                {
                    break;
                }
                unsafe {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = DispatchMessageW(&m);
                    }
                }
                let s = state.lock().unwrap();
                let view = (s.enabled && s.until.is_some_and(|u| u > Instant::now()))
                    .then(|| s.view.clone());
                drop(s);
                if !view
                    .filter(|v| !v.plan.title.is_empty() || !v.plan.heading.is_empty())
                    .is_some_and(|v| hud.present(&v).is_ok())
                {
                    hud.hide();
                }
                if anchor != hud.anchor {
                    anchor = hud.anchor;
                    crate::panel::follow(&app, anchor);
                }
            }
        });
    }
    fn signal(&self) {
        if let Some(tx) = self.wake.get() {
            let _ = tx.try_send(());
        }
    }
    // Return true only on a hidden -> enabled transition. Require fresh targets
    // even if the next shop has the same IDs as the one before hiding.
    pub fn configure(&self, v: &Value) -> bool {
        let mut s = self.state.lock().unwrap();
        let enabled = v["enabled"] == true;
        let resumed = enabled && !s.enabled;
        if resumed {
            s.serial = s.serial.wrapping_add(1);
            s.view.plan = Plan::default();
        }
        s.enabled = enabled;
        s.fast = v["fast"] != false;
        s.view.theme = short(&v["theme"], 12);
        if !s.enabled {
            s.until = None;
        }
        self.signal();
        resumed
    }
    pub fn fast(&self) -> bool {
        let s = self.state.lock().unwrap();
        s.enabled && s.fast
    }
    pub fn reset(&self) {
        let mut s = self.state.lock().unwrap();
        s.until = None;
        s.serial = s.serial.wrapping_add(1);
        s.view.plan = Plan::default();
        self.signal();
    }
    pub fn hide(&self) {
        self.state.lock().unwrap().until = None;
        self.signal();
    }
    // The WebView can be throttled under a fullscreen game. Until its first
    // plan arrives, the native strip can show facts from a valid board alone.
    pub fn prime(&self, serial: u64, frame: &crate::reader::Frame) {
        if !frame.matched
            || frame.replay
            || frame.scout
            || frame.finished
            || frame.draft
            || frame.lineup_page.is_some()
            || frame.season_mismatch.is_some()
        {
            return;
        }
        let mut s = self.state.lock().unwrap();
        if !s.enabled || s.serial != serial || !s.view.plan.title.is_empty() {
            return;
        }
        let plan = &mut s.view.plan;
        let stage =
            frame
                .round
                .as_deref()
                .unwrap_or(if frame.combat { "战斗" } else { "备战" });
        plan.heading = stage.to_owned();
        let e = &frame.economy;
        plan.step = if !frame.choices.is_empty() {
            "正在核对强化选项".into()
        } else if let (Some(level), Some([have, next])) =
            (e.level, e.xp.filter(|[a, b]| a < b && *b <= 200))
        {
            format!("{level} 级 · 升级还差 {} 经验", next - have)
        } else if let (Some(level), Some(gold)) = (e.level, e.gold) {
            format!("{level} 级 · {gold} 金")
        } else {
            "正在核对棋盘".into()
        };
        self.signal();
    }
    pub fn targets(&self, v: &Value) {
        let mut s = self.state.lock().unwrap();
        if v["serial"].as_u64() != Some(s.serial) {
            return;
        }
        let icon = |key: &str| {
            v[key]
                .as_str()
                .filter(|id| crate::data::valid_id(id))
                .unwrap_or_default()
                .to_owned()
        };
        let mut plan = Plan {
            from_task: v["fromTask"] == true,
            season: v["season"]
                .as_u64()
                .filter(|n| (1..=999).contains(n))
                .unwrap_or_default() as u16,
            focus: Focus {
                portrait: icon("portrait"),
                trait_icon: icon("traitIcon"),
                offer: None,
            },
            title: short(&v["title"], 26),
            heading: short(&v["heading"], 32),
            transfer: v["transfer"] == true,
            traits: v["traitCount"]
                .as_u64()
                .filter(|n| *n <= 9)
                .map(|n| n as u8),
            watch: short(&v["watch"], 32),
            round: short(&v["round"], 8),
            step: short(&v["step"], 38),
            ai: short(&v["ai"], 38),
            hints: crate::data::list(&v["hints"])
                .iter()
                .take(19)
                .filter_map(|m| {
                    let label = short(&m["label"], 6);
                    let x = m["x"].as_u64()?;
                    let y = m["y"].as_u64()?;
                    if label.is_empty() || !(215..=795).contains(&x) || !(335..=763).contains(&y) {
                        return None;
                    }
                    Some(Hint {
                        x: x as i32,
                        y: y as i32,
                        label,
                        key: m["key"] == true,
                    })
                })
                .collect(),
            targets: crate::data::list(&v["targets"])
                .iter()
                .take(32)
                .filter_map(|t| {
                    let id = short(&t["id"], 18);
                    let price = t["price"].as_u64()?;
                    (crate::data::valid_id(&id) && (1..=99).contains(&price)).then(|| Target {
                        name: short(&t["name"], 12),
                        id,
                        price: price as u16,
                        priority: t["priority"] == true,
                        recruit: t["recruit"] == true,
                    })
                })
                .collect(),
        };
        if !s.view.combat {
            if v["rolling"] == true {
                plan.show_offer(None, &s.view.strip);
            } else if let Some(id) = v["shopHero"].as_str() {
                // An offer can only refer to a card still on this exact strip.
                plan.step.clear();
                plan.ai.clear();
                plan.show_offer(Some(id), &s.view.strip);
            }
        }
        s.view.plan = plan;
        self.signal();
    }
    pub fn publish(
        &self,
        game: (isize, u32),
        size: (usize, usize),
        strip: Strip,
        combat: bool,
        ttl: u64,
    ) -> u64 {
        let mut s = self.state.lock().unwrap();
        if (s.view.hwnd, s.view.pid) != game || (s.view.width, s.view.height) != size {
            s.serial = s.serial.wrapping_add(1);
            s.view.plan = Plan::default();
        } else if s.view.strip != strip || s.view.combat != combat {
            s.serial = s.serial.wrapping_add(1);
            // Keep the objective and names. Re-evaluate the new shop from scratch.
            // In particular, a sale or buy from the last frame is no longer safe.
            s.view.plan.ai.clear();
            s.view.plan.step.clear();
            s.view.plan.transfer = false;
            s.view.plan.focus = Focus::default();
            s.view.plan.hints.clear();
            if s.view.combat != combat {
                s.view.plan.watch.clear();
            } else if !combat && !s.view.plan.heading.is_empty() {
                // Fast scans only read the current slots. Do not revive a previous action.
                s.view.plan.show_offer(None, &strip);
            }
        }
        let v = &mut s.view;
        v.hwnd = game.0;
        v.pid = game.1;
        v.width = size.0;
        v.height = size.1;
        v.strip = strip;
        v.combat = combat;
        s.until = s
            .enabled
            .then(|| Instant::now() + Duration::from_millis(ttl));
        self.signal();
        s.serial
    }
}

mod canvas;
mod paint;
mod wing;
use canvas::{label, Canvas, Face, Ink};
use paint::{paint_hint, paint_shop};
use wing::Caption;

pub fn load_fonts(app: &tauri::AppHandle) {
    canvas::register_fonts(|path| {
        app.asset_resolver()
            .get(path.to_owned())
            .map(|asset| asset.bytes)
    });
}

fn shop_height(f: i32) -> i32 {
    (f * 13 + 9) / 10
}

fn shop_top(v: &View, h: i32, f: i32) -> i32 {
    let rim = v
        .strip
        .rail
        .map_or(h * if v.strip.pc { 860 } else { 812 } / 1000, |r| r.top);
    rim - shop_height(f)
}

const MINT: Ink = 0x75efdb;
fn accent(theme: &str) -> Ink {
    match theme {
        "jade" => 0x96f6b4,
        "violet" => 0xdfb4ff,
        "ocean" => 0x8ed9ff,
        _ => 0xffd078,
    }
}
#[derive(Debug, PartialEq, Eq)]
struct Mark {
    center: usize,
    note: String,
    color: Ink,
    priority: bool,
}
// The five bits are physical shop positions, including gaps and duplicates.
#[derive(Default, Clone, PartialEq, Debug)]
struct Focus {
    portrait: String,
    trait_icon: String,
    offer: Option<Offer>,
}

#[derive(Clone, PartialEq, Debug)]
struct Offer {
    slots: u8,
    note: String,
    buy: bool,
}

impl Plan {
    fn show_offer(&mut self, id: Option<&str>, strip: &Strip) {
        let Some(t) = self
            .targets
            .iter()
            .filter(|t| !t.name.is_empty() && id.is_none_or(|i| i == t.id))
            .filter(|t| strip.ids.iter().any(|slot| slot.as_ref() == Some(&t.id)))
            .min_by_key(|t| (strip.gold.is_some_and(|g| g < t.price), !t.priority))
        else {
            return;
        };
        let mut slots = 0;
        for (i, slot) in strip.ids.iter().enumerate() {
            if slot.as_ref() == Some(&t.id) {
                slots |= 1 << i;
            }
        }
        let (note, buy) = match strip.gold {
            None => (format!("{}费 · 核对金币", t.price), false),
            Some(g) if g < t.price => (format!("差 {} 金", t.price - g), false),
            Some(g) if (g / 10).min(5) > ((g - t.price) / 10).min(5) => {
                (format!("{}金 · 掉息", t.price), false)
            }
            _ => (format!("{} 金", t.price), t.recruit),
        };
        self.step = if buy {
            format!("拿{}", t.name)
        } else {
            t.name.clone()
        };
        self.focus = Focus {
            portrait: t.id.clone(),
            trait_icon: String::new(),
            offer: Some(Offer { slots, note, buy }),
        };
        self.ai.clear();
        self.transfer = false;
    }
}

fn marks(v: &View) -> Vec<Mark> {
    if v.combat {
        return vec![];
    }
    v.strip
        .ids
        .iter()
        .enumerate()
        .filter_map(|(i, k)| {
            let t = v.plan.targets.iter().find(|t| Some(&t.id) == k.as_ref())?;
            let (note, color) = match v.strip.gold {
                Some(g) if g < t.price => (format!("差{}金", t.price - g), 0xd0dce3),
                Some(g) if (g / 10).min(5) > ((g - t.price) / 10).min(5) => {
                    ("掉息".into(), 0xffb275)
                }
                Some(_) => (
                    String::new(),
                    if t.priority { accent(&v.theme) } else { MINT },
                ),
                None => (format!("{}费", t.price), 0xd0dce3),
            };
            Some(Mark {
                center: v
                    .strip
                    .rail
                    .map_or_else(|| center(v.strip.pc, i), |r| r.centers[i]),
                note,
                color,
                priority: t.priority,
            })
        })
        .collect()
}
#[derive(Default)]
struct Windows {
    art: wing::Art,
    top: Layer,
    shop: Layer,
    field: Layer,
    anchor: Option<crate::panel::Anchor>,
    last: Option<(View, i32, i32)>,
}
impl Windows {
    fn with_icons(dir: std::path::PathBuf) -> Self {
        Self {
            art: wing::Art::new(dir),
            ..Self::default()
        }
    }
    fn visible(&self) -> bool {
        self.last.is_some()
    }
    fn hide(&mut self) {
        self.top.hide();
        self.shop.hide();
        self.field.hide();
        self.anchor = None;
        self.last = None;
    }
    fn present(&mut self, v: &View) -> anyhow::Result<()> {
        let game = HWND(v.hwnd as _);
        let mut pid = 0;
        let mut pos = POINT::default();
        let mut client = RECT::default();
        unsafe {
            GetWindowThreadProcessId(game, Some(&mut pid));
            anyhow::ensure!(
                pid != 0
                    && pid == v.pid
                    && GetForegroundWindow() == game
                    && !IsIconic(game).as_bool()
                    && IsWindowVisible(game).as_bool(),
                "非前台对局"
            );
            GetClientRect(game, &mut client)?;
            ClientToScreen(game, &mut pos).ok()?;
        }
        self.at(v, pos, client.right, client.bottom)
    }
    fn at(&mut self, v: &View, pos: POINT, w: i32, h: i32) -> anyhow::Result<()> {
        anyhow::ensure!(
            w >= 640 && h >= 360 && w as usize == v.width && h as usize == v.height,
            "等待新尺寸"
        );
        if self
            .last
            .as_ref()
            .is_some_and(|(old, x, y)| old == v && *x == pos.x && *y == pos.y)
        {
            return Ok(());
        }
        let f = (h / 63).clamp(13, 32);

        let prior = self
            .last
            .as_ref()
            .filter(|(old, x, y)| {
                *x == pos.x
                    && *y == pos.y
                    && old.width == v.width
                    && old.height == v.height
                    && old.theme == v.theme
                    && old.combat == v.combat
            })
            .map(|(old, ..)| old);
        // Shop bursts never repaint the larger transparent position layer.
        if v.combat || v.plan.hints.is_empty() {
            self.field.hide();
        } else if !prior.is_some_and(|old| old.plan.hints == v.plan.hints) {
            // A single carry or bench tag should only allocate a label-sized layer.
            let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
            for hint in &v.plan.hints {
                let x = w * hint.x / 1000;
                let y = h * hint.y / 1000;
                left = left.min(x - 3 * f);
                top = top.min(y - f);
                right = right.max(x + 3 * f);
                bottom = bottom.max(y + f);
            }
            self.field.update(
                pos.x + left,
                pos.y + top,
                right - left,
                bottom - top,
                |canvas| {
                    for hint in &v.plan.hints {
                        let x = w * hint.x / 1000 - left;
                        let y = h * hint.y / 1000 - top;
                        paint_hint(canvas, x as f32, y as f32, f as f32, w, hint, &v.theme);
                    }
                },
            )?;
        }
        if !prior.is_some_and(|old| {
            old.strip.pc == v.strip.pc
                && (v.strip.pc || old.plan.round == v.plan.round)
                && old.plan.heading == v.plan.heading
                && old.plan.traits == v.plan.traits
                && old.plan.from_task == v.plan.from_task
                && old.plan.season == v.plan.season
                && old.plan.focus == v.plan.focus
                && old.plan.transfer == v.plan.transfer
                && old.plan.watch == v.plan.watch
                && old.plan.ai == v.plan.ai
                && old.plan.step == v.plan.step
        }) {
            if let Some(caption) = Caption::new(v, w, f) {
                // Sit alongside the native PC stage rail, clear of the
                // announcement banner below and the controls on the right.
                let (x, y) = if v.strip.pc && w * 22 / 100 >= caption.width {
                    (
                        w * 1648 / 2560,
                        (h * 29 / 1440).max(h * 52 / 1000 - caption.height / 2),
                    )
                } else {
                    (w * 831 / 1000 - caption.width, h * 87 / 1000)
                };
                self.top.update(
                    pos.x + x,
                    pos.y + y,
                    caption.width,
                    caption.height,
                    |canvas| caption.paint(canvas, v, &mut self.art),
                )?;
                self.anchor = (!v.plan.heading.trim().is_empty()).then_some(crate::panel::Anchor {
                    x: pos.x + x,
                    y: pos.y + y,
                    width: caption.width,
                    height: caption.height,
                });
            } else {
                self.anchor = None;
                self.top.hide();
            }
        }
        if !prior.is_some_and(|old| old.strip == v.strip && old.plan.targets == v.plan.targets) {
            let list = marks(v);
            if list.is_empty() {
                self.shop.hide();
            } else if !prior
                .is_some_and(|old| shop_top(old, h, f) == shop_top(v, h, f) && marks(old) == list)
            {
                // A gold change or unrelated roll can leave every painted badge unchanged.
                let y = shop_top(v, h, f);
                self.shop.update(
                    pos.x + w / 5,
                    pos.y + y,
                    w * 7 / 10,
                    shop_height(f),
                    |canvas| paint_shop(canvas, w, f as f32, &list),
                )?;
            }
        }
        self.last = Some((v.clone(), pos.x, pos.y));
        Ok(())
    }
}
#[derive(Default)]
struct Layer {
    hwnd: HWND,
    #[cfg(any(test, feature = "smoke"))]
    pixels: Option<image::RgbaImage>,
}
impl Drop for Layer {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
impl Layer {
    fn hide(&self) {
        unsafe {
            if !self.hwnd.0.is_null() && IsWindowVisible(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    fn update(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        draw: impl FnOnce(&mut Canvas),
    ) -> anyhow::Result<()> {
        unsafe {
            if self.hwnd.0.is_null() {
                self.hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                    w!("STATIC"),
                    w!("金铲铲搭子 · 局内提示"),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )?;
            }
            let mut canvas = Canvas::new(w, h)?;
            draw(&mut canvas);
            #[cfg(any(test, feature = "smoke"))]
            {
                self.pixels = Some(canvas.image());
            }
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w, cy: h }),
                Some(canvas.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                }),
                ULW_ALPHA,
            )?;
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }
}
// Only the smoke fixture and the in-process drawing surfaces are saved.
// We never request a screen DC capture or simulate any input.
#[cfg(feature = "smoke")]
pub fn smoke(
    hwnd: usize,
    f: &crate::reader::Frame,
    mut b: image::RgbaImage,
    dir: &std::path::Path,
) -> anyhow::Result<Value> {
    let mut bars = Windows::default();
    let plan = Plan {
        title: "五杀摇滚".into(),
        heading: "已锁定 · 五杀摇滚".into(),
        traits: None,
        from_task: false,
        season: 19,
        focus: Focus::default(),
        transfer: false,
        watch: String::new(),
        round: "4-2".into(),
        hints: vec![
            Hint {
                x: 378,
                y: 420,
                label: "凯尔".into(),
                key: true,
            },
            Hint {
                x: 261,
                y: 762,
                label: "上场".into(),
                key: true,
            },
        ],
        step: "先补两星前排  ·  升一级约 24 金".into(),
        ai: String::new(),
        targets: [("4558", 4), ("2557", 2)]
            .map(|(id, price)| Target {
                recruit: false,
                name: String::new(),
                id: id.into(),
                price,
                priority: id == "4558",
            })
            .into(),
    };
    let v = View {
        hwnd: hwnd as isize,
        pid: std::process::id(),
        width: f.width,
        height: f.height,
        strip: f.strip.clone(),
        combat: false,
        theme: "amber".into(),
        plan,
    };
    let mut origin = POINT::default();
    let game = HWND(hwnd as _);
    let before = unsafe { GetForegroundWindow() };
    unsafe {
        ClientToScreen(game, &mut origin).ok()?;
    }
    if before == game {
        bars.present(&v)?;
    } else {
        // Headless or unfocused test runner. Exercise the same native windows
        // offscreen without putting anything over another application.
        origin = POINT {
            x: -30000,
            y: -30000,
        };
        bars.at(&v, origin, f.width as i32, f.height as i32)?;
    }
    let mut pass = true;
    let mut aligned = false;
    let mut hits = 0;
    for layer in [&bars.top, &bars.shop, &bars.field] {
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(layer.hwnd, &mut rect)?;
            let flags = GetWindowLongW(layer.hwnd, GWL_EXSTYLE) as u32;
            let required =
                (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0;
            pass &= flags & required == required;
            let under = WindowFromPoint(POINT {
                x: rect.left + (rect.right - rect.left) / 2,
                y: rect.top + 12,
            });
            pass &= under != bars.top.hwnd && under != bars.shop.hwnd && under != bars.field.hwnd;
            hits += usize::from(under == game || IsChild(game, under).as_bool());
        }
        if layer.hwnd == bars.shop.hwnd {
            aligned = rect.left - origin.x == 512
                && rect.bottom - origin.y == 1238
                && (rect.right - rect.left) == 1792;
        }
        let image = layer
            .pixels
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("浮层没有绘制"))?;
        image::imageops::overlay(
            &mut b,
            image,
            (rect.left - origin.x) as i64,
            (rect.top - origin.y) as i64,
        );
    }
    let plate = bars.top.pixels.as_ref().unwrap();
    let blended = plate.pixels().any(|px| (8..245).contains(&px.0[3]));
    let caption = plate.dimensions();
    let wings = [0, caption.0 - 1]
        .into_iter()
        .all(|x| plate.get_pixel(x, 0)[3] == 0 && plate.get_pixel(x, caption.1 - 1)[3] == 0)
        && [15, 61, 131, 410]
            .into_iter()
            .all(|x| plate.get_pixel(x, if x == 15 { 30 } else { 57 })[3] > 200);
    let robot = plate
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            (85..101).contains(x) && (20..28).contains(y) && p[1] > 215 && p[2] > 215 && p[3] > 200
        })
        .count();
    let emblem = plate
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            (17..105).contains(x)
                && y.abs_diff(caption.1 / 2) < 18
                && p[0] > 200
                && p[1] > 130
                && p[2] < 180
                && p[3] > 200
        })
        .count();
    let shop_height = bars.shop.pixels.as_ref().unwrap().height();
    let same = before == unsafe { GetForegroundWindow() };
    bars.hide();
    let hidden = unsafe {
        !IsWindowVisible(bars.top.hwnd).as_bool()
            && !IsWindowVisible(bars.shop.hwnd).as_bool()
            && !IsWindowVisible(bars.field.hwnd).as_bool()
    };
    b.save(dir.join("hud.png"))?;
    Ok(
        serde_json::json!({"fonts":canvas::available(),"aligned":aligned,"mousePass":pass,"noActivate":same,"hidden":hidden,"blended":blended,"wings":wings,"robot":robot,"emblem":emblem,"caption":caption,"shopHeight":shop_height,
      "foreground":before==game,"hitTest":hits,"centers":marks(&v).iter().map(|v|v.center).collect::<Vec<_>>()}),
    )
}

#[cfg(test)]
pub(crate) fn preview_pc(
    frame: &crate::reader::Frame,
    mut img: image::RgbaImage,
    path: &std::path::Path,
) -> anyhow::Result<()> {
    let mut v = View {
        width: frame.width,
        height: frame.height,
        strip: frame.strip.clone(),
        combat: frame.combat,
        ..Default::default()
    };
    v.plan.round = frame.round.clone().unwrap_or_default();
    // Synthetic coaching target, actual PC shop IDs, gold and physical slots.
    v.plan.season = 19;
    if frame.combat {
        v.plan.heading = "战斗中 · 下轮计划".into();
        v.plan.step = "下轮 · 先看对手站位".into();
    } else {
        if let Some(piece) = frame.pieces.iter().find(|p| p.slot.is_some()) {
            v.plan.hints.push(Hint {
                x: i32::from(piece.x),
                y: (i32::from(piece.y) + 109).min(763),
                label: "上场".into(),
                key: true,
            });
        }
        for (id, name, price, priority) in [
            ("5564", "崔斯特", 5, true),
            ("3559", "卡莎", 3, true),
            ("2554", "", 2, false),
            ("4550", "", 4, false),
            ("4554", "", 4, true),
        ] {
            v.plan.targets.push(Target {
                name: name.into(),
                id: id.into(),
                price,
                priority,
                recruit: true,
            });
        }
        v.plan.heading = "卡奇丽 95 · 主力来牌".into();
        v.plan.show_offer(None, &v.strip);
        assert!(v.plan.focus.offer.is_some());
    }
    let mut hud = Windows::with_icons(path.parent().unwrap().join("sync-test/img"));
    let origin = POINT {
        x: -30000,
        y: -30000,
    };
    hud.at(&v, origin, frame.width as i32, frame.height as i32)?;
    let list = marks(&v);
    assert_eq!(list.is_empty(), frame.combat);
    for layer in [&hud.top, &hud.shop, &hud.field] {
        if layer.hwnd.0.is_null() {
            continue;
        }
        let mut rect = RECT::default();
        unsafe { GetWindowRect(layer.hwnd, &mut rect)? };
        if layer.hwnd == hud.shop.hwnd {
            assert!(rect.bottom - origin.y <= v.strip.rail.unwrap().top);
        } else if layer.hwnd == hud.top.hwnd && frame.width == 2560 && frame.height == 1440 {
            assert_eq!((rect.left - origin.x, rect.top - origin.y), (1648, 29));
            assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (480, 114));
        }
        image::imageops::overlay(
            &mut img,
            layer.pixels.as_ref().unwrap(),
            (rect.left - origin.x) as i64,
            (rect.top - origin.y) as i64,
        );
    }
    hud.hide();
    img.save(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_plan_cannot_restore_an_expired_recommendation() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true}));
        let mut strip = Strip::default();
        strip.ids[0] = Some("4558".into());
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 600);
        let old = serde_json::json!({"serial":serial,"title":"五杀摇滚","ai":"拿下凯尔",
            "targets":[{"id":"4558","name":"凯尔","price":4}]});
        hud.targets(&old);
        assert_eq!(hud.state.lock().unwrap().view.plan.ai, "拿下凯尔");
        strip.ids[0] = None;
        hud.publish((1, 2), (2560, 1440), strip, false, 600);
        hud.targets(&old);
        assert!(hud.state.lock().unwrap().view.plan.ai.is_empty());
        hud.reset();
        hud.targets(&old);
        assert!(hud.state.lock().unwrap().view.plan.title.is_empty());
        hud.configure(&serde_json::json!({"enabled":false}));
        assert!(!hud.fast());
    }
    #[test]
    fn local_strip_needs_a_current_board_and_yields_to_the_coach() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let serial = hud.publish((1, 2), (2560, 1440), Strip::default(), false, 2500);
        let mut f = crate::reader::Frame {
            matched: true,
            scout: true,
            ..Default::default()
        };
        f.economy.level = Some(8);
        f.economy.xp = Some([28, 68]);
        hud.prime(serial, &f);
        assert!(hud.state.lock().unwrap().view.plan.heading.is_empty());
        f.scout = false;
        hud.prime(serial, &f);
        assert_eq!(
            hud.state.lock().unwrap().view.plan.step,
            "8 级 · 升级还差 40 经验"
        );
        hud.targets(&serde_json::json!({"serial":serial,"title":"已选择","step":"攒钱升 9"}));
        hud.prime(serial, &f);
        assert_eq!(hud.state.lock().unwrap().view.plan.step, "攒钱升 9");
        hud.reset();
        hud.prime(serial, &f);
        assert!(hud.state.lock().unwrap().view.plan.heading.is_empty());
    }
    #[test]
    fn fast_shop_summarizes_the_current_slot_without_reusing_old_actions() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut strip = Strip {
            pc: true,
            gold: Some(2),
            ..Default::default()
        };
        let publish = |strip: &Strip| hud.publish((1, 2), (2560, 1440), strip.clone(), false, 1100);
        let serial = publish(&strip);
        let targets = serde_json::json!({"serial":serial,"title":"阵容","heading":"解锁组","ai":"旧动作",
            "targets":[{"id":"3558","price":3,"name":"奎桑提","priority":true,"recruit":true},{"id":"1562","price":1,"name":"芸阿娜","recruit":true}]});
        hud.targets(&targets);
        let plan = || hud.state.lock().unwrap().view.plan.clone();
        strip.ids[2] = Some("3558".into());
        publish(&strip);
        assert_eq!(plan().step, "奎桑提");
        assert_eq!(
            plan().focus.offer.unwrap(),
            Offer {
                slots: 4,
                note: "差 1 金".into(),
                buy: false
            }
        );
        strip.ids[4] = Some("1562".into());
        publish(&strip);
        assert_eq!(plan().step, "拿芸阿娜");
        assert_eq!(plan().focus.portrait, "1562");
        assert_eq!(plan().focus.offer.unwrap().slots, 16);
        strip.gold = Some(21);
        strip.ids[3] = Some("3558".into());
        publish(&strip);
        assert_eq!(plan().step, "奎桑提");
        assert_eq!(
            plan().focus.offer.unwrap(),
            Offer {
                slots: 12,
                note: "3金 · 掉息".into(),
                buy: false
            }
        );
        strip.gold = None;
        publish(&strip);
        assert!(plan().focus.offer.unwrap().note.ends_with("核对金币"));
        assert!(!plan().step.starts_with('拿'));
        strip.ids.fill(None);
        publish(&strip);
        hud.targets(&targets);
        assert!(plan().step.is_empty() && plan().ai.is_empty());
        assert_eq!(plan().focus, Focus::default());
    }
    #[test]
    fn full_read_uses_the_selected_offer_and_rejects_a_vanished_slot() {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true}));
        let mut strip = Strip {
            pc: true,
            gold: Some(60),
            ..Default::default()
        };
        strip.ids[0] = Some("3558".into());
        strip.ids[3] = Some("5564".into());
        strip.ids[4] = Some("5564".into());
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 1200);
        let mut msg = serde_json::json!({"serial":serial,"title":"卡奇丽95","heading":"已锁定 · 卡奇丽95",
            "season":19,"shopHero":"5564","ai":"拿下崔斯特 · 5 金","targets":[
            {"id":"3558","name":"奎桑提","price":3,"priority":true},
            {"id":"5564","name":"崔斯特","price":5,"recruit":true}]});
        let plan = || hud.state.lock().unwrap().view.plan.clone();
        hud.targets(&msg);
        assert_eq!(plan().step, "拿崔斯特");
        assert_eq!(plan().focus.offer.unwrap().slots, 0b11000);
        strip.ids[3] = None;
        strip.ids[4] = None;
        msg["serial"] = hud.publish((1, 2), (2560, 1440), strip, false, 1200).into();
        // A watched unit alone never becomes a buy recommendation.
        assert_eq!(plan().step, "奎桑提");
        assert!(!plan().focus.offer.unwrap().buy);
        hud.targets(&msg);
        assert!(plan().step.is_empty() && plan().ai.is_empty() && plan().focus.offer.is_none());
    }
    #[test]
    fn coach_plate_keeps_only_the_watch_list_across_a_shop_change() -> anyhow::Result<()> {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true}));
        let mut strip = Strip {
            pc: true,
            ..Default::default()
        };
        strip.ids[0] = Some("3558".into());
        let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 2650);
        let heading = "史密奇 · 凑齐羁绊";
        let msg = serde_json::json!({"serial":serial,"title":"卡奇丽95","heading":heading,"traitCount":8,"transfer":true,"portrait":"3558","season":19,
            "step":"上奎桑提，补心之钢","ai":"拿下奎桑提 · 3 金","watch":"留意 · 奎桑提、布隆",
            "hints":[{"x":465,"y":726,"label":"上场"}]});
        hud.targets(&msg);
        for refreshed in [false, true] {
            if refreshed {
                strip.ids[0] = None;
                hud.publish((1, 2), (2560, 1440), strip.clone(), false, 1300);
                hud.targets(&msg);
            }
            let v = hud.state.lock().unwrap().view.clone();
            assert_eq!(v.plan.heading, heading);
            assert_eq!(v.plan.traits, Some(8));
            assert_eq!(v.plan.ai.is_empty(), refreshed);
            assert_eq!(v.plan.focus.portrait, if refreshed { "" } else { "3558" });
            assert_eq!(v.plan.transfer, !refreshed);
            assert_eq!(v.plan.step.is_empty(), refreshed);
            assert_eq!(v.plan.hints.is_empty(), refreshed);
            assert!(v.plan.watch.starts_with("留意"));
            let plate = Caption::new(&v, 2560, 22).unwrap();
            assert!(plate.width == 480 && plate.height == 114);
            let mut canvas = Canvas::new(plate.width, plate.height)?;
            plate.paint(&mut canvas, &v, &mut wing::Art::default());
        }
        hud.publish((2, 3), (2560, 1440), strip, false, 1300);
        assert!(hud.state.lock().unwrap().view.plan.heading.is_empty());
        Ok(())
    }
    #[test]
    fn current_task_preserves_source_and_renders_changes_at_game_scale() -> anyhow::Result<()> {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let mut v = View::default();
            v.strip.pc = true;
            v.plan.heading = "史密奇 · 8 级 → 9 级".into();
            v.plan.traits = Some(6);
            v.plan.step = "下吉格斯，上梅尔".into();
            v.plan.transfer = true;
            let render = |v: &View| -> anyhow::Result<_> {
                let cap = Caption::new(v, w, (h / 63).clamp(13, 32)).unwrap();
                assert!(cap.width <= w * 22 / 100 && cap.height <= h / 10);
                let mut c = Canvas::new(cap.width, cap.height)?;
                cap.paint(&mut c, v, &mut wing::Art::default());
                Ok(c.image())
            };
            let six = render(&v)?;
            assert_eq!(six.get_pixel(0, 0)[3], 0);
            assert!(six.pixels().any(|p| p.0 == [170, 247, 220, 255]));
            v.plan.traits = Some(7);
            let seven = render(&v)?;
            v.plan.from_task = true;
            assert_ne!(seven, render(&v)?);
            assert_eq!(six.dimensions(), seven.dimensions());
            assert_ne!(six, seven);
            v.plan.heading = "史密奇 · 等结算".into();
            v.plan.from_task = true;
            v.plan.traits = Some(9);
            v.plan.transfer = false;
            v.plan.step = "保持阵容打一轮，留 5 金".into();
            let full = render(&v)?;
            assert!(!full.pixels().any(|p| p.0 == [170, 247, 220, 255]));
            v.plan.heading = "已锁定 · 很长的自定义阵容标题用于检查截断边界".into();
            v.plan.traits = None;
            v.plan.ai = "下轮先上前排，核对任务栏进度和剩余金币，然后按商店实际来牌补齐羁绊".into();
            let _ = render(&v)?;
        }
        Ok(())
    }

    #[test]
    fn toggling_overlay_requires_current_targets_and_preserves_slow_mode() {
        let hud = Hub::default();
        let on = serde_json::json!({"enabled":true,"fast":false});
        assert!(hud.configure(&on));
        let publish = || hud.publish((1, 2), (2560, 1440), Strip::default(), false, 900);
        let serial = publish();
        let old = serde_json::json!({"serial":serial,"title":"五杀摇滚","step":"先买凯尔"});
        hud.targets(&old);
        assert!(!hud.configure(&on));
        assert_eq!(hud.state.lock().unwrap().view.plan.step, "先买凯尔");
        assert!(!hud.configure(&serde_json::json!({"enabled":false,"fast":false})));
        publish();
        assert!(hud.state.lock().unwrap().until.is_none());
        assert!(hud.configure(&on));
        assert!(!hud.fast());
        hud.targets(&old);
        assert!(hud.state.lock().unwrap().view.plan.title.is_empty());
        let fresh = publish();
        assert_ne!(fresh, serial);
        hud.targets(&serde_json::json!({"serial":fresh,"title":"五杀摇滚","step":"留金币"}));
        assert_eq!(hud.state.lock().unwrap().view.plan.step, "留金币");
    }
    #[test]
    fn draw_during_shop_transition() -> anyhow::Result<()> {
        let hud = Hub::default();
        hud.configure(&serde_json::json!({"enabled":true,"fast":true}));
        let mut strip = Strip::default();
        let mut last = 0;
        assert_eq!(label("  ", 22., Face::Action, 500.).width(), 0.);
        for i in 0..100 {
            strip.ids[1] = if i % 2 == 0 {
                Some("4558".into())
            } else {
                None
            };
            let serial = hud.publish((1, 2), (2560, 1440), strip.clone(), false, 800);
            if i != 0 {
                hud.targets(&serde_json::json!({"serial":last,"title":"旧计划","step":"过期"}));
                let pending = hud.state.lock().unwrap().view.clone();
                assert_eq!(pending.plan.title, "五杀摇滚");
                assert!(pending.plan.ai.is_empty() && pending.plan.step.is_empty());
                assert!(Caption::new(&pending, 2560, 22).is_none());
            }
            hud.targets(&serde_json::json!({"serial":serial,"title":"五杀摇滚","step":"补前排","ai":"拿凯尔"}));
            let ready = hud.state.lock().unwrap().view.clone();
            let caption = Caption::new(&ready, 2560, 22).unwrap();
            assert!(caption.width < 150 && caption.height <= 44);
            let mut c = Canvas::new(caption.width, caption.height)?;
            caption.paint(&mut c, &ready, &mut wing::Art::default());
            last = serial;
        }
        Ok(())
    }
    #[test]
    fn transparent_shop_does_not_cover_portraits() -> anyhow::Result<()> {
        for (w, h) in [(640, 360), (1694, 953), (2560, 1440), (3840, 2160)] {
            for pc in [true, false] {
                let mut view = View::default();
                view.strip.pc = pc;
                view.strip.gold = Some(43);
                view.strip.ids = std::array::from_fn(|_| Some("4".into()));
                view.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id: "4".into(),
                    price: 4,
                    priority: true,
                });
                let sh = h - shop_top(&view, h, (h / 63).clamp(13, 32));
                let mut c = Canvas::new(w * 7 / 10, sh)?;
                let list = marks(&view);
                paint_shop(&mut c, w, (h / 63).clamp(13, 32) as f32, &list);
                let im = c.image();
                let max_height = shop_height((h / 63).clamp(13, 32)) as usize;
                assert!(im.rows().skip(max_height).flatten().all(|p| p.0[3] == 0));
                for m in list {
                    let x = (w * m.center as i32 / 1000 - w / 5) as u32;
                    assert_eq!(im.get_pixel(x, sh as u32 / 2).0[3], 0);
                    assert!(im
                        .rows()
                        .any(|row| row.into_iter().nth(x as usize).unwrap().0[3] > 180));
                }
            }
        }
        Ok(())
    }

    // Public PC crops reconstructed onto a test canvas, not full screenshots.
    #[test]
    #[ignore = "requires .work/pc-public-{0,1}.png"]
    fn preview_pc_shop() -> anyhow::Result<()> {
        let work = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work");
        let mut found = false;
        for source in ["pc-public-0", "pc-public-1"] {
            let path = work.join(format!("{source}.png"));
            if !path.exists() {
                continue;
            }
            found = true;
            let mut img = image::open(path)?.to_rgba8();
            let (w, h) = img.dimensions();
            let pixels = crate::capture::Pixels {
                width: w as usize,
                height: h as usize,
                data: img.as_raw(),
                stride: w as usize * 4,
                bgra: false,
            };
            let rail = crate::reader::shop::rail::locate(&pixels);
            eprintln!("{source} {w}x{h} {rail:?}");
            {
                let detected = rail.expect("missing PC rail");
                let (top, centers) = if source == "pc-public-0" {
                    (1244, [879, 1150, 1421, 1692, 1963])
                } else {
                    (1238, [914, 1192, 1470, 1748, 2026])
                };
                assert!(detected.top.abs_diff(top) <= 4);
                for (u, x) in detected.centers.into_iter().zip(centers) {
                    assert!((u * w as usize / 1000).abs_diff(x) <= 6);
                }
            }
            let mut v = View {
                width: w as usize,
                height: h as usize,
                strip: Strip {
                    rail,
                    ..Default::default()
                },
                ..Default::default()
            };
            v.strip.pc = true;
            v.strip.gold = Some(if source == "pc-public-0" { 7 } else { 22 });
            v.plan.round = "2-5".into();
            v.plan.heading = "史密奇 · 凑齐羁绊".into();
            v.plan.season = 19;
            v.plan.focus.portrait = "3558".into();
            v.plan.focus.trait_icon = "85000101".into();
            v.plan.traits = Some(8);
            v.plan.step = "上奎桑提，补心之钢".into();
            if source == "pc-public-1" {
                v.plan.heading = "史密奇 · 升九过渡".into();
                v.plan.focus.portrait = "4561".into();
                v.plan.focus.trait_icon.clear();
                v.plan.traits = Some(6);
                v.plan.step = "下吉格斯，上梅尔".into();
                v.plan.transfer = true;
            }
            for (i, price) in [(1, 1), (2, 1), (4, 3)] {
                let id = i.to_string();
                v.strip.ids[i] = Some(id.clone());
                v.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id,
                    price,
                    priority: i == 1,
                });
            }
            let mut hud = Windows::with_icons(work.join("sync-test/img"));
            let origin = POINT {
                x: -30000,
                y: -30000,
            };
            hud.at(&v, origin, w as i32, h as i32)?;
            for layer in [&hud.top, &hud.shop] {
                let mut rect = RECT::default();
                unsafe { GetWindowRect(layer.hwnd, &mut rect)? };
                image::imageops::overlay(
                    &mut img,
                    layer.pixels.as_ref().unwrap(),
                    (rect.left - origin.x) as i64,
                    (rect.top - origin.y) as i64,
                );
            }
            // Keep the transparent HUD separate for checking subpixel edges on
            // both a full client frame and the cropped shop fixtures.
            let top = hud.top.pixels.as_ref().unwrap();
            assert_eq!(top.dimensions(), (480, 114));
            top.save(work.join(format!("hud-{source}-wing.png")))?;
            hud.hide();
            img.save(work.join(format!("hud-{source}.png")))?;
        }
        anyhow::ensure!(found, "缺少 PC 版商店样本");
        Ok(())
    }

    // Draw on the existing fixtures, using real layered windows parked outside the desktop.
    #[test]
    #[ignore = "requires .work reference images"]
    fn preview_hud_2k() -> anyhow::Result<()> {
        let work = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.work");
        for (pc, source) in [(true, "sim"), (false, "board_ingame")] {
            let mut img = image::open(work.join(format!("full-{source}.png")))?.to_rgba8();
            let mut view = View {
                width: 2560,
                height: 1440,
                ..Default::default()
            };
            view.strip.pc = pc;
            view.strip.gold = Some(if pc { 52 } else { 103 });
            view.plan.title = if pc { "五杀摇滚" } else { "黑玫瑰" }.into();
            view.plan.heading = format!("已锁定 · {}", view.plan.title);
            view.plan.round = if pc { "4-2" } else { "3-6" }.into();
            view.plan.ai = if pc {
                "先补两星前排，别掉利息"
            } else {
                "先拿沃里克，下回合升 6 补前排"
            }
            .into();
            view.plan.hints.push(Hint {
                x: 261,
                y: 717,
                label: "上场".into(),
                key: true,
            });
            for (i, price) in [(1, if pc { 4 } else { 2 }), (2, if pc { 2 } else { 3 })] {
                let id = i.to_string();
                view.strip.ids[i] = Some(id.clone());
                view.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id,
                    price,
                    priority: i < 2,
                });
            }
            let mut hud = Windows::default();
            let origin = POINT {
                x: -30000,
                y: -30000,
            };
            hud.at(&view, origin, 2560, 1440)?;
            for layer in [&hud.top, &hud.field, &hud.shop] {
                let mut rect = RECT::default();
                unsafe { GetWindowRect(layer.hwnd, &mut rect)? };
                image::imageops::overlay(
                    &mut img,
                    layer.pixels.as_ref().unwrap(),
                    (rect.left - origin.x) as i64,
                    (rect.top - origin.y) as i64,
                );
            }
            view.plan.ai.clear();
            hud.at(&view, origin, 2560, 1440)?;
            assert!(unsafe { IsWindowVisible(hud.top.hwnd) }.as_bool());
            view.plan.heading.clear();
            hud.at(&view, origin, 2560, 1440)?;
            assert!(!unsafe { IsWindowVisible(hud.top.hwnd) }.as_bool());
            assert!(unsafe { IsWindowVisible(hud.shop.hwnd) }.as_bool());
            hud.hide();
            img.save(work.join(format!("hud-preview-{source}.png")))?;
        }
        Ok(())
    }

    #[test]
    fn budget_notes_are_centered_on_their_shop_slot() -> anyhow::Result<()> {
        let mut v = View::default();
        v.strip.ids[1] = Some("4".into());
        v.plan.targets.push(Target {
            recruit: false,
            name: String::new(),
            id: "4".into(),
            price: 4,
            priority: true,
        });
        for pc in [true, false] {
            v.strip.pc = pc;
            for gold in [Some(1), Some(52), None, Some(62)] {
                v.strip.gold = gold;
                let list = marks(&v);
                let x = (2560 * list[0].center / 1000 - 512) as i32;
                let mut c = Canvas::new(1792, shop_height(22))?;
                paint_shop(&mut c, 2560, 22., &list);
                let img = c.image();
                let mut lit = img
                    .enumerate_pixels()
                    .filter(|(_, _, p)| p.0[0] > 140 && p.0[3] > 150)
                    .map(|(x, _, _)| x as i32);
                let first = lit.next().expect("visible marker");
                let (min, max) = lit.fold((first, first), |(lo, hi), x| (lo.min(x), hi.max(x)));
                assert!(((min + max) / 2 - x).abs() <= 2);
                assert!(max - min < 90);
            }
        }
        Ok(())
    }

    #[test]
    fn primary_badge_is_distinct_without_color() -> anyhow::Result<()> {
        for theme in ["amber", "jade", "violet", "ocean"] {
            for f in [13, 17, 22, 32] {
                let mut v = View {
                    theme: theme.into(),
                    ..Default::default()
                };
                v.strip.pc = true;
                v.plan.step = "先补前排".into();
                v.plan.round = "4-2".into();
                let width = Caption::new(&v, 2560, f).unwrap().width;
                v.plan.round.clear();
                assert_eq!(width, Caption::new(&v, 2560, f).unwrap().width);
                v.strip.gold = Some(62);
                v.strip.ids[2] = Some("1".into());
                v.plan.targets.push(Target {
                    recruit: false,
                    name: String::new(),
                    id: "1".into(),
                    price: 1,
                    priority: false,
                });
                let mut spans = Vec::new();
                for priority in [false, true] {
                    v.plan.targets[0].priority = priority;
                    let mut c = Canvas::new(1792, shop_height(f))?;
                    let list = marks(&v);
                    paint_shop(&mut c, 2560, f as f32, &list);
                    let img = c.image();
                    let mut xs = img
                        .enumerate_pixels()
                        .filter(|(_, _, p)| p[3] > 180)
                        .map(|(x, _, _)| x);
                    let x = xs.next().unwrap();
                    let (l, r) = xs.fold((x, x), |(a, b), x| (a.min(x), b.max(x)));
                    spans.push(r - l);
                    assert!(img.rows().next().unwrap().all(|p| p[3] < 125));
                    v.strip.gold = Some(63);
                    assert_eq!(marks(&v), list);
                }
                assert!(spans[1] > 2 * spans[0]);
            }
        }
        Ok(())
    }

    #[test]
    fn duplicates_interest_and_combat() {
        let mut v = View::default();
        v.strip.ids[1] = Some("4".into());
        v.strip.ids[4] = Some("4".into());
        v.plan.targets.push(Target {
            recruit: false,
            name: String::new(),
            id: "4".into(),
            price: 4,
            priority: true,
        });
        v.strip.gold = Some(52);
        assert_eq!(marks(&v).len(), 2);
        assert!(marks(&v)[0].note.contains("掉息"));
        v.strip.gold = Some(1);
        assert!(marks(&v)[1].note.contains("差3金"));
        v.strip.gold = None;
        assert_eq!(marks(&v)[0].note, "4费");
        v.strip.gold = Some(57);
        assert!(marks(&v)[0].note.is_empty());
        v.combat = true;
        assert!(marks(&v).is_empty());
    }
}
