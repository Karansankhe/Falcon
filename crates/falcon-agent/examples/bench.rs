//! Times the parts of one agent turn on this PC. It reads the screen and, if a
//! model key is set, calls the model. It sends no input.
//!
//! `cargo run --release -p falcon-agent --example bench`

use std::time::Instant;

use falcon_agent::Provider;

const RUNS: usize = 20;

/// Median and worst of `RUNS` calls, in milliseconds.
fn time(name: &str, runs: usize, mut work: impl FnMut() -> String) {
    let mut took = Vec::new();
    let mut note = String::new();
    for _ in 0..runs {
        let start = Instant::now();
        note = work();
        took.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    took.sort_by(f64::total_cmp);
    println!(
        "{name:<34} median {:>8.1} ms   max {:>8.1} ms   {note}",
        took[took.len() / 2],
        took[took.len() - 1]
    );
}

#[cfg(windows)]
fn main() {
    use falcon_windows::{capture_display, capture_region, displays, elements, list_windows};

    falcon_windows::set_dpi_aware();
    time("list windows", RUNS, || {
        format!("{} windows", list_windows().len())
    });
    // The window with the most controls is the slow case.
    let busiest = list_windows()
        .into_iter()
        .filter(|w| !w.minimized)
        .max_by_key(|w| elements(w.window, 300).map_or(0, |e| e.len()));
    if let Some(window) = &busiest {
        time("read controls (busiest window)", RUNS, || {
            format!(
                "{} controls",
                elements(window.window, 300).map_or(0, |e| e.len())
            )
        });
        time("capture that window as PNG", RUNS, || {
            capture_region(window.bounds)
                .map_or_else(|e| e, |s| format!("{} KB", s.png.len() / 1024))
        });
    }
    if let Some(primary) = displays().iter().find(|d| d.primary) {
        time("capture full display as PNG", RUNS, || {
            capture_display(primary.id).map_or_else(|e| e, |s| format!("{}x{}", s.width, s.height))
        });
    }

    let lookup = |name: &str| std::env::var(name).ok();
    let spec = std::env::var("FALCON_MODEL").unwrap_or("gemini:gemini-2.5-flash".into());
    match Provider::new(&spec, &lookup) {
        Ok(provider) => time(&format!("model turn, text only ({spec})"), 5, || {
            provider
                .complete(
                    "Reply with one JSON object.",
                    "Screen: 0: button \"One\". Task: click One. Next action?",
                    None,
                )
                .map_or_else(|e| e, |_| String::new())
        }),
        Err(e) => println!("model turn skipped: {e}"),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("FALCON runs on Windows only");
}
