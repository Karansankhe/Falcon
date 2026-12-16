# 0008. Three wire formats cover all providers

**Status:** Accepted · **Date:** 2026-12-16 · **About:** Architecture

## Context

Users choose their provider and may run models locally.

## Decision

Implement the Gemini, OpenAI chat and Anthropic request formats by hand over `ureq` (blocking). A table maps each provider to a format, address and key name. `FALCON_BASE_URL` overrides the address. Loopback addresses bypass proxies.

## Alternatives considered

| Option | Why not |
|---|---|
| A vendor SDK per provider | Large dependencies, mostly unused. |
| Async runtime | The loop is sequential on its own thread; async adds complexity with no gain today. |
| A gateway service | Would put a third party between the user and their model. |

## Consequences

- Adding an OpenAI-compatible provider is one table row.
- **Only Gemini has been run against its real service.**
- A blocking call cannot be cancelled; Stop takes effect when it returns.
