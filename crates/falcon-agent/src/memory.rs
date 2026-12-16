//! Task history: one JSON line per finished task. The user can list it, delete
//! one entry or all, and set how long it is kept.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    pub at: u64,
    pub task: String,
    pub outcome: String,
}

/// Replace a file in one step, so a crash leaves the old or the new content.
pub fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, path)
}

pub struct History {
    path: PathBuf,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl History {
    pub fn new(folder: &Path) -> History {
        History {
            path: folder.join("history.jsonl"),
        }
    }

    pub fn list(&self) -> Vec<Record> {
        std::fs::read_to_string(&self.path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn write(&self, records: &[Record]) -> std::io::Result<()> {
        let text: String = records
            .iter()
            .filter_map(|r| serde_json::to_string(r).ok())
            .map(|l| l + "\n")
            .collect();
        save(&self.path, &text)
    }

    /// Add a finished task and drop entries older than `keep_days` (0: keep none).
    pub fn add(&self, task: &str, outcome: &str, keep_days: u32) -> std::io::Result<()> {
        let mut records = self.list();
        records.push(Record {
            at: now(),
            task: task.into(),
            outcome: outcome.into(),
        });
        let oldest = now().saturating_sub(u64::from(keep_days) * 86_400);
        records.retain(|r| keep_days > 0 && r.at >= oldest);
        self.write(&records)
    }

    pub fn delete(&self, index: usize) -> std::io::Result<()> {
        let mut records = self.list();
        if index < records.len() {
            records.remove(index);
        }
        self.write(&records)
    }

    pub fn clear(&self) -> std::io::Result<()> {
        self.write(&[])
    }
}
