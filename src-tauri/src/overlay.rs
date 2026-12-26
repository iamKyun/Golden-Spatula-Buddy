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
    id: String,
    name: String,
    price: u16,
    priority: bool,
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
    pub fn launch(&self) {
        let (tx, rx) = sync_channel(1);
        if self.wake.set(tx).is_err() {
            return;
        }
        let state = self.state.clone();
        std::thread::spawn(move || {
            crate::low_priority();
            let mut hud = Windows::default();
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
                if let Some(v) = view.filter(|v| !v.plan.title.is_empty()) {
                    if hud.present(&v).is_ok() {
                        continue;
                    }
                }
                hud.hide();
            }
        });
    }
    fn signal(&self) {
        if let Some(tx) = self.wake.get() {
            let _ = tx.try_send(());
        }
    }
    pub fn configure(&self, v: &Value) {
        let mut s = self.state.lock().unwrap();
        s.enabled = v["enabled"] == true;
        s.fast = v["fast"] != false;
        s.view.theme = short(&v["theme"], 12);
        if !s.enabled {
            s.until = None;
        }
        self.signal();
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
    pub fn targets(&self, v: &Value) {
        let mut s = self.state.lock().unwrap();
        if v["serial"].as_u64() != Some(s.serial) {
            return;
        }
        s.view.plan = Plan {
            title: short(&v["title"], 26),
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
                .take(24)
                .filter_map(|t| {
                    let id = short(&t["id"], 18);
                    let price = t["price"].as_u64()?;
                    (crate::data::valid_id(&id) && (1..=99).contains(&price)).then(|| Target {
                        id,
                        name: short(&t["name"], 12),
                        price: price as u16,
                        priority: t["priority"] == true,
                    })
                })
                .collect(),
        };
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
        if s.view.strip != strip || s.view.combat != combat || s.view.hwnd != game.0 {
            s.serial = s.serial.wrapping_add(1);
            s.view.plan.ai.clear();
            s.view.plan.step.clear();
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

const KEY: COLORREF = COLORREF(0x010001);
const INK: COLORREF = COLORREF(0x281b0e);
const PALE: COLORREF = COLORREF(0xeff8ff);
const GRAY: COLORREF = COLORREF(0xc6b6a6);
const MINT: COLORREF = COLORREF(0xbedf5e);
fn accent(theme: &str) -> COLORREF {
    COLORREF(match theme {
        "jade" => 0xb5e679,
        "violet" => 0xf9b6d8,
        "ocean" => 0xffcf7b,
        _ => 0x69cfff,
    })
}
fn marks(v: &View) -> Vec<(usize, String, COLORREF)> {
    if v.combat {
        return vec![];
    }
    v.strip
        .ids
        .iter()
        .enumerate()
        .filter_map(|(i, k)| {
            let t = v.plan.targets.iter().find(|t| Some(&t.id) == k.as_ref())?;
            let (label, c) = match v.strip.gold {
                Some(g) if g < t.price => (format!("{}  差{}金", t.name, t.price - g), GRAY),
                Some(g) if (g / 10).min(5) > ((g - t.price) / 10).min(5) => {
                    (format!("{}  掉息", t.name), accent(&v.theme))
                }
                Some(_) => (
                    format!("{}  {}金", t.name, t.price),
                    if t.priority { accent(&v.theme) } else { MINT },
                ),
                None => (format!("{}  {}费", t.name, t.price), GRAY),
            };
            Some((center(v.strip.pc, i), label, c))
        })
        .collect()
}
#[derive(Default)]
struct Windows {
    top: Layer,
    shop: Layer,
    field: Layer,
    last: Option<(View, i32, i32)>,
}
impl Windows {
    fn visible(&self) -> bool {
        self.last.is_some()
    }
    fn hide(&mut self) {
        self.top.hide();
        self.shop.hide();
        self.field.hide();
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
        let tw = (w * 238 / 1000).max(f * 13);
        let th = f * 3 + 10;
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
            let left = w * 18 / 100;
            let top = h * 30 / 100;
            self.field.update(
                pos.x + left,
                pos.y + top,
                w * 66 / 100,
                h / 2,
                |dc| unsafe {
                    for hint in &v.plan.hints {
                        let x = w * hint.x / 1000 - left;
                        let y = h * hint.y / 1000 - top;
                        let half = (w * 26 / 1000).min(f * 3);
                        let rect = RECT {
                            left: x - half,
                            right: x + half,
                            top: y - f * 3 / 4,
                            bottom: y + f * 3 / 4,
                        };
                        let color = if hint.key { accent(&v.theme) } else { MINT };
                        panel(dc, rect, color, true, 1);
                        text(dc, rect, &hint.label, color, (f * 4 / 5).max(11), true);
                    }
                },
            )?;
        }
        if !prior.is_some_and(|old| {
            old.plan.title == v.plan.title
                && old.plan.ai == v.plan.ai
                && old.plan.step == v.plan.step
        }) {
            self.top.update(
                pos.x + w * 855 / 1000 - tw,
                pos.y + h * 87 / 1000,
                tw,
                th,
                |dc| unsafe { paint_top(dc, tw, th, f, v) },
            )?;
        }
        let list = marks(v);
        if list.is_empty() {
            self.shop.hide();
        } else {
            let y = if v.strip.pc { 845 } else { 810 };
            let y = h * y / 1000;
            let sh = h - y;
            self.shop
                .update(pos.x + w / 5, pos.y + y, w * 7 / 10, sh, |dc| unsafe {
                    paint_shop(dc, w, sh, f, v, &list)
                })?;
        }
        self.last = Some((v.clone(), pos.x, pos.y));
        Ok(())
    }
}
#[derive(Default)]
struct Layer {
    hwnd: HWND,
    #[cfg(feature = "smoke")]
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
        draw: impl FnOnce(HDC),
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
            let canvas = Canvas::new(w, h)?;
            draw(canvas.dc);
            #[cfg(feature = "smoke")]
            {
                self.pixels = Some(canvas.image(w, h)?);
            }
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w, cy: h }),
                Some(canvas.dc),
                Some(&POINT::default()),
                KEY,
                None,
                ULW_COLORKEY,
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
struct Canvas {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
}
impl Canvas {
    unsafe fn new(w: i32, h: i32) -> anyhow::Result<Self> {
        let screen = GetDC(None);
        anyhow::ensure!(!screen.is_invalid(), "无法创建绘制表面");
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let _ = ReleaseDC(None, screen);
        if dc.is_invalid() || bmp.is_invalid() {
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bmp.into());
            anyhow::bail!("无法创建浮层");
        }
        let old = SelectObject(dc, bmp.into());
        let brush = CreateSolidBrush(KEY);
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            brush,
        );
        let _ = DeleteObject(brush.into());
        SetBkMode(dc, TRANSPARENT);
        Ok(Self { dc, bmp, old })
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
unsafe fn panel(dc: HDC, r: RECT, c: COLORREF, fill: bool, line: i32) {
    let brush = CreateSolidBrush(if fill { INK } else { KEY });
    let pen = CreatePen(PS_SOLID, line, c);
    let b = SelectObject(dc, brush.into());
    let p = SelectObject(dc, pen.into());
    let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, 14, 14);
    SelectObject(dc, b);
    SelectObject(dc, p);
    let _ = DeleteObject(brush.into());
    let _ = DeleteObject(pen.into());
}
unsafe fn text(dc: HDC, mut rect: RECT, s: &str, c: COLORREF, f: i32, center: bool) {
    let font = CreateFontW(
        -f,
        0,
        0,
        0,
        650,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        0,
        w!("Microsoft YaHei UI"),
    );
    let old = SelectObject(dc, font.into());
    SetTextColor(dc, c);
    let format = DT_SINGLELINE
        | DT_VCENTER
        | DT_NOPREFIX
        | DT_END_ELLIPSIS
        | if center { DT_CENTER } else { DT_LEFT };
    DrawTextW(
        dc,
        &mut s.encode_utf16().collect::<Vec<_>>(),
        &mut rect,
        format,
    );
    SelectObject(dc, old);
    let _ = DeleteObject(font.into());
}
unsafe fn paint_top(dc: HDC, w: i32, h: i32, f: i32, v: &View) {
    let c = accent(&v.theme);
    panel(
        dc,
        RECT {
            left: 1,
            top: 1,
            right: w - 1,
            bottom: h - 1,
        },
        c,
        true,
        2,
    );
    let title = format!(
        "◆  {}{}",
        v.plan.title,
        if v.combat { "   ·   战斗" } else { "" }
    );
    text(
        dc,
        RECT {
            left: f * 2 / 3,
            top: 3,
            right: w - 8,
            bottom: h / 2 + 2,
        },
        &title,
        c,
        f,
        false,
    );
    text(
        dc,
        RECT {
            left: f * 2 / 3,
            top: h / 2,
            right: w - 8,
            bottom: h - 4,
        },
        if v.plan.ai.is_empty() {
            &v.plan.step
        } else {
            &v.plan.ai
        },
        PALE,
        f * 9 / 10,
        false,
    );
}
unsafe fn paint_shop(
    dc: HDC,
    w: i32,
    h: i32,
    f: i32,
    v: &View,
    list: &[(usize, String, COLORREF)],
) {
    let radius = w * if v.strip.pc { 50 } else { 58 } / 1000;
    let cap = f + 12;
    for (center, label, c) in list {
        let x = w * (*center as i32) / 1000 - w / 5;
        let r = RECT {
            left: x - radius,
            top: cap / 2,
            right: x + radius,
            bottom: h - 6,
        };
        panel(dc, r, *c, false, (f / 6).max(2));
        let name = RECT {
            top: 2,
            bottom: cap + 2,
            ..r
        };
        panel(dc, name, *c, true, 2);
        text(
            dc,
            RECT {
                left: r.left + 4,
                right: r.right - 4,
                ..name
            },
            label,
            *c,
            f * 9 / 10,
            true,
        );
    }
}

