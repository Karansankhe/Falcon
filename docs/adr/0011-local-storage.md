# 0011. Local files and Windows Credential Manager

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Privacy, reliability

## Context

Settings, history and an audit log must persist. Keys must not sit in files.

## Decision

Keys go to Windows Credential Manager and are never read back to the UI. Settings, tool config and history are JSON or JSON Lines in the app data folder, replaced atomically (write, then rename). The audit log is appended and stores the length of typed text, not the text. Consent for control and capture is never saved.

## Alternatives considered

| Option | Why not |
|---|---|
| SQLite | Unneeded for tens of records; one more dependency. |
| Keys in a config file | Readable by anything and easily committed. |

## Consequences

- Users can read and delete everything with a text editor.
- The audit log is not rotated or tamper-proof.
- History may contain what was read from the screen; retention is configurable, including none.
