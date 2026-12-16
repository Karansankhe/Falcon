//! Append-only JSONL record of what the agent asked to do and what happened.
//! Typed text is never written, only its length.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use falcon_protocol::Action;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub at_ms: u128,
    pub action: &'static str,
    pub app: String,
    pub detail: String,
    pub outcome: String,
}

impl Entry {
    pub fn new(action: &Action, app: &str, outcome: impl Into<String>) -> Self {
        let detail = match action {
            Action::TypeText { text, .. } => format!("{} characters", text.chars().count()),
            Action::KeyPress { keys, .. } => keys.clone(),
            Action::LaunchApp { name } => name.clone(),
            Action::Click { x, y, .. } | Action::Scroll { x, y, .. } => format!("{x},{y}"),
            Action::FocusWindow { .. } => String::new(),
        };
        Entry {
            at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis()),
            action: action.kind(),
            app: app.to_string(),
            detail,
            outcome: outcome.into(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Audit {
    path: Option<PathBuf>,
    pub entries: Vec<Entry>,
}

impl Audit {
    pub fn to_file(path: PathBuf) -> Self {
        Audit {
            path: Some(path),
            entries: Vec::new(),
        }
    }

    pub fn record(&mut self, entry: Entry) -> std::io::Result<()> {
        let result = match &self.path {
            Some(path) => {
                let line = serde_json::to_string(&entry)?;
                let mut file = OpenOptions::new().create(true).append(true).open(path)?;
                writeln!(file, "{line}")
            }
            None => Ok(()),
        };
        self.entries.push(entry);
        result
    }
}
