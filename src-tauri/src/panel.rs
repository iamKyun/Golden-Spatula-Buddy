use crate::{post, StateRef};
use anyhow::Result;
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateEllipticRgn, DeleteObject, SetWindowRgn},
};

/// Physical bounds of the two-line coach caption, never a shop or field layer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Anchor {
    // The robot in wing.rs is drawn at (74, 1) with a 38 x 42 sprite.
    fn badge(self) -> (PhysicalPosition<i32>, i32) {
        let size = (36 * self.width / 480).max(24);
        (
            PhysicalPosition::new(
                self.x + 93 * self.width / 480 - size / 2,
                self.y + 23 * self.height / 114 - size / 2,
            ),
            size,
        )
    }
}

#[derive(Default)]
pub struct Panel {
    normal: Option<(PhysicalPosition<i32>, PhysicalSize<u32>, bool)>,
    small: Option<PhysicalPosition<i32>>,
    coach: Option<PhysicalPosition<i32>>,
    docked: bool,
    open: bool,
    anchor: Option<Anchor>,
    badge: bool,
}
impl Panel {
    pub fn compact(&self) -> bool {
        self.normal.is_some()
    }

    fn remember(&mut self, win: &WebviewWindow) {
        if !self.docked {
            self.small = win.outer_position().ok();
        } else if self.anchor.is_none() {
            self.coach = win.outer_position().ok();
        }
    }

    fn clip(&mut self, win: &WebviewWindow, size: Option<i32>) -> Result<()> {
        if size.is_none() && !self.badge {
            return Ok(());
        }
        let hwnd = HWND(win.hwnd()?.0 as _);
        unsafe {
            let region = size.map(|n| CreateEllipticRgn(0, 0, n + 1, n + 1));
            // Windows takes ownership only after a successful SetWindowRgn.
            if SetWindowRgn(hwnd, region, true) == 0 {
                if let Some(r) = region {
                    let _ = DeleteObject(r.into());
                }
                return Err(std::io::Error::last_os_error().into());
            }
        }
        self.badge = size.is_some();
        Ok(())
    }

    fn place(&mut self, win: &WebviewWindow) -> Result<()> {
        if let Some(wing) = self.anchor.filter(|_| self.docked && !self.open) {
            let (pos, size) = wing.badge();
            win.set_position(pos)?;
            win.set_size(PhysicalSize::new(size as u32, size as u32))?;
            return self.clip(win, Some(size));
        }
        self.clip(win, None)?;
        let (width, height) = match (self.docked, self.open) {
            (false, _) => (310., 244.),
            (true, false) => (294., 62.),
            (true, true) => (344., 330.),
        };
        let attached = self.anchor.filter(|_| self.docked);
        let saved = if self.docked { self.coach } else { self.small };
        let monitor = if let Some(wing) = attached {
            win.monitor_from_point(wing.x as f64, wing.y as f64)?
        } else if let Some(pos) = saved.filter(|p| on_display(win, *p)) {
            win.monitor_from_point(pos.x as f64, pos.y as f64)?
        } else {
            win.current_monitor()?
        };
        if let Some(monitor) = monitor {
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            let w = (width * scale).round() as i32;
            let h = (height * scale).round() as i32;
            let x = area.position.x;
            let y = area.position.y;
            let right = x + area.size.width as i32;
            let bottom = y + area.size.height as i32;
            let pos = if let Some(wing) = attached {
                PhysicalPosition::new(wing.x + wing.width * 88 / 100 - w, wing.y + wing.height)
            } else {
                saved.unwrap_or(PhysicalPosition::new(
                    x + (area.size.width as f64 * 0.851).round() as i32 - w,
                    y + (16. * scale) as i32,
                ))
            };
            win.set_position(PhysicalPosition::new(
                pos.x.clamp(x, (right - w).max(x)),
                pos.y.clamp(y, (bottom - h).max(y)),
            ))?;
            win.set_size(PhysicalSize::new(w as u32, h as u32))?;
        } else {
            win.set_size(LogicalSize::new(width, height))?;
        }
        Ok(())
    }

