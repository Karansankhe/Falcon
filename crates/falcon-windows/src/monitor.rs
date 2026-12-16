//! Low-level hooks that let the user stop the agent: Esc twice within a second,
//! or any mouse or keyboard input of their own while the agent is acting.
//! Input is observed, never swallowed. Hooks do not see input aimed at
//! elevated windows.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, mpsc};

use falcon_core::StopSignal;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, SetWindowsHookExW,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::input::TAG;

static STOP: Mutex<Option<StopSignal>> = Mutex::new(None);
/// Set while the agent is acting: any user input then stops it.
static ACTING: AtomicBool = AtomicBool::new(false);
static LAST_ESC: AtomicU32 = AtomicU32::new(0);
static ESC_DOWN: AtomicBool = AtomicBool::new(false);

fn stop() {
    if let Ok(signal) = STOP.lock()
        && let Some(signal) = signal.as_ref()
    {
        signal.stop();
    }
}

unsafe extern "system" fn keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        let event = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != TAG {
            let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if event.vkCode == 0x1B {
                // Key repeat while Esc is held is one press, not two.
                if down && !ESC_DOWN.swap(true, Ordering::SeqCst) {
                    let last = LAST_ESC.swap(event.time, Ordering::SeqCst);
                    if last != 0 && event.time.wrapping_sub(last) <= 1000 {
                        stop();
                    }
                } else if !down {
                    ESC_DOWN.store(false, Ordering::SeqCst);
                }
            }
            if down && ACTING.load(Ordering::SeqCst) {
                stop();
            }
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

unsafe extern "system" fn mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        let event = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        // LLMHF_INJECTED is 1: SetCursorPos and other programs are not the user.
        if event.dwExtraInfo != TAG && event.flags & 1 == 0 && ACTING.load(Ordering::SeqCst) {
            stop();
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

/// One per process. The hooks live as long as the process.
pub struct InputMonitor(());

impl InputMonitor {
    /// Fails if the hooks cannot be installed; the caller must then not act.
    pub fn install(signal: StopSignal) -> Result<InputMonitor, String> {
        {
            let mut slot = STOP.lock().map_err(|_| "input monitor lock")?;
            if slot.is_some() {
                return Err("the input monitor is already installed".into());
            }
            *slot = Some(signal);
        }
        let (ready, installed) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let hooks = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0)
                .and_then(|_| SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0));
            let ok = hooks.is_ok();
            let _ = ready.send(hooks.map(|_| ()).map_err(|e| e.to_string()));
            if ok {
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
                // Without the loop the user cannot stop the agent.
                stop();
            }
        });
        installed
            .recv()
            .map_err(|_| "input monitor thread died")??;
        Ok(InputMonitor(()))
    }

    /// Run `act` with user takeover armed.
    pub fn while_acting<T>(&self, act: impl FnOnce() -> T) -> T {
        struct Disarm;
        impl Drop for Disarm {
            fn drop(&mut self) {
                ACTING.store(false, Ordering::SeqCst);
            }
        }
        ACTING.store(true, Ordering::SeqCst);
        let _disarm = Disarm;
        act()
    }
}
