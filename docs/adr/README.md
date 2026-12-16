# Architecture decision records

Why FALCON is built the way it is. Each record gives the context, the decision, what was rejected and what it costs.
These were written on 2026-12-16 to record decisions made while building the first version.

| # | Decision | About |
|---|---|---|
| [0001](0001-rust-core-tauri-shell.md) | Rust core with a Tauri shell | Performance, security |
| [0002](0002-engine-in-rust.md) | The agent engine runs in the Rust process | Architecture, security |
| [0003](0003-typed-actions-one-executor.md) | Typed actions through one executor | Security |
| [0004](0004-permission-model.md) | Permissions: hard denials, consequential actions, app rules | Security, usability |
| [0005](0005-one-json-step-per-turn.md) | One JSON step per turn, with a stated plan | Reliability, speed |
| [0006](0006-observe-accessibility-first.md) | Observe through UI Automation, with optional screenshots | Privacy, speed |
| [0007](0007-speed.md) | Where a turn's time goes, and what we optimise | Speed |
| [0008](0008-providers-three-wire-formats.md) | Three wire formats cover all providers | Architecture |
| [0009](0009-emergency-stop.md) | Stop with low-level input hooks | Safety |
| [0010](0010-external-tools.md) | MCP and Alineo are optional and never touch the desktop | Architecture, security |
| [0011](0011-local-storage.md) | Local files and Windows Credential Manager | Privacy, reliability |

To change a decision, add a new record that supersedes the old one; do not rewrite history.
