//! Runs on a real, unlocked desktop only:
//! `cargo test -p falcon-windows -- --ignored`. It opens its own window, takes
//! focus for a few seconds and types only there. Do not touch the mouse or
//! keyboard while it runs.
#![cfg(windows)]

use std::sync::mpsc;
use std::time::Duration;

use falcon_core::audit::Audit;
use falcon_core::{Desktop, ExecError, Executor, Policy, StopSignal};
use falcon_protocol::{Action, Button};
use falcon_windows::{InputMonitor, WindowsDesktop, capture_display, displays, list_windows};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    SetFocus, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, ES_MULTILINE, GetMessageW, GetWindowTextW, MSG,
    SendMessageW, TranslateMessage, WINDOW_STYLE, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    WS_VSCROLL,
};
use windows::core::{HSTRING, w};

const TITLE: &str = "FALCON test window";

/// A top-level list box with 200 rows: it scrolls on the mouse wheel.
fn open_list() -> isize {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("LISTBOX"),
            w!("FALCON scroll window"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_VSCROLL,
            200,
            200,
            600,
            300,
            None,
            None,
            None,
            None,
        )
        .expect("list window");
        for n in 0..200 {
            let row = HSTRING::from(format!("row {n}"));
            // LB_ADDSTRING
            SendMessageW(window, 0x0180, None, Some(LPARAM(row.as_ptr() as isize)));
        }
        sender.send(window.0 as isize).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
    receiver.recv().unwrap()
}

/// A top-level edit control, so the window itself is the text field.
fn open_fixture() -> isize {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("EDIT"),
            w!("FALCON test window"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WINDOW_STYLE(ES_MULTILINE as u32),
            200,
            200,
            600,
            300,
            None,
            None,
            None,
            None,
        )
        .expect("fixture window");
        let _ = SetFocus(Some(window));
        sender.send(window.0 as isize).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
    receiver.recv().unwrap()
}

fn text_of(window: isize) -> String {
    let mut buffer = [0u16; 512];
    let n = unsafe { GetWindowTextW(HWND(window as *mut _), &mut buffer) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

/// Two Esc presses without FALCON's tag, as another source would send them.
fn press_escape_twice() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_ESCAPE,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let events = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    for _ in 0..2 {
        unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "needs a real desktop and takes focus"]
fn observes_acts_and_stops_on_a_real_desktop() {
    let stop = StopSignal::default();
    let monitor = InputMonitor::install(stop.clone()).expect("hooks");
    let desktop = WindowsDesktop::new(monitor).expect("desktop");

    let screens = displays();
    assert!(screens.iter().any(|d| d.primary));
    for screen in &screens {
        let shot = capture_display(screen.id).expect("capture");
        assert_eq!(shot.width as i32, screen.bounds.width);
        assert_eq!(shot.height as i32, screen.bounds.height);
        assert!(shot.png.starts_with(b"\x89PNG"));
        println!(
            "display {}: {}x{}, {} bytes",
            screen.id,
            shot.width,
            shot.height,
            shot.png.len()
        );
    }

    let handle = open_fixture();
    std::thread::sleep(Duration::from_millis(500));
    let info = list_windows()
        .into_iter()
        .find(|w| w.title.starts_with(TITLE))
        .expect("the fixture is listed");
    let window = info.window;

    let mut executor = Executor::new(desktop, Policy::default(), stop.clone(), Audit::default());
    executor.policy.control_enabled = true;
    let mut yes = |reason: &str| {
        println!("approved: {reason}");
        true
    };

    executor
        .execute(&Action::FocusWindow { window }, &mut yes)
        .expect("focus");
    let text = "hello FALCON é ✓ 🚀";
    executor
        .execute(
            &Action::TypeText {
                window,
                text: text.into(),
            },
            &mut yes,
        )
        .expect("type");
    std::thread::sleep(Duration::from_millis(300));
    assert!(text_of(handle).contains(text), "got {:?}", text_of(handle));

    let (x, y) = (
        info.bounds.x + info.bounds.width / 2,
        info.bounds.y + info.bounds.height / 2,
    );
    assert_eq!(executor.desktop.window_at(x, y), Some(window));
    executor
        .execute(
            &Action::Click {
                window,
                x,
                y,
                button: Button::Left,
                count: 1,
            },
            &mut yes,
        )
        .expect("click");

    let rejected = executor.execute(
        &Action::KeyPress {
            window,
            keys: "enter".into(),
        },
        &mut |_| false,
    );
    assert_eq!(rejected, Err(ExecError::Rejected));

    // Scroll down, then back up, and read the list's first visible row.
    let list = open_list();
    std::thread::sleep(Duration::from_millis(500));
    let scrolled = list_windows()
        .into_iter()
        .find(|w| w.title.starts_with("FALCON scroll window"))
        .expect("the list is listed");
    let target = scrolled.window;
    executor
        .execute(&Action::FocusWindow { window: target }, &mut yes)
        .expect("focus list");
    // LB_GETTOPINDEX
    let first_row = || unsafe { SendMessageW(HWND(list as *mut _), 0x018E, None, None).0 };
    let mut scroll = |dy: i32| {
        let action = Action::Scroll {
            window: target,
            x: scrolled.bounds.x + scrolled.bounds.width / 2,
            y: scrolled.bounds.y + scrolled.bounds.height / 2,
            dx: 0,
            dy,
        };
        executor.execute(&action, &mut yes).expect("scroll");
        std::thread::sleep(Duration::from_millis(500));
    };
    assert_eq!(first_row(), 0);
    scroll(3);
    let down = first_row();
    assert!(down > 0, "did not scroll down");
    scroll(-3);
    assert!(first_row() < down, "did not scroll back up");
    println!("scrolled to row {down} and back to {}", first_row());

    // The user's emergency stop, through the real keyboard hook.
    press_escape_twice();
    std::thread::sleep(Duration::from_millis(200));
    assert!(stop.is_stopped(), "Esc twice did not stop");
    let after = executor.execute(
        &Action::TypeText {
            window,
            text: "no".into(),
        },
        &mut yes,
    );
    assert_eq!(after, Err(ExecError::Stopped));
}
