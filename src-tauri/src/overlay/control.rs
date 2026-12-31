//! Only the robot is interactive. Its hit area is owned by the caption,
//! has no artwork or taskbar entry and can never activate the game or app.
use super::*;
use windows::Win32::{
    Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetCapture, GetKeyState, ReleaseCapture, SetCapture, VK_LBUTTON,
        VK_RBUTTON,
    },
};

pub(super) enum Action {
    Toggle,
    Drag { robot: POINT, released: bool },
    Reset,
}

struct Press {
    start: POINT,
    robot: POINT,
    threshold: i32,
    moved: bool,
    missing_up: Option<(Instant, POINT)>,
}

#[derive(Default)]
pub(super) struct Button {
    hwnd: HWND,
    bounds: Option<(i32, i32, i32, i32)>,
    press: Option<Press>,
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            // Capture only our own drag. Do not activate this window or the game.
            unsafe { SetCapture(hwnd) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

impl Button {
    pub fn pressed(&self) -> bool {
        self.press.is_some()
    }
    pub fn cancel(&mut self) {
        self.press = None;
        unsafe {
            if !self.hwnd.0.is_null() && GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }
    pub fn handle(&mut self, msg: &MSG) -> Option<Action> {
        let (x, y, width, height) = self.bounds?;
        if msg.hwnd != self.hwnd {
            return None;
        }
        match msg.message {
            WM_LBUTTONDOWN => {
                self.press = Some(Press {
                    start: msg.pt,
                    robot: POINT {
                        x: x + width / 2,
                        y: y + height / 2,
                    },
                    threshold: (width / 12).max(3),
                    moved: false,
                    missing_up: None,
                });
            }
            WM_MOUSEMOVE => {
                if msg.wParam.0 & 1 != 0 {
                    self.press.as_mut()?.missing_up = None;
                }
                return self.motion(msg.pt, false);
            }
            WM_LBUTTONUP => return self.motion(msg.pt, true),
            WM_RBUTTONDOWN if !self.pressed() => return Some(Action::Reset),
            WM_CANCELMODE | WM_CAPTURECHANGED => self.cancel(),
            _ => {}
        }
        None
    }
    // A non-activating window cannot rely on mouse capture outside its bounds.
    // Follow only a press that began on this robot, while the game is foreground.
    pub fn follow(&mut self, cursor: Option<POINT>) -> Option<Action> {
        self.press.as_ref()?;
        let Some(pt) = cursor else {
            self.cancel();
            return None;
        };
        let down = unsafe {
            let primary = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                VK_RBUTTON
            } else {
                VK_LBUTTON
            };
            // A background window can receive the press while async polling
            // reports zero. Respect the queued button state while still over
            // our own control, including a stationary hold before dragging.
            GetAsyncKeyState(primary.0 as i32) < 0
                || (GetCapture() == self.hwnd
                    && GetKeyState(VK_LBUTTON.0 as i32) < 0
                    && WindowFromPoint(pt) == self.hwnd)
        };
        self.track(pt, down, Instant::now())
    }
    fn track(&mut self, pt: POINT, down: bool, now: Instant) -> Option<Action> {
        let press = self.press.as_mut()?;
        if down {
            press.missing_up = None;
            return self.motion(pt, false);
        }
        // A single async poll can disagree with a queued button-down. Give the
        // native up message priority, and freeze at the first possible release.
        let (since, end) = *press.missing_up.get_or_insert((now, pt));
        self.motion(end, now.duration_since(since) >= Duration::from_millis(40))
    }
    fn motion(&mut self, pt: POINT, released: bool) -> Option<Action> {
        let press = self.press.as_mut()?;
        let (dx, dy) = (pt.x - press.start.x, pt.y - press.start.y);
        press.moved |= dx.abs().max(dy.abs()) >= press.threshold;
        let action = if press.moved {
            Some(Action::Drag {
                robot: POINT {
                    x: press.robot.x + dx,
                    y: press.robot.y + dy,
                },
                released,
            })
        } else {
            released.then_some(Action::Toggle)
        };
        if released {
            self.cancel();
        }
        action
    }
    pub fn hide(&mut self) {
        self.cancel();
        if self.bounds.take().is_some() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    pub fn place(&mut self, owner: HWND, a: Anchor) -> anyhow::Result<()> {
        let u = a.width as f32 / glass::WIDTH;
        // Include the grip and chevron, ending at the vertical divider.
        let width = (52. * u).round() as i32;
        let height = (92. * u).round() as i32;
        let center = a.robot();
        let x = center.x - width / 2;
        let y = center.y - height / 2;
        let bounds = Some((x, y, width, height));
        if self.bounds == bounds {
            return Ok(());
        }
        unsafe {
            if self.hwnd.0.is_null() {
                let name = w!("GoldenSpatulaBuddy.CoachToggle");
                let instance = HINSTANCE(GetModuleHandleW(None)?.0);
                let class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: instance,
                    lpszClassName: name,
                    hCursor: LoadCursorW(None, IDC_SIZEALL)?,
                    ..Default::default()
                };
                // The class is process-local. Other smoke windows may already use it.
                RegisterClassW(&class);
                self.hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    name,
                    w!("点击切换显示，拖动调整位置，右键复位"),
                    WS_POPUP,
                    x,
                    y,
                    width,
                    height,
                    Some(owner),
                    None,
                    Some(instance),
                    None,
                )?;
                // Alpha zero would also make the button click-through.
                SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 1, LWA_ALPHA)?;
            }
            if self
                .bounds
                .is_none_or(|(_, _, w, h)| (w, h) != (width, height))
            {
                let curve = (30. * u).round() as i32;
                let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, curve, curve);
                if region.0.is_null() || SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                    let _ = DeleteObject(region.into());
                    anyhow::bail!("教练按钮定位失败");
                }
            }
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            )?;
        }
        self.bounds = bounds;
        Ok(())
    }
    #[cfg(any(test, feature = "smoke"))]
    pub fn handle_for_test(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for Button {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missed_poll_does_not_toggle_and_release_outside_keeps_the_drag() {
        let mut handle = Button {
            hwnd: HWND::default(),
            bounds: Some((-123, 30, 46, 81)),
            press: None,
        };
        let pt = POINT { x: -97, y: 42 };
        handle.handle(&MSG {
            message: WM_LBUTTONDOWN,
            pt,
            ..Default::default()
        });
        let now = Instant::now();
        assert!(handle.track(pt, false, now).is_none());
        assert!(handle.pressed());
        let far = POINT { x: 103, y: 92 };
        assert!(matches!(
            handle.track(far, true, now + Duration::from_millis(8)),
            Some(Action::Drag {
                robot: POINT { x: 100, y: 120 },
                released: false
            })
        ));
        let end = POINT { x: 203, y: 92 };
        assert!(matches!(
            handle.track(end, false, now + Duration::from_millis(60)),
            Some(Action::Drag {
                released: false,
                ..
            })
        ));
        assert!(matches!(
            handle.track(far, false, now + Duration::from_millis(108)),
            Some(Action::Drag {
                robot: POINT { x: 200, y: 120 },
                released: true
            })
        ));
        assert!(!handle.pressed());
    }
}