#[cfg(feature = "smoke")]
impl Canvas {
    unsafe fn image(&self, w: i32, h: i32) -> anyhow::Result<image::RgbaImage> {
        let mut raw = vec![0u8; (w * h * 4) as usize];
        let mut spec = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        SelectObject(self.dc, self.old);
        let rows = GetDIBits(
            self.dc,
            self.bmp,
            0,
            h as u32,
            Some(raw.as_mut_ptr().cast()),
            &mut spec,
            DIB_RGB_COLORS,
        );
        SelectObject(self.dc, self.bmp.into());
        anyhow::ensure!(rows == h, "无法读取浮层测试表面");
        for p in raw.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = if p[..3] == [1, 0, 1] { 0 } else { 255 };
        }
        Ok(image::RgbaImage::from_raw(w as u32, h as u32, raw).unwrap())
    }
}

// Only the smoke fixture and the two in-process drawing surfaces are saved.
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
        title: "4-2  ·  五杀摇滚".into(),
        hints: vec![
            Hint {
                x: 378,
                y: 420,
                label: "前排".into(),
                key: false,
            },
            Hint {
                x: 261,
                y: 720,
                label: "保留".into(),
                key: true,
            },
        ],
        step: "先补两星前排  ·  升一级约 24 金".into(),
        ai: String::new(),
        targets: [("4558", "凯尔", 4), ("2557", "卡尔萨斯", 2)]
            .map(|(id, name, price)| Target {
                id: id.into(),
                name: name.into(),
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
                && rect.top - origin.y == 1216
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
    let same = before == unsafe { GetForegroundWindow() };
    bars.hide();
    let hidden = unsafe {
        !IsWindowVisible(bars.top.hwnd).as_bool()
            && !IsWindowVisible(bars.shop.hwnd).as_bool()
            && !IsWindowVisible(bars.field.hwnd).as_bool()
    };
    b.save(dir.join("hud.png"))?;
    Ok(
        serde_json::json!({"aligned":aligned,"mousePass":pass,"noActivate":same,"hidden":hidden,
      "foreground":before==game,"hitTest":hits,"centers":marks(&v).iter().map(|v|v.0).collect::<Vec<_>>()}),
    )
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
    fn duplicates_interest_and_combat() {
        let mut v = View::default();
        v.strip.ids[1] = Some("4".into());
        v.strip.ids[4] = Some("4".into());
        v.plan.targets.push(Target {
            id: "4".into(),
            name: "凯尔".into(),
            price: 4,
            priority: true,
        });
        v.strip.gold = Some(52);
        assert_eq!(marks(&v).len(), 2);
        assert!(marks(&v)[0].1.contains("掉息"));
        v.strip.gold = Some(1);
        assert!(marks(&v)[1].1.contains("差3金"));
        v.combat = true;
        assert!(marks(&v).is_empty());
    }
}
