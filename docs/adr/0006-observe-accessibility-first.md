# 0006. Observe through UI Automation, with optional screenshots

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Privacy, speed

## Context

Screenshots are large, slow to send and can show private data. UI Automation gives names and positions as small text, but some apps expose little of it.

## Decision

Each turn sends the window list and up to 80 controls of the current window. A screenshot of **only that window** is added when the user allows capture and it is in the foreground; it is downscaled by a whole factor to at most 1280 pixels wide. All of it is marked untrusted. Control values are never read, so field contents and passwords do not pass through UI Automation.

## Alternatives considered

| Option | Why not |
|---|---|
| Screenshots only | Costs more per turn and clicks by guessed coordinates. |
| Whole-screen capture | Sends other applications' content without need. |

## Consequences

- Text-only turns work with non-vision models.
- Apps with no accessibility names need screenshots.
- Text shown only as pixels or inside an unexposed control cannot be confirmed.
