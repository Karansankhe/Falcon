# 0002. The agent engine runs in the Rust process

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Architecture, security

## Context

The engine decides what to do on the desktop. The first plan was a TypeScript sidecar, so it could use provider SDKs and the Alineo SDK directly.

## Decision

The engine is the `falcon-agent` crate, inside the app. Only the Alineo bridge is TypeScript, run as a separate process when the user configures it.

## Alternatives considered

| Option | Why not |
|---|---|
| TypeScript sidecar | Needs a local channel that must be authenticated, a second runtime to ship, and typed actions re-validated at the boundary. |
| Engine in the webview | Would put API keys and control of the desktop in the least trusted part of the app. |

## Consequences

- No local server or port. Keys never reach the UI.
- One language for policy, engine and runtime; the loop is tested with a scripted model server and a fake desktop.
- Provider features arrive only when we write them; there is no SDK to inherit them from.
