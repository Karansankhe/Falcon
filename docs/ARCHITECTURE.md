# Architecture

FALCON is new code. Freefall was studied as a reference ([audit](PHASE0_AUDIT.md)); no Freefall source is included.

```mermaid
flowchart LR
    UI[React UI and overlay] <--> HOST[Tauri host]
    HOST --> AGENT[falcon-agent]
    AGENT <--> MODEL[Model provider]
    AGENT --> EXEC[falcon-core: executor and policy]
    EXEC --> WIN[falcon-windows]
    AGENT -.-> MCP[MCP servers]
    AGENT -.-> ALINEO[Alineo bridge, optional]
```

| Part | Contents |
|---|---|
| `falcon-protocol` | Typed actions and window data |
| `falcon-core` | Permission policy, executor, stop signal, audit log; no OS code |
| `falcon-windows` | Capture, UI Automation, input, app launch, stop hooks, Credential Manager |
| `falcon-agent` | Agent loop, providers, MCP client, delegation, history |
| `falcon-cli` | Inspect the runtime from a terminal |
| `apps/desktop` | Tauri 2 host and React UI |
| `integrations/alineo` | TypeScript bridge to the Alineo SDK, run by Bun |

**Mascot.** The overlay window is transparent, ignores clicks and is excluded from screen capture, so the model never sees it.

**A turn.** Observe the windows and the target's controls. The model returns one JSON step with its plan. Rust converts it to a typed action. The executor reads the target, applies the policy, asks the user if needed, focuses, rechecks, sends input and records it. A first "done" triggers one more look.

The engine is Rust inside the app, so there is no local server or second runtime to secure. Alineo is the exception because its SDK is TypeScript; its sandboxes never touch the desktop.

The reasons behind these choices are in the [decision records](adr/README.md); timings are in [Performance](PERFORMANCE.md).
