# 0009. Stop with low-level input hooks

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Safety

## Context

The user must be able to stop the agent when its window is not focused, including while it is clicking.

## Decision

Low-level keyboard and mouse hooks on their own thread. Esc twice within a second stops. While input is being sent, any real user input stops. FALCON's own input is tagged so it is ignored. If the hooks cannot be installed, or their loop ends, FALCON does not act.

## Alternatives considered

| Option | Why not |
|---|---|
| A global hotkey only | Does not catch a user simply grabbing the mouse. |
| Stop button only | Unreachable while the agent is moving the pointer. |

## Consequences

- Stop is checked between input events, so it interrupts typing.
- The hooks cannot see input aimed at administrator windows.
- A sandbox delegation is ended in FALCON, but its container may keep running.
