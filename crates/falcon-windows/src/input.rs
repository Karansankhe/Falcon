//! Mouse and keyboard input through `SendInput`. Every event carries [`TAG`]
//! so the input monitor can tell it apart from the user. Modifiers are pressed
//! and released within one call, so a stop can never leave a key held.

use std::thread::sleep;
use std::time::Duration;

use falcon_core::StopSignal;
use falcon_core::keys::{Chord, Key, Modifier};
use falcon_protocol::Button;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

pub(crate) const TAG: usize = 0x46414C43; // "FALC"

fn keyboard(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: TAG,
            },
        },
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: TAG,
            },
        },
    }
}

fn send(events: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
    if sent as usize == events.len() {
        return Ok(());
    }
    // Windows accepted part of the batch: let go of whatever may be down.
    let releases: Vec<INPUT> = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN]
        .map(|vk| keyboard(vk, 0, KEYEVENTF_KEYUP))
        .into_iter()
        .chain([mouse(MOUSEEVENTF_LEFTUP, 0)])
        .collect();
    unsafe { SendInput(&releases, size_of::<INPUT>() as i32) };
    Err("Windows refused the input".into())
}

/// Refuse to act while the user holds a modifier: it would combine with ours.
fn require_free_keyboard() -> Result<(), String> {
    for vk in [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN] {
        if unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0 {
            return Err("a modifier key is being held".into());
        }
    }
    Ok(())
}

fn check(stop: &StopSignal) -> Result<(), String> {
    if stop.is_stopped() {
        Err("stopped".into())
    } else {
        Ok(())
    }
}

pub(crate) fn click(
    x: i32,
    y: i32,
    button: Button,
    count: u8,
    stop: &StopSignal,
) -> Result<(), String> {
    require_free_keyboard()?;
    let (down, up) = match button {
        Button::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Button::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    };
    check(stop)?;
    unsafe { SetCursorPos(x, y) }.map_err(|e| e.to_string())?;
    for _ in 0..count.clamp(1, 3) {
        check(stop)?;
        send(&[mouse(down, 0), mouse(up, 0)])?;
        sleep(Duration::from_millis(40));
    }
    Ok(())
}

pub(crate) fn scroll(x: i32, y: i32, dx: i32, dy: i32, stop: &StopSignal) -> Result<(), String> {
    require_free_keyboard()?;
    check(stop)?;
    unsafe { SetCursorPos(x, y) }.map_err(|e| e.to_string())?;
    const NOTCH: i32 = 120;
    if dy != 0 {
        // Windows counts a positive wheel delta as scrolling up.
        send(&[mouse(MOUSEEVENTF_WHEEL, -dy.clamp(-50, 50) * NOTCH)])?;
    }
    if dx != 0 {
        send(&[mouse(MOUSEEVENTF_HWHEEL, dx.clamp(-50, 50) * NOTCH)])?;
    }
    Ok(())
}

/// Text goes as Unicode packets, so it does not depend on the keyboard layout.
pub(crate) fn type_text(text: &str, stop: &StopSignal) -> Result<(), String> {
    require_free_keyboard()?;
    for c in text.chars() {
        check(stop)?;
        match c {
            '\r' => continue,
            '\n' => send(&[
                keyboard(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)),
                keyboard(VK_RETURN, 0, KEYEVENTF_KEYUP),
            ])?,
            _ => {
                let mut units = [0u16; 2];
                let mut events = Vec::with_capacity(4);
                for &unit in c.encode_utf16(&mut units).iter() {
                    events.push(keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
                    events.push(keyboard(
                        VIRTUAL_KEY(0),
                        unit,
                        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    ));
                }
                send(&events)?;
            }
        }
        sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn virtual_key(key: Key) -> Result<VIRTUAL_KEY, String> {
    Ok(match key {
        Key::Enter => VK_RETURN,
        Key::Tab => VK_TAB,
        Key::Escape => VK_ESCAPE,
        Key::Backspace => VK_BACK,
        Key::Delete => VK_DELETE,
        Key::Space => VK_SPACE,
        Key::Up => VK_UP,
        Key::Down => VK_DOWN,
        Key::Left => VK_LEFT,
        Key::Right => VK_RIGHT,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::F(n) => VIRTUAL_KEY(VK_F1.0 + u16::from(n) - 1),
        Key::Char(c) => {
            let scan = unsafe { VkKeyScanW(c as u16) };
            if scan == -1 {
                return Err(format!("`{c}` is not on this keyboard layout"));
            }
            VIRTUAL_KEY((scan & 0xFF) as u16)
        }
    })
}

pub(crate) fn chord(chord: &Chord, stop: &StopSignal) -> Result<(), String> {
    require_free_keyboard()?;
    let mut keys: Vec<VIRTUAL_KEY> = chord
        .modifiers
        .iter()
        .map(|m| match m {
            Modifier::Ctrl => VK_CONTROL,
            Modifier::Alt => VK_MENU,
            Modifier::Shift => VK_SHIFT,
            Modifier::Win => VK_LWIN,
        })
        .collect();
    if let Some(key) = chord.key {
        keys.push(virtual_key(key)?);
    }
    let extended = |vk: VIRTUAL_KEY| {
        let navigation = [
            VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_DELETE,
            VK_LWIN,
        ];
        if navigation.contains(&vk) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        }
    };
    let mut events: Vec<INPUT> = keys
        .iter()
        .map(|&vk| keyboard(vk, 0, extended(vk)))
        .collect();
    events.extend(
        keys.iter()
            .rev()
            .map(|&vk| keyboard(vk, 0, extended(vk) | KEYEVENTF_KEYUP)),
    );
    check(stop)?;
    send(&events)
}

/// A zero-length mouse move. Windows lets the process that sent the latest
/// input set the foreground window, which it otherwise refuses after the user
/// (or our approval prompt) moved focus.
pub(crate) fn claim_foreground() {
    let _ = send(&[mouse(MOUSEEVENTF_MOVE, 0)]);
}
