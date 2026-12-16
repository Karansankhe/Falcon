# 0001. Rust core with a Tauri shell

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Performance, security

## Context

FALCON captures the screen, reads UI Automation, installs input hooks and sends input. These are Win32 and WinRT APIs. The app also needs a modern interface, and it stays running beside the user's work, so idle cost matters.

## Decision

All native work is Rust in `falcon-windows`, using the `windows` crate (pinned). The interface is React and TypeScript in a Tauri 2 window, which uses the WebView2 already on Windows. The UI can only call the commands registered in the host.

## Alternatives considered

| Option | Why not |
|---|---|
| Electron | Ships its own browser and Node; a much larger installer and attack surface. |
| C# and WinUI | Good Windows access, but the policy and engine would be tied to Windows and harder to test in isolation. |
| Python | Fast to write; hard to ship, slower to read the UI tree, and dynamic typing on a security boundary. |

## Consequences

- Installer 3.2 MB, app executable 12.9 MB, window shown in about 0.2 s ([Performance](../PERFORMANCE.md)).
- `unsafe` is needed for Win32 calls and is kept inside `falcon-windows`.
- Contributors need both Rust and a JavaScript toolchain.
