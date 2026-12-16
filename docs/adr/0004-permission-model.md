# 0004. Permissions: hard denials, consequential actions, app rules

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Security, usability

## Context

Asking for everything trains users to click through. Asking for nothing is unsafe.

## Decision

Decided in this order:

1. **Always denied:** control off, FALCON itself, elevated windows, apps the user blocked, input to terminals and script hosts, typing into password fields, `Win+R` and `Win+X`.
2. **Always asks, even in an allowed app:** controls whose name contains a risky whole word (send, delete, pay, install, confirm, OK and others), Enter, Delete, Windows-key chords, Alt+F4, Ctrl+W, Ctrl+Q, newlines in typed text, unidentifiable targets, and launching an app.
3. **Otherwise** the app's rule: Allow, Ask (default) or Deny. Denied apps are also hidden from the model.

## Alternatives considered

| Option | Why not |
|---|---|
| Ask the model to judge risk | The component being constrained would set its own limits. |
| One approval per task | Cannot stop a task that goes wrong half way. May be offered later as an opt-in. |

## Consequences

- Predictable and auditable.
- Risk words cover English fully and a few common actions in about a dozen languages; an icon with a harmless name is missed. This is the largest known gap.
- With the default rule, every click prompts: a Calculator multiplication took up to 17 approvals.
