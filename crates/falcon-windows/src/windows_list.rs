//! Window, process and display enumeration.

use std::ffi::c_void;

use falcon_protocol::{DisplayInfo, Rect, WindowInfo, WindowRef};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};
use windows::core::{BOOL, PWSTR};

/// Make every coordinate a physical pixel. Call once, before anything else.
pub fn set_dpi_aware() {
    // Fails harmlessly when the host process already declared an awareness.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub(crate) fn hwnd(window: WindowRef) -> HWND {
    HWND(window.handle as usize as *mut c_void)
}

struct Process {
    started: u64,
    app: String,
    elevated: bool,
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn process(pid: u32) -> Option<Process> {
    unsafe {
        let handle = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        GetProcessTimes(handle.0, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Some(Process {
            started: (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime),
            app: path.rsplit('\\').next().unwrap_or_default().to_lowercase(),
            elevated: is_elevated(handle.0),
        })
    }
}

/// A token we are not allowed to read belongs to a more privileged process, so
/// every failure counts as elevated.
unsafe fn is_elevated(process: HANDLE) -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
            return true;
        }
        let token = Handle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_err()
            || elevation.TokenIsElevated != 0
    }
}

fn to_rect(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

/// Visible, uncloaked top-level window with a title, or None.
pub(crate) fn describe(window: HWND) -> Option<WindowInfo> {
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return None;
        }
        let mut title = [0u16; 512];
        let length = GetWindowTextW(window, &mut title).max(0) as usize;
        if length == 0 {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = process(pid)?;
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            GetWindowRect(window, &mut bounds).ok()?;
        }
        Some(WindowInfo {
            window: WindowRef {
                handle: window.0 as usize as u64,
                pid,
                started: process.started,
            },
            app: process.app,
            title: String::from_utf16_lossy(&title[..length]),
            bounds: to_rect(bounds),
            minimized: IsIconic(window).as_bool(),
            elevated: process.elevated,
        })
    }
}

/// Top-level windows, front to back.
pub fn list_windows() -> Vec<WindowInfo> {
    unsafe extern "system" fn collect(window: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<WindowInfo>) };
        out.extend(describe(window));
        BOOL(1)
    }
    let mut out = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut out as isize)) };
    out
}

pub(crate) fn monitors() -> Vec<(HMONITOR, DisplayInfo)> {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        out: LPARAM,
    ) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<(HMONITOR, DisplayInfo)>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            let id = out.len() as u32 + 1;
            // MONITORINFOF_PRIMARY is 1.
            let primary = info.dwFlags & 1 != 0;
            out.push((
                monitor,
                DisplayInfo {
                    id,
                    bounds: to_rect(info.rcMonitor),
                    primary,
                },
            ));
        }
        BOOL(1)
    }
    let mut out: Vec<(HMONITOR, DisplayInfo)> = Vec::new();
    let _ =
        unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut out as isize)) };
    out
}

pub fn displays() -> Vec<DisplayInfo> {
    monitors().into_iter().map(|(_, d)| d).collect()
}
