//! Small real tasks against a real model on a real desktop:
//! `cargo test -p falcon-agent --test live -- --ignored --nocapture`.
//! Needs a model key (FALCON_MODEL, default Gemini). The agent is scoped to
//! this test's own window and to Store apps (Calculator).
//! FALCON_RUNS repeats each task with new numbers and reports how many passed.
#![cfg(windows)]

use std::sync::mpsc;
use std::time::Duration;

use falcon_agent::tools::Tools;
use falcon_agent::{Agent, Outcome, Provider};
use falcon_core::audit::Audit;
use falcon_core::{Executor, Policy, StopSignal};
use falcon_windows::{InputMonitor, WindowsDesktop};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, ES_MULTILINE, GetMessageW, GetWindowTextW, MSG,
    SetWindowTextW, TranslateMessage, WINDOW_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

fn open_window() -> isize {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let window = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WINDOW_STYLE(ES_MULTILINE as u32),
            200,
            150,
            700,
            350,
            None,
            None,
            None,
            None,
        )
        .expect("window");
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

/// Done, with the number in the summary (thousands separators ignored).
fn says(outcome: &Outcome, number: u64) -> bool {
    matches!(outcome, Outcome::Done(s) if s.replace(',', "").contains(&number.to_string()))
}

#[test]
#[ignore = "needs a model key and a real desktop"]
fn small_tasks() {
    let spec = std::env::var("FALCON_MODEL").unwrap_or("gemini:gemini-2.5-flash".into());
    let provider = Provider::new(&spec, &|v| std::env::var(v).ok()).expect("provider");
    let stop = StopSignal::default();
    let monitor = InputMonitor::install(stop.clone()).expect("hooks");
    let desktop = WindowsDesktop::new(monitor).expect("desktop");
    let mut executor = Executor::new(desktop, Policy::default(), stop.clone(), Audit::default());
    executor.policy.control_enabled = true;

    let window = HWND(open_window() as *mut _);
    let me = std::env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_lowercase();
    let scope = vec![me.clone(), "applicationframehost.exe".to_string()];
    let mut tools = Tools::default();
    // Touching the mouse or keyboard stops the agent. That attempt is counted as
    // interrupted, not failed, and the next one starts fresh.
    let mut interrupted = 0;
    let mut run = |title: &str, text: &str, task: &str| {
        stop.reset();
        unsafe {
            SetWindowTextW(window, &HSTRING::from(text)).unwrap();
        }
        println!("\n=== {title}: {task}");
        let outcome = Agent {
            executor: &mut executor,
            provider: &provider,
            tools: &mut tools,
            screenshots: true,
            only_apps: Some(scope.clone()),
            max_steps: 14,
            steering: None,
            paused: None,
        }
        .run(
            task,
            &mut |reason| {
                let ok = reason.contains(&me)
                    || reason.contains("applicationframehost.exe")
                    || reason.contains("`Calculator`");
                println!("  approval {}: {reason}", if ok { "yes" } else { "NO" });
                ok
            },
            &mut |event| println!("  {}: {}", event.kind, event.text),
        );
        println!("  => {outcome:?}");
        interrupted += u64::from(outcome == Outcome::Stopped);
        let mut buffer = [0u16; 512];
        let n = unsafe { GetWindowTextW(window, &mut buffer) };
        std::thread::sleep(Duration::from_millis(500));
        (
            outcome,
            String::from_utf16_lossy(&buffer[..n.max(0) as usize]),
        )
    };

    let runs: u64 = std::env::var("FALCON_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    // New numbers every run, so an answer left on screen cannot pass.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (mut typed, mut read, mut calculated) = (0, 0, 0);
    let started = std::time::Instant::now();
    for i in 0..runs {
        let n = seed % 40 + i * 7;
        let (word, total, a, b) = (
            format!("FALCON run {n}"),
            4000 + n * 13,
            31 + n % 57,
            43 + n % 41,
        );

        let (outcome, text) = run(
            "type",
            "Notes: ",
            &format!("In the window whose title starts with Notes:, type exactly: {word}"),
        );
        typed += u64::from(matches!(outcome, Outcome::Done(_)) && text.contains(&word));

        let (outcome, _) = run(
            "read",
            &format!("Invoice {n}\r\nTotal due: {total} USD"),
            "A window shows an invoice. What is the total due? Do not change anything.",
        );
        read += u64::from(says(&outcome, total));

        let (outcome, _) = run(
            "calculate",
            "Scratch",
            &format!("Open Calculator and use it to multiply {a} by {b}. Report the result."),
        );
        calculated += u64::from(says(&outcome, a * b));
    }

    println!(
        "\nRESULT type={typed}/{runs} read={read}/{runs} calculate={calculated}/{runs} interrupted={interrupted} seconds={}",
        started.elapsed().as_secs()
    );
    assert!(typed + read + calculated == 3 * runs);
}
