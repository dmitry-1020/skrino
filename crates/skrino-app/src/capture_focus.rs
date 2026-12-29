//! Activate a newly shown capture window once, after eframe has applied the
//! viewport commands. A fullscreen topmost viewer can cover even a focused
//! normal editor. Never keep raising a window after the user switches away.
#[derive(Default)]
pub struct CaptureFocus {
    #[cfg(windows)]
    check: Option<(std::time::Instant, bool)>,
    #[cfg(windows)]
    raised_editor: bool,
}

#[cfg(windows)]
impl CaptureFocus {
    pub fn shown(&mut self, ctx: &egui::Context, overlay: bool) {
        let delay = std::time::Duration::from_millis(80);
        self.check = Some((std::time::Instant::now() + delay, overlay));
        ctx.request_repaint_after(delay);
    }

    pub fn update(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        use winapi::um::winuser::*;
        if self.check.is_none() && !self.raised_editor {
            return;
        }
        let Some(window) = crate::capture_shield::window_id(frame) else {
            return;
        };
        if self.raised_editor && unsafe { GetForegroundWindow() } != window {
            self.raised_editor = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::Normal,
            ));
        }
        let Some((at, overlay)) = self.check else {
            return;
        };
        let now = std::time::Instant::now();
        if now < at {
            ctx.request_repaint_after(at - now);
            return;
        }
        self.check = None;
        unsafe {
            if IsIconic(window) != 0 {
                return;
            }
            if IsWindowVisible(window) == 0 {
                ShowWindow(window, SW_SHOW);
            }
            let covered = covered_by_topmost(window);
            if covered && !overlay {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    egui::WindowLevel::AlwaysOnTop,
                ));
                self.raised_editor = true;
            }
            if covered || GetForegroundWindow() != window {
                if overlay || covered {
                    SetWindowPos(
                        window,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                SetForegroundWindow(window);
            }
            let focused = GetForegroundWindow() == window;
            let visible = IsWindowVisible(window) != 0;
            crate::diagnostics::event(format_args!(
                "overlay={overlay} covered={covered} visible={visible} foreground={focused}"
            ));
        }
    }
}

#[cfg(windows)]
fn covered_by_topmost(window: crate::capture_shield::WindowId) -> bool {
    use winapi::um::winuser::*;
    unsafe {
        let mut target = std::mem::zeroed();
        if GetWindowRect(window, &mut target) == 0 {
            return false;
        }
        // A decorated window can extend beyond the monitor (invisible resize
        // borders or high DPI). Test only its on-screen area.
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let display = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(display, &mut monitor) != 0 {
            let outer = target;
            if IntersectRect(&mut target, &outer, &monitor.rcMonitor) == 0 {
                return false;
            }
        }
        let mut above = window;
        // Bound the walk in case windows move or disappear mid-query.
        for _ in 0..128 {
            above = GetWindow(above, GW_HWNDPREV);
            if above.is_null() {
                break;
            }
            if GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
                || IsWindowVisible(above) == 0
                || IsIconic(above) != 0
            {
                continue;
            }
            let mut r = std::mem::zeroed();
            if GetWindowRect(above, &mut r) != 0
                && r.left <= target.left
                && r.top <= target.top
                && r.right >= target.right
                && r.bottom >= target.bottom
            {
                return true;
            }
        }
        false
    }
}

#[cfg(not(windows))]
impl CaptureFocus {
    pub fn shown(&mut self, _: &egui::Context, _: bool) {}
    pub fn update(&mut self, _: &egui::Context, _: &eframe::Frame) {}
}
