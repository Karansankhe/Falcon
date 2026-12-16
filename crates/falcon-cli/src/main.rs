//! Developer harness for the runtime. Every action goes through the same
//! executor and approval as the app will use.

#[cfg(not(windows))]
fn main() {
    eprintln!("FALCON runs on Windows only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(e) = windows_main::run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod windows_main {
    use std::io::Write;

    use falcon_core::audit::Audit;
    use falcon_core::{Executor, Policy, StopSignal};
    use falcon_protocol::Action;
    use falcon_windows::{InputMonitor, WindowsDesktop};

    const USAGE: &str = "usage:
  falcon-cli displays
  falcon-cli windows
  falcon-cli screenshot <display> <file.png>
  falcon-cli elements <window number>
  falcon-cli act '<action json>'    asks before acting";

    pub fn run() -> Result<(), String> {
        falcon_windows::set_dpi_aware();
        let args: Vec<String> = std::env::args().skip(1).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let json = |v: serde_json::Result<String>| v.map_err(|e| e.to_string());
        match args.as_slice() {
            ["displays"] => {
                println!(
                    "{}",
                    json(serde_json::to_string_pretty(&falcon_windows::displays()))?
                );
            }
            ["windows"] => {
                for (i, w) in falcon_windows::list_windows().iter().enumerate() {
                    println!("{i:>3}  {:<28} {}", w.app, w.title);
                    println!("     {}", json(serde_json::to_string(&w.window))?);
                }
            }
            ["screenshot", display, file] => {
                let id = display.parse().map_err(|_| "display must be a number")?;
                let shot = falcon_windows::capture_display(id)?;
                std::fs::write(file, &shot.png).map_err(|e| e.to_string())?;
                println!("{file}: {}x{}", shot.width, shot.height);
            }
            ["elements", number] => {
                let number: usize = number.parse().map_err(|_| "not a number")?;
                let windows = falcon_windows::list_windows();
                let window = windows.get(number).ok_or("no window has that number")?;
                for element in falcon_windows::elements(window.window, 200)? {
                    println!("{}", json(serde_json::to_string(&element))?);
                }
            }
            ["act", action] => act(action)?,
            _ => return Err(USAGE.into()),
        }
        Ok(())
    }

    fn act(text: &str) -> Result<(), String> {
        let action: Action = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let stop = StopSignal::default();
        let monitor = InputMonitor::install(stop.clone())?;
        let policy = Policy {
            control_enabled: true,
            ..Default::default()
        };
        let desktop = WindowsDesktop::new(monitor)?;
        let mut executor = Executor::new(desktop, policy, stop, Audit::default());
        let result = executor.execute(&action, &mut |reason| {
            print!("Allow FALCON to {reason}? [y/N] ");
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            std::io::stdin().read_line(&mut answer).is_ok() && answer.trim() == "y"
        });
        result.map_err(|e| e.to_string())
    }
}
