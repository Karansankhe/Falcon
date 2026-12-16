# FALCON

**Your computer. Your AI. Your control.**

An open-source, model-agnostic agent that operates a Windows 10/11 desktop from plain-language instructions, asking before it does anything consequential. MIT licensed. Early software: watch it while it works.

![FALCON running a task, with its mascot](docs/images/app.png)

## Documentation

| Guide | For |
|---|---|
| [User guide](docs/USER_GUIDE.md) | Install, connect a model, run tasks, permissions, troubleshooting |
| [Using Alineo](docs/ALINEO.md) | The optional sandbox for research and code |
| [Developer guide](docs/DEVELOPMENT.md) | Code layout, tests, adding providers and actions |
| [How it can be improved](docs/ROADMAP.md) | Open work, where to start |

## What it does

- Reads windows and controls through UI Automation, and screenshots the window it is working in if you allow it.
- Focuses windows, launches apps, clicks, types, presses keys and scrolls.
- Asks for approval according to per-app rules and the kind of action; refuses terminals, elevated windows and password fields.
- Stop with **Esc twice**; taking over the mouse or keyboard also stops it. Pause, redirect, approve and reject from the app.
- Push-to-talk and spoken results, task history you can delete, an audit log without typed text.
- An animated falcon mascot in the app, and in the screen corner while a task runs.
- MCP tools, and optional delegation to an [Alineo](https://alineo.tech) sandbox. FALCON works without either.

## Models

Set `provider:model` in Settings.

| Provider | Key |
|---|---|
| `gemini` (default `gemini:gemini-2.5-flash`) | `GEMINI_API_KEY` or `GOOGLE_API_KEY` |
| `openai` | `OPENAI_API_KEY` |
| `anthropic` | `ANTHROPIC_API_KEY` |
| `openrouter` | `OPENROUTER_API_KEY` |
| `deepseek` | `DEEPSEEK_API_KEY` |
| `ollama`, `lmstudio`, `vllm` | none (local) |
| `openai-compatible` | `FALCON_API_KEY`, with `FALCON_BASE_URL` |

Keys saved in the app go to Windows Credential Manager and take priority over environment variables. `FALCON_BASE_URL` overrides any provider's address.

**Only Gemini has been run against a real service.** The others share three request formats that have not been tried against their servers.

## Build and run

Needs Windows 10 or 11, [Rust](https://rustup.rs), Visual Studio C++ Build Tools with a Windows SDK, [Bun](https://bun.sh) and WebView2.

```powershell
cd apps/desktop
```

```powershell
bun install
```

```powershell
bun run tauri dev
```

`bun run tauri build` makes an unsigned installer in `target/release/bundle/nsis`.

In the app: turn on **Computer control**, optionally **Screenshots**, and type a task. The [user guide](docs/USER_GUIDE.md) walks through it.

## Tools (optional)

In Settings, or `%APPDATA%\dev.falcon.desktop\tools.json`:

```json
{
  "mcp": [{ "name": "files", "command": "node", "args": ["server.mjs"], "allow": [] }],
  "delegate": ["bun", "C:/path/to/FALCON/integrations/alineo/bridge.ts"]
}
```

A tool not listed in `allow` asks each time.

**Alineo** setup, cost and cleanup are in [Using Alineo](docs/ALINEO.md). The sandbox receives your model key, so use one with a low limit.

## Tested

On Windows 11, one 1920×1080 display: unit and integration tests; real capture, typing, clicking, scrolling, rejection and emergency stop; small Gemini tasks through the engine; and through the desktop app, a Calculator task, pause, redirect, spoken replies, the status overlay, and voice input using a recorded clip in place of the microphone. Delegation to an Alineo sandbox ran a command and returned its output through the app, in about 3 minutes.

**Not tested:** Windows 10, several monitors or mixed DPI, a real microphone and its permission prompt, real MCP servers, the installer, and every provider except Gemini.

## Limits

- Risky controls are recognised by words in about a dozen languages, not all. Unnamed buttons ask on English Windows.
- One action per model turn, so tasks are slow, and apps set to Ask prompt on every click. Set an app to Allow in Settings to prompt only for risky actions.
- A model can report old on-screen results as new. FALCON marks an answer "not confirmed on screen" when the model's evidence is not visible.
- Controls that expose no accessibility name need screenshots.
- No saved workflow templates (re-run or resume from History), on-screen annotations or background tasks yet.

## More

[Architecture](docs/ARCHITECTURE.md) · [Decision records](docs/adr/README.md) · [Performance](docs/PERFORMANCE.md) · [Readiness scorecard](docs/SCORECARD.md) · [Support](SUPPORT.md) · [Threat model](docs/THREAT_MODEL.md) · [Privacy](docs/PRIVACY.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Third-party licenses](docs/THIRD_PARTY.md)

## Roadmap

See [How it can be improved](docs/ROADMAP.md).
