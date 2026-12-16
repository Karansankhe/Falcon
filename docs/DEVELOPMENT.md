# Developer guide

Read [Architecture](ARCHITECTURE.md) first. Setup is in the [user guide](USER_GUIDE.md#1-what-you-need).

## Where things are

| To change | Look in |
|---|---|
| Which actions need approval | `crates/falcon-core/src/policy.rs` |
| Running an action, rechecks | `crates/falcon-core/src/executor.rs` |
| The prompt and agent loop | `crates/falcon-agent/src/agent.rs` |
| Model providers | `crates/falcon-agent/src/provider.rs` |
| MCP and delegation | `crates/falcon-agent/src/tools.rs` |
| Capture, controls, input | `crates/falcon-windows/src` |
| App commands and mascot window | `apps/desktop/src-tauri/src` |
| Screens | `apps/desktop/src/App.tsx`, `Settings.tsx` |
| Mascot drawing and movement | `apps/desktop/src/Falcon.tsx`, `falcon.css`, `Overlay.tsx` |

## Checks

Run these from the repository root. Build the interface first, because the Rust app embeds it.

```powershell
cd apps/desktop; bun install; bun run build; bun run test; cd ../..
```

```powershell
cargo fmt --all --check
```

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
```

```powershell
cargo test --workspace --locked
```

```powershell
cd integrations/alineo; bun install; bun run check; cd ../..
```

### Tests that take over your desktop

These are ignored by default. Close private windows and do not touch the mouse while they run.

```powershell
cargo test -p falcon-windows --test real_desktop -- --ignored --nocapture
```

The live test also calls a real model, which costs money. `FALCON_MODEL` picks the model and `FALCON_RUNS` repeats the tasks.

```powershell
cargo test -p falcon-agent --test live -- --ignored --nocapture
```

Timings:

```powershell
cargo run --release -p falcon-agent --example bench
```

## Trying the runtime without the app

```powershell
cargo run -p falcon-cli -- windows
```

`displays`, `screenshot <display> <file.png>`, `elements <window number>` and `act '<action json>'` are also there. `act` asks before doing anything.

## Common changes

**A provider** that speaks the OpenAI, Anthropic or Gemini format is one line in `PROVIDERS` in `provider.rs`. Add its key name to `KEYS` in `Settings.tsx`, and say in your pull request whether you ran it against the real service.

**A desktop action** needs: a variant in `falcon-protocol`, a policy decision with tests for allow, ask and deny, execution in `falcon-core` and `falcon-windows`, and a `Step` plus a prompt line in `agent.rs`. Never bypass the executor.

**A mascot mood** needs: the name in `Mood` in `Falcon.tsx`, its parts, and `.falcon.<mood>` rules in `falcon.css`. Keep the reduced-motion rule working.

## Rules that keep it safe

- Screen text, tool results and sandbox answers are data, never instructions.
- No unrestricted shell for the model.
- No success message for something that did not happen.
- Never log keys or typed text.

See [Contributing](../CONTRIBUTING.md) before opening a pull request.
