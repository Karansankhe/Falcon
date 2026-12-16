# 0003. Typed actions through one executor

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Security

## Context

Model output is untrusted, and the screen it reads may contain instructions written by an attacker. An agent that can run commands turns any injection into code execution.

## Decision

The model can only name one of a fixed set of actions (focus, launch, click, type, key, scroll, plus configured tools). `falcon_core::Executor` is the only path to input. For each action it: checks the stop flag, reads the target window and control, applies the policy, asks the user if needed, focuses, **reads again** and aborts if anything changed, checks stop once more, performs, and records the outcome.

## Alternatives considered

| Option | Why not |
|---|---|
| A shell or script action | Far more capable, and impossible to permission meaningfully. |
| Policy inside each tool | Every new capability would be another place to get it wrong. |

## Consequences

- No action runs a command or opens a path.
- The policy is pure and testable without a desktop.
- The recheck refuses a click when another window covers the point. This has happened in testing with a taskbar preview.
- Tasks that need a terminal cannot be done on the desktop; delegate them to a sandbox.
