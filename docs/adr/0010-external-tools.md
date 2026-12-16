# 0010. MCP and Alineo are optional and never touch the desktop

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Architecture, security

## Context

Some work is better done by tools or a coding agent than by clicking. Third-party code must not inherit desktop control.

## Decision

MCP servers run over stdio. Alineo delegation runs a bridge process that starts a sandboxed agent. Both return text that the model treats as untrusted. Each call asks unless listed under `allow`; delegation always asks. MCP servers get no `*_API_KEY` variables. FALCON works without either.

## Alternatives considered

| Option | Why not |
|---|---|
| Require Alineo for orchestration | Would make Docker a requirement for a desktop assistant. |
| In-process plugins | A plugin would have everything FALCON has. |

## Consequences

- MCP servers still run as the user and can read files; add only trusted ones.
- Delegation takes about 3 minutes, mostly sandbox setup, and puts a model key inside the container.
