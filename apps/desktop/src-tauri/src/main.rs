// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod worker;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use falcon_agent::Provider;
use falcon_agent::memory::{History, Record, save};
use falcon_agent::provider::Wire;
use falcon_agent::tools::ToolConfig;
use falcon_core::AppRule;
use falcon_protocol::{Action, DisplayInfo, WindowInfo};
use falcon_windows::credentials;
use tauri::{Manager, PhysicalPosition, State};
use worker::{Host, Status, lookup};

#[tauri::command]
fn status(host: State<Host>) -> Status {
    host.status()
}

#[tauri::command]
fn windows() -> Vec<WindowInfo> {
    falcon_windows::list_windows()
}

#[tauri::command]
fn displays() -> Vec<DisplayInfo> {
    falcon_windows::displays()
}

#[tauri::command]
fn set_capture_consent(host: State<Host>, enabled: bool) {
    host.update(|s| s.capture_consent = enabled);
}

#[tauri::command]
fn set_control(host: State<Host>, enabled: bool) {
    host.update(|s| s.control_enabled = enabled);
}

#[tauri::command]
fn set_rule(host: State<Host>, app: String, rule: AppRule) -> Result<(), String> {
    host.save_settings(|s| {
        s.rules.insert(app.to_lowercase(), rule);
    })
}

#[tauri::command]
fn set_preferences(host: State<Host>, model: String, keep_days: u32) -> Result<(), String> {
    host.save_settings(|s| {
        s.model = model;
        s.keep_days = keep_days;
    })
}

/// The key goes to Windows Credential Manager and is never read back to the UI.
#[tauri::command]
fn save_key(name: String, key: String) -> Result<(), String> {
    if !name.ends_with("_API_KEY") {
        return Err("not a key name".into());
    }
    if key.is_empty() {
        credentials::delete(&name)
    } else {
        credentials::save(&name, key.trim())
    }
}

/// Consent is checked here, not in the UI.
#[tauri::command]
async fn screenshot(host: State<'_, Host>, display: u32) -> Result<String, String> {
    if !host.status().capture_consent {
        return Err("screen capture is not allowed".into());
    }
    let shot =
        tauri::async_runtime::spawn_blocking(move || falcon_windows::capture_display(display))
            .await
            .map_err(|e| e.to_string())??;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(shot.png)
    ))
}

/// Push-to-talk audio (WAV) to text. Needs a Gemini model.
#[tauri::command]
async fn transcribe(host: State<'_, Host>, audio: String) -> Result<String, String> {
    let provider = Provider::new(&host.status().settings.model, &lookup)?;
    if provider.wire != Wire::Gemini {
        return Err("voice input needs a Gemini model for now".into());
    }
    let bytes = STANDARD.decode(audio).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        provider.complete(
            "Transcribe the speech. Reply with the words only.",
            "Transcribe.",
            Some(("audio/wav", &bytes)),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map(|t| t.trim().to_string())
}

#[tauri::command]
async fn run_action(host: State<'_, Host>, action: Action) -> Result<(), String> {
    let result = host.submit(action)?;
    tauri::async_runtime::spawn_blocking(move || {
        result
            .recv()
            .map_err(|_| "the action worker stopped".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn say(host: State<Host>, text: String) -> Result<(), String> {
    host.say(text)
}

#[tauri::command]
fn pause(host: State<Host>, paused: bool) {
    host.pause(paused);
}

#[tauri::command]
fn answer(host: State<Host>, id: u64, approved: bool) {
    host.answer(id, approved);
}

#[tauri::command]
fn stop(host: State<Host>) {
    host.stop();
}

#[tauri::command]
fn resume(host: State<Host>) {
    host.resume();
}

#[tauri::command]
fn history(host: State<Host>) -> Vec<Record> {
    History::new(host.folder()).list()
}

/// Delete one entry, or all when `index` is absent.
#[tauri::command]
fn forget(host: State<Host>, index: Option<usize>) -> Result<(), String> {
    let history = History::new(host.folder());
    index
        .map_or_else(|| history.clear(), |i| history.delete(i))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn tool_config(host: State<Host>) -> String {
    std::fs::read_to_string(host.folder().join("tools.json"))
        .unwrap_or_else(|_| "{\n  \"mcp\": [],\n  \"delegate\": []\n}".into())
}

#[tauri::command]
fn save_tool_config(host: State<Host>, text: String) -> Result<(), String> {
    serde_json::from_str::<ToolConfig>(&text).map_err(|e| e.to_string())?;
    save(&host.folder().join("tools.json"), &text).map_err(|e| e.to_string())
}

fn main() {
    falcon_windows::set_dpi_aware();
    tauri::Builder::default()
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            std::fs::create_dir_all(&folder)?;
            app.manage(Host::start(app.handle().clone(), folder)?);
            if let Some(overlay) = app.get_webview_window("overlay") {
                overlay.set_ignore_cursor_events(true)?;
                // Left out of screen captures, so the model never sees the mascot.
                overlay.set_content_protected(true)?;
                if let Some(monitor) = overlay.primary_monitor()? {
                    let (area, size) = (monitor.work_area(), overlay.outer_size()?);
                    let x = area.position.x + area.size.width as i32 - size.width as i32;
                    let y = area.position.y + area.size.height as i32 - size.height as i32;
                    overlay.set_position(PhysicalPosition::new(x, y))?;
                }
            }
            Ok(())
        })
        // Closing the main window quits, hidden overlay included.
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
            {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            status,
            windows,
            displays,
            set_capture_consent,
            set_control,
            set_rule,
            set_preferences,
            save_key,
            screenshot,
            transcribe,
            run_action,
            say,
            pause,
            answer,
            stop,
            resume,
            history,
            forget,
            tool_config,
            save_tool_config
        ])
        .run(tauri::generate_context!())
        .expect("FALCON could not start");
}
