//! `falcon_core::Desktop` on real Windows.

use std::time::Duration;

use falcon_core::keys::Chord;
use falcon_core::{Desktop, StopSignal};
use falcon_protocol::{Action, Element, WindowInfo, WindowRef};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WindowFromPoint,
};

use crate::uia::Uia;
use crate::windows_list::{describe, hwnd};
use crate::{InputMonitor, input, launch};

/// Named controls of a window, for observation.
pub fn elements(window: WindowRef, limit: usize) -> Result<Vec<Element>, String> {
    describe(hwnd(window))
        .filter(|w| w.window == window)
        .ok_or("the window is gone")?;
    let uia = Uia::new().map_err(|e| format!("UI Automation: {e}"))?;
    uia.tree(hwnd(window), limit).map_err(|e| e.to_string())
}

/// Can only be built with an [`InputMonitor`], so input is never sent without
/// a way for the user to stop it.
pub struct WindowsDesktop {
    uia: Uia,
    monitor: InputMonitor,
}

impl WindowsDesktop {
    pub fn new(monitor: InputMonitor) -> Result<Self, String> {
        crate::set_dpi_aware();
        let uia = Uia::new().map_err(|e| format!("UI Automation: {e}"))?;
        Ok(WindowsDesktop { uia, monitor })
    }
}

impl Desktop for WindowsDesktop {
    fn window(&mut self, window: WindowRef) -> Option<WindowInfo> {
        describe(hwnd(window)).filter(|w| w.window == window)
    }

    fn window_at(&mut self, x: i32, y: i32) -> Option<WindowRef> {
        let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
        describe(root).map(|w| w.window)
    }

    fn element_at(&mut self, x: i32, y: i32) -> Option<Element> {
        self.uia.at(x, y)
    }

    fn focused_element(&mut self, window: WindowRef) -> Option<Element> {
        self.uia.focused(window.pid)
    }

    fn focus(&mut self, window: WindowRef) -> Result<(), String> {
        self.window(window).ok_or("the window is gone")?;
        let target = hwnd(window);
        unsafe {
            if windows::Win32::UI::WindowsAndMessaging::IsIconic(target).as_bool() {
                let _ = ShowWindow(target, SW_RESTORE);
            }
            input::claim_foreground();
            if !SetForegroundWindow(target).as_bool() || GetForegroundWindow() != target {
                // Windows only lets the foreground thread hand focus over, so
                // join its input queue for the duration of the call.
                let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
                let ours = GetCurrentThreadId();
                let attached = AttachThreadInput(ours, front, true).as_bool();
                let _ = SetForegroundWindow(target);
                if attached {
                    let _ = AttachThreadInput(ours, front, false);
                }
            }
        }
        for _ in 0..20 {
            if self.is_foreground(window) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err("Windows did not bring the window to the front".into())
    }

    fn is_foreground(&mut self, window: WindowRef) -> bool {
        unsafe { GetForegroundWindow() == hwnd(window) }
    }

    fn perform(&mut self, action: &Action, stop: &StopSignal) -> Result<(), String> {
        self.monitor.while_acting(|| match action {
            Action::FocusWindow { .. } => Ok(()),
            Action::LaunchApp { name } => launch::launch(name),
            Action::Click {
                x,
                y,
                button,
                count,
                ..
            } => input::click(*x, *y, *button, *count, stop),
            Action::Scroll { x, y, dx, dy, .. } => input::scroll(*x, *y, *dx, *dy, stop),
            Action::TypeText { text, .. } => input::type_text(text, stop),
            Action::KeyPress { keys, .. } => input::chord(&Chord::parse(keys)?, stop),
        })
    }
}

impl falcon_core::Observe for WindowsDesktop {
    fn windows(&mut self) -> Vec<WindowInfo> {
        crate::list_windows()
    }

    fn elements(&mut self, window: WindowRef, limit: usize) -> Vec<Element> {
        self.uia.tree(hwnd(window), limit).unwrap_or_default()
    }

    fn screenshot(&mut self, region: falcon_protocol::Rect) -> Option<Vec<u8>> {
        crate::capture::capture_region(region)
            .map_err(|e| eprintln!("{e}"))
            .ok()
            .map(|s| s.png)
    }
}
