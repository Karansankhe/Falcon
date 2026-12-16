# 0007. Where a turn's time goes, and what we optimise

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Speed

## Context

A turn is: list windows, read controls, maybe capture, call the model, act, wait for the app to react. Measured values are in [Performance](../PERFORMANCE.md).

## Decision

- Optimise local reading first, because it is ours to fix. Controls are fetched with one UI Automation **cache request** instead of five calls each (about 760 ms to 220 ms on the test PC).
- Encode screenshots with fast PNG compression and capture only the target window.
- Keep the fixed waits after actions (400 ms; 2.5 s after launching) so the next look sees the result.
- Default to a small fast model. Retry busy or failed model calls twice (4 s, 8 s) with a 60 s timeout.

## Alternatives considered

| Option | Why not |
|---|---|
| Cache the control tree between turns | Risks acting on a stale screen. |
| Wait for UI Automation events instead of sleeping | Better, but apps raise them inconsistently. Worth a future experiment. |
| JPEG or WebP screenshots | Smaller uploads; blurs small text. Not yet measured. |

## Consequences

- The model call is now the largest part of most turns, and it varies from about 1 to 6 s.
- Not done: streaming replies, prompt caching, parallel observe, several actions per turn.