    fn notify(&self, app: &AppHandle) {
        if self.docked {
            post(
                app,
                "mini",
                if self.badge {
                    "badge"
                } else if self.open {
                    "dock"
                } else {
                    "fold"
                },
            );
        } else {
            post(app, "mini", true);
        }
    }
}
pub type Layout = Mutex<Panel>;

// Only caption visibility or geometry transitions cross to the main thread.
// The transparent native layers remain entirely click-through.
pub fn follow(app: &AppHandle, anchor: Option<Anchor>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(win) = handle.get_webview_window("main") else {
            return;
        };
        let state = handle.state::<StateRef>();
        let mut layout = state.layout.lock().unwrap();
        if layout.anchor == anchor {
            return;
        }
        if layout.docked && layout.anchor.is_none() && !win.is_minimized().unwrap_or(true) {
            layout.remember(&win);
        }
        layout.anchor = anchor;
        if layout.docked {
            let was_badge = layout.badge;
            if layout.place(&win).is_ok() && was_badge != layout.badge {
                layout.notify(&handle);
            }
        }
    });
}

pub fn switch(app: &AppHandle, mode: &str) -> Result<()> {
    let Some(win) = app.get_webview_window("main") else {
        return Ok(());
    };
    let state = app.state::<StateRef>();
    let mut layout = state.layout.lock().unwrap();
    if mode == "drag" {
        if layout.compact() && !layout.badge {
            drop(layout);
            win.start_dragging()?;
        }
        return Ok(());
    }
    if mode == "toggle" && layout.compact() {
        if win.is_minimized()? {
            win.unminimize()?;
            win.show()?;
        } else {
            win.minimize()?;
        }
        return Ok(());
    }
    if mode == "expand" {
        win.unminimize()?;
        if let Some((pos, size, max)) = layout.normal {
            layout.remember(&win);
            layout.clip(&win, None)?;
            layout.normal = None;
            layout.docked = false;
            layout.open = false;
            win.set_focusable(true)?;
            win.set_always_on_top(false)?;
            win.set_resizable(true)?;
            win.set_shadow(true)?;
            win.set_min_size(Some(LogicalSize::new(800., 590.)))?;
            win.set_size(size)?;
            if on_display(&win, pos) {
                win.set_position(pos)?;
            } else {
                win.center()?;
            }
            if max {
                win.maximize()?;
            }
        }
        post(app, "mini", false);
        win.show()?;
        win.set_focus()?;
        return Ok(());
    }
    let docked = matches!(mode, "dock" | "fold" | "dockOpen");
    let open = mode == "dockOpen";
    if win.is_minimized()? {
        win.unminimize()?;
    }
    if !layout.compact() {
        let max = win.is_maximized()?;
        if max {
            win.unmaximize()?;
        }
        layout.normal = Some((win.outer_position()?, win.inner_size()?, max));
        win.set_min_size(None::<LogicalSize<f64>>)?;
        win.set_resizable(false)?;
        win.set_shadow(false)?;
        win.set_always_on_top(true)?;
        win.set_focusable(false)?;
    } else if layout.docked == docked && layout.open == open {
        return Ok(());
    } else {
        layout.remember(&win);
    }
    layout.docked = docked;
    layout.open = open;
    layout.place(&win)?;
    layout.notify(app);
    Ok(())
}
fn on_display(win: &WebviewWindow, p: PhysicalPosition<i32>) -> bool {
    win.monitor_from_point(p.x as f64 + 50., p.y as f64 + 15.)
        .ok()
        .flatten()
        .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badge_tracks_physical_game_pixels() {
        let wing = Anchor {
            x: 1648,
            y: 29,
            width: 480,
            height: 114,
        };
        assert_eq!(wing.badge(), (PhysicalPosition::new(1723, 34), 36));
        let scaled = Anchor {
            x: -900,
            y: 80,
            width: 360,
            height: 86,
        };
        assert_eq!(scaled.badge(), (PhysicalPosition::new(-844, 84), 27));
    }
}
