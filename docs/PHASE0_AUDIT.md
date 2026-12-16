# FALCON: Phase 0 audit and plan

> **Superseded in part:** the owner chose to build FALCON from scratch. Sections 5, 8 and 9 assumed reuse of Freefall; see [ARCHITECTURE.md](ARCHITECTURE.md).

Date: 2026-12-16. Upstream audited: [walidboulanouar/freefall](https://github.com/walidboulanouar/freefall) at `3008523` (version 0.2.0).

**Method and limits.** This is a source and documentation read. Nothing was built or run: this machine has no Rust or MSVC build tools, and its Python (3.10) is older than Freefall's minimum (3.11). The large modules were sampled, not reviewed line by line. Claims marked "upstream says" come from Freefall's own docs and are unverified.

## 0. Starting point

The target folder was empty and not a git repository. There was no existing code to transform, so Phase 1 begins by importing Freefall with its git history.

## 1. Existing architecture

Freefall has one Python "brain" that plans, and one client per OS that captures, reads accessibility and acts. They talk over a loopback WebSocket with a JSON Schema contract (`protocol/freefall-protocol.v1.json`).

```mermaid
flowchart LR
    subgraph Client["Client: Swift (macOS), Rust (Windows, Linux)"]
        CAP[Capture] 
        AX[Accessibility]
        IN[Input]
        SAFE[Esc-twice and takeover hooks]
    end
    subgraph Brain["Brain: Python (src/freefall)"]
        STT[Speech to text] --> LOOP[Agent loop]
        LOOP --> PROV[Provider adapters]
        LOOP --> GATE[Safety gate]
        GATE --> DISP[Dispatch]
        MCPS[MCP server]
    end
    CAP -- frames --> LOOP
    AX -- element table --> LOOP
    DISP -- command lines --> IN
    SAFE -- stop --> DISP
```

**Execution flow.** Task text or speech goes to the loop. The loop sends a frame, the element table and context to the planner. The planner streams one command per line (`click X Y`, `type "..."`, `press #N`). Each line is parsed, checked by the safety gate (deny rules, always-confirm rules, risk score, risky-name floor) and dispatched as soon as it is complete. The loop waits for the screen to settle and plans again until `done`.

| Part | Location | Notes |
|---|---|---|
| Brain, about 25k lines of Python | `src/freefall` | `brain/loop.py` is 2,203 lines; `cli.py` 1,694; `server/session.py` 1,485 |
| Windows client, about 2.8k lines of Rust | `clients/windows` | plus shared `clients/core` |
| Rust brain port, partial | `clients/brain` | deny rules and command grammar only |
| macOS app | `app/` | Swift, the only full product |
| Older Python Windows path | `act/windows.py`, `capture/displays_win.py` | second, parallel Windows implementation |

## 2. Feature inventory on Windows

| Capability | Freefall on Windows today |
|---|---|
| Interface | Command line only; MSI adds a Start menu entry to a console |
| Modes | Dry-run, background, guide. **Drive mode is refused** |
| Approvals | **None. The headless client denies every confirmation** |
| Capture | Windows.Graphics.Capture, primary monitor or one app |
| UI Automation | Element tree, invoke, toggle, select, set value |
| Stop | Esc twice via low-level hooks |
| Voice | Brain has speech to text; the Rust client has no microphone, no speech output |
| Overlay, drawing | macOS only |
| Real-hardware testing | Upstream says the Windows backends had only been type-checked |

## 3. Worth keeping

- **Safety gate** (`safety/gate.py` and its tests). Hard to rebuild well.
- **Provider adapters:** OpenAI, Anthropic, Gemini (including Live and Computer Use), OpenRouter, DeepSeek, Ollama, LM Studio, vLLM, OpenAI-compatible. No vendor SDKs.
- **Line command grammar.** It works with any vision model, including ones with no tool calling. It is the universal adapter.
- **Windows Rust backends** and their OS seams with fakes.
- **Versioned protocol** with cross-language conformance tests.
- Process binding by pid and start time, password-field exclusion, Private mode that fails closed.
- Hash-pinned dependencies, pinned CI actions, `cargo-deny`.
- Local speech to text, MCP server, saved routines, per-app notes.

## 4. Missing for FALCON

- Desktop app: all ten screens.
- Drive mode with consent, approval prompts, persistent stop button, pause/resume/redirect.
- Overlay and element highlighting.
- Multi-monitor in one session; event-driven UI Automation changes.
- Native app launch and window focus management; clipboard permission.
- Microphone capture and speech output in the Windows path.
- Credential Manager storage (keys are environment variables today).
- MCP **client**, custom tools, plugins, document and file tools.
- Durable history, memory settings, deletion, resume.
- Per-app and per-tool permissions; a proper audit log.
- Alineo delegation.

## 5. Proposed architecture

Keep the Python brain as a bundled sidecar. Build FALCON's app and runtime in Rust and TypeScript around the existing protocol. Rewriting the brain would discard the tested gate and providers before anything runs on Windows. Revisit a Rust brain later, continuing `clients/brain`.

```mermaid
flowchart TB
    UI[React UI, TypeScript strict] <-- Tauri IPC --> HOST[Tauri 2 host, Rust]
    HOST --> RT[falcon-runtime: capture, UIA, input, windows, hooks]
    HOST --> OVL[Overlay window]
    HOST --> SEC[Credential Manager, permissions, audit log]
    HOST <-- "authenticated loopback WebSocket" --> BRAIN[Brain sidecar, Python]
    BRAIN --> PROV[Model providers]
    BRAIN --> TOOLS[Tool registry and MCP client]
    BRAIN <-. "optional, stdio" .-> BRIDGE[Alineo bridge, TypeScript]
    BRIDGE <-.-> SBX[OpenSandbox containers in Docker]
```

Rules:

1. The model never gets a shell on the host. It can only emit typed actions.
2. Internal actions are a typed schema (plan, request permission, execute, observe, verify). The line grammar and native tool calls are two encodings of it.
3. The **host enforces permissions**, not only the brain. A compromised or confused brain cannot bypass an approval.
4. Sandboxes never touch the desktop. What they return is untrusted data.
5. Standalone mode is the default. Alineo is off until the user turns it on.

## 6. Dependencies and compatibility

### This machine

| Tool | State |
|---|---|
| Windows 11, Node 24, Bun 1.3, git, winget, uv | present |
| Docker 29, WSL 2 | present (Docker backend was stopped) |
| Rust, MSVC C++ Build Tools | **missing**, needed for Phase 1 |
| Python 3.11+ | **missing** (3.10 found) |

### Windows support

- Capture needs Windows 10 1903 or later. Hiding the yellow capture border is not available on Windows 10; FALCON keeps it anyway as a recording indicator.
- Windows 10 reached end of support in October 2025 (extended updates aside). Test it, but treat Windows 11 as primary.
- Tauri 2 needs WebView2, preinstalled on Windows 11.
- A non-elevated process cannot control or reliably observe input to administrator windows, or the UAC secure desktop. FALCON should pause there, not elevate.
- Unsigned builds trigger SmartScreen and Smart App Control. Public release needs code signing.
- Upstream skips about 36 brain tests on Windows (`tests/conftest.py`), including element and confirmation tests that hard-code `/tmp`. Fix these early.

### Licensing

Freefall is MIT: keep its copyright notice and credit it, including the `aievolutionpl` key-mapping port it cites. Recommendation: license FALCON as MIT too. Alineo is Apache-2.0, compatible as a dependency. A full third-party licence list is generated in Phase 6.

### Alineo

`alineo` 0.9.0 on npm (published 2026-12-14), Apache-2.0, TypeScript. It runs a coding agent harness (Pi) inside OpenSandbox containers, so it needs Docker.

- Documented: `Alineo.start`, `prompt`, `steer`, `followUp`, `abort`, `spawn`, `Alineo.resume`, `reattach`, `close`.
- `alineod` offers HTTP and SSE run and agent routes.
- **Not documented in the pages read:** Windows host support and the exact checkpoint call. Verify both against the package before Phase 4.
- It is young (0.x). Pin exact versions and keep it behind one `Delegator` interface.

### Naming

"Falcon" is already used by CrowdStrike's Windows security product and TII's Falcon models. Check trademarks before a public release.

## 7. Security risks

| Risk | Current state | Mitigation |
|---|---|---|
| Prompt injection from screen or documents | Prompt tells the model to distrust it; gate checks actions | Also enforce in the host; treat sandbox and MCP output as untrusted; require approval when a task reaches a new app or destination |
| Local process connects to the brain | Loopback and browser-origin block; no client token seen on the session socket | Per-launch secret, checked on connect |
| Gate misses a harmful click | Rules plus a model score; heuristics can miss | Per-app allow list; approval by default for consequential categories; never claim the gate is complete |
| Screen data sent to providers | Disclosed; Private mode exists | Explicit consent, visible indicator, app exclusions, local models |
| Logs hold prompts and typed text | `runs/*.jsonl` in plain files | Redaction, user-only ACLs, retention limit, delete in UI |
| Secrets | Environment variables | Windows Credential Manager |
| Stop fails over an elevated window | Known upstream | Detect elevated foreground and release all input; document it |
| Third-party MCP tools | Not present | Per-tool grants, no desktop access, network off by default |
| Sandbox needs a model key | Alineo specs pass keys through `env` | Use a separate, low-limit key; check whether its vault package can inject at egress |

The separate requirement to confirm sends, payments, deletions, installs, security changes and publishing is only partly covered today: installs and security-setting changes need their own rules.

## 8. Roadmap

Each phase ends with tests run on Windows, docs updated, and a plain list of what works.

| Phase | Work | Done when |
|---|---|---|
| 1a Baseline | Install toolchain, import Freefall, build the Rust client and brain, run tests | Failures listed with causes |
| 1b Runtime | Run capture, UIA, input and hooks on a real desktop; fix; drive mode; multi-monitor; launch and focus | A typed and clicked task in Notepad passes end to end; Esc twice stops it |
| 2 AI | Typed actions, one vision model live, verify step, streaming, cancel, authenticated socket, Credential Manager | A real model completes a three-app task with approvals enforced by the host |
| 3 Desktop | Tauri app, approvals, timeline, preview, overlay, push to talk, speech output | A new user completes a task without a terminal |
| 4 Alineo | Bridge, delegation, resume, steering | Research-to-spreadsheet example works; everything else works with Docker off |
| 5 Advanced | MCP client, plugins, memory, workflows, recovery | Each feature has tests and a permission story |
| 6 Release | Installer, signing, security review, docs, templates | Clean-machine install succeeds |

Remove `app/` (macOS) and `clients/linux` once Windows reaches parity on the shared tests, not before.

## 9. Proposed layout

```
falcon/
  apps/desktop/            Tauri 2 app
    src/                   React, TypeScript
    src-tauri/             host: IPC, permissions, secrets, audit, overlay
  crates/
    falcon-runtime/        capture, uia, input, windows, hooks (from clients/windows)
    falcon-session/        session, privacy, safety (from clients/core)
    falcon-protocol/       wire types (from clients/protocol)
  brain/                   Python engine (from src/freefall)
    falcon/{agent,providers,safety,tools,memory,voice,server}
  integrations/alineo/     optional TypeScript bridge
  protocol/                JSON Schema, source of truth
  tests/                   integration and Windows end-to-end
  docs/                    architecture, threat model, privacy, roadmap
```

## Sources

[freefall.run](https://freefall.run/) · [OpenAI Skydive announcement](https://openai.com/index/meet-skydive/) · [alineo.tech](https://alineo.tech/) · [Alineo agent API](https://docs.alineo.tech/docs/agent/api-reference/agent) · [Alineod](https://docs.alineo.tech/docs/alineod) · [Alineo on GitHub](https://github.com/DrejT/alineo)
