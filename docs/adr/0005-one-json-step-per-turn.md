# 0005. One JSON step per turn, with a stated plan

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Reliability, speed

## Context

Nine providers are supported, including local models with weak or no function calling. In testing, a model that saw only its past element numbers looped between two buttons for 40 steps.

## Decision

Each reply is one JSON object. It carries a one-sentence `plan` and, for clicks, the control's `name` with its number; Rust refuses a mismatch it cannot resolve. A first `done` causes one more look. `done` is refused after a failed action, or right after a new instruction with nothing yet done. An answer whose evidence is not on screen is labelled "not confirmed on screen".

## Alternatives considered

| Option | Why not |
|---|---|
| Native tool calling | Differs per provider and is unreliable on small local models. |
| Several actions per turn | Faster, but later actions would be chosen against a screen that has changed. |

## Consequences

- The same loop works with any text model.
- One model round trip per action: the main limit on speed (see 0007).
- The model can still misread old results as new; the labels show doubt but do not prevent it.
