//! Types shared by the runtime, the agent engine and the UI.
//!
//! A model can only ever ask for an [`Action`]. There is deliberately no
//! action that runs a command or opens an arbitrary path.

use serde::{Deserialize, Serialize};

/// A window bound to one process instance. Handles and pids are reused by
/// Windows, so all three must still match when an action runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowRef {
    pub handle: u64,
    pub pid: u32,
    pub started: u64,
}

/// Physical pixels in virtual-screen coordinates (may be negative).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub window: WindowRef,
    /// Executable file name in lower case, e.g. `notepad.exe`.
    pub app: String,
    pub title: String,
    pub bounds: Rect,
    pub minimized: bool,
    pub elevated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: u32,
    pub bounds: Rect,
    pub primary: bool,
}

/// What UI Automation says about one control. Values are never read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Element {
    pub role: String,
    pub name: String,
    pub bounds: Option<Rect>,
    pub password: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    FocusWindow {
        window: WindowRef,
    },
    /// Start an application by the name of its Start menu shortcut.
    LaunchApp {
        name: String,
    },
    Click {
        window: WindowRef,
        x: i32,
        y: i32,
        button: Button,
        count: u8,
    },
    TypeText {
        window: WindowRef,
        text: String,
    },
    /// A chord such as `ctrl+s` or `enter`.
    KeyPress {
        window: WindowRef,
        keys: String,
    },
    /// Wheel notches; positive `dy` scrolls down, positive `dx` right.
    Scroll {
        window: WindowRef,
        x: i32,
        y: i32,
        dx: i32,
        dy: i32,
    },
}

impl Action {
    pub fn window(&self) -> Option<WindowRef> {
        match self {
            Action::LaunchApp { .. } => None,
            Action::FocusWindow { window }
            | Action::Click { window, .. }
            | Action::TypeText { window, .. }
            | Action::KeyPress { window, .. }
            | Action::Scroll { window, .. } => Some(*window),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Action::FocusWindow { .. } => "focus_window",
            Action::LaunchApp { .. } => "launch_app",
            Action::Click { .. } => "click",
            Action::TypeText { .. } => "type_text",
            Action::KeyPress { .. } => "key_press",
            Action::Scroll { .. } => "scroll",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_actions_and_fields_are_rejected() {
        assert!(serde_json::from_str::<Action>(r#"{"type":"run_shell","cmd":"dir"}"#).is_err());
        assert!(
            serde_json::from_str::<Action>(r#"{"type":"launch_app","name":"x","args":"/c"}"#)
                .is_err()
        );
        assert!(
            serde_json::from_str::<Action>(r#"{"type":"launch_app","name":"Notepad"}"#).is_ok()
        );
    }
}
