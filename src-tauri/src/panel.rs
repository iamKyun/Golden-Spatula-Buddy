use crate::{post, StateRef};
use anyhow::Result;
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Default)]
pub struct Panel {
    normal: Option<(PhysicalPosition<i32>, PhysicalSize<u32>, bool)>,
    small: Option<PhysicalPosition<i32>>,
    docked: bool,
    coach: Option<PhysicalPosition<i32>>,
}
impl Panel {
    pub fn compact(&self) -> bool {
        self.normal.is_some()
    }
}
pub type Layout = Mutex<Panel>;

pub fn switch(app: &AppHandle, mode: &str) -> Result<()> {
    let Some(win) = app.get_webview_window("main") else {
        return Ok(());
    };
    let state = app.state::<StateRef>();
    let mut layout = state.layout.lock().unwrap();
    if mode == "drag" {
        if layout.compact() {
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
        if let Some((pos, size, max)) = layout.normal.take() {
            if layout.docked {
                layout.coach = win.outer_position().ok()
            } else {
                layout.small = win.outer_position().ok()
            }
            layout.docked = false;
            win.set_focusable(true)?;
            win.set_always_on_top(false)?;
            // The main window and in-game view share a single borderless frame.
            win.set_resizable(true)?;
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
    let docked = mode == "dock";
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
        win.set_always_on_top(true)?;
        win.set_focusable(false)?;
    } else if layout.docked == docked {
        return Ok(());
    } else if layout.docked {
        layout.coach = win.outer_position().ok()
    } else {
        layout.small = win.outer_position().ok()
    }
    layout.docked = docked;
    let (width, height) = if docked { (324., 464.) } else { (310., 244.) };
    win.set_size(LogicalSize::new(width, height))?;
    let position = if docked { layout.coach } else { layout.small };
    if let Some(pos) = position.filter(|p| on_display(&win, *p)) {
        win.set_position(pos)?;
    } else if let Some(monitor) = win.current_monitor()? {
        let rect = monitor.work_area();
        let scale = monitor.scale_factor();
        // Keep the right player list and the top-center stage visible on
        // a 16:9 game monitor. Use physical game pixels even at 125% DPI.
        let x = (rect.size.width as f64 * 0.851 - width * scale).max(0.0);
        win.set_position(PhysicalPosition::new(
            rect.position.x + x.round() as i32,
            rect.position.y + (16.0 * scale) as i32,
        ))?;
    }
    if docked {
        post(app, "mini", "dock")
    } else {
        post(app, "mini", true)
    }
    Ok(())
}
fn on_display(win: &WebviewWindow, p: PhysicalPosition<i32>) -> bool {
    win.monitor_from_point(p.x as f64 + 50., p.y as f64 + 15.)
        .ok()
        .flatten()
        .is_some()
}
