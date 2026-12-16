# User guide: running FALCON on your PC

From a fresh clone to a finished task. For the optional sandbox, see [Using Alineo](ALINEO.md).

## 1. What you need

| Tool | Why | Check |
|---|---|---|
| Windows 10 or 11 | FALCON uses Windows APIs. Only Windows 11 has been tested | `winver` |
| [Rust](https://rustup.rs) 1.88 or newer | Builds the engine | `cargo --version` |
| Visual Studio C++ Build Tools with a Windows SDK | Linker for Rust on Windows | Visual Studio Installer |
| [Bun](https://bun.sh) | Builds the interface | `bun --version` |
| WebView2 runtime | Shows the interface; Windows 11 includes it | |
| A model | A cloud API key, or a local server such as Ollama | |

## 2. Build and start

In the folder where you cloned the repository:

```powershell
cd apps/desktop
```

```powershell
bun install
```

```powershell
bun run tauri dev
```

The first build compiles every dependency and takes several minutes.

To make an installer instead:

```powershell
bun run tauri build
```

It is written to `target/release/bundle/nsis` at the repository root. It is unsigned, so SmartScreen warns, and it has not yet been tried on a clean PC.

## 3. Connect a model

The default is `gemini:gemini-2.5-flash`.

**Cloud model.** Open **Settings → API keys**, pick the key name, paste your key and save. It goes to Windows Credential Manager. An environment variable of the same name also works; a saved key wins.

**Local model.** Start your server, then set **Settings → Model** to `ollama:<model>`, `lmstudio:<model>` or `vllm:<model>`. No key is needed. A model that reads images is needed for screenshots.

**Another OpenAI-compatible service.** Set the model to `openai-compatible:<model>`, set the environment variable `FALCON_BASE_URL` to its address, and `FALCON_API_KEY` if it wants a key. Restart FALCON after changing environment variables.

`FALCON_BASE_URL` overrides the address of **every** provider. Unset it when you switch back, or your next provider's key is sent to that address.

Only Gemini has been run against a real service. If another provider fails, please open an issue with the error text (never the key).

## 4. Run your first task

1. On **New task**, turn on **Computer control**. It is off at every start.
2. Optionally turn on **Screenshots**. Only the window being worked on is captured. Window and control names are sent to the model either way.
3. Type `Open Calculator and multiply 37 by 48` and press **Send**.
4. When FALCON asks, read the question and choose **Allow once** or **Reject**.
5. Follow the timeline. The falcon in the screen corner shows the current step; clicks pass through it, and it is left out of screen captures.

Leave the mouse and keyboard alone while it acts: touching them stops the task.

### Controlling a running task

| You want to | Do this |
|---|---|
| Stop now | Press **Esc twice**, or **Stop**. Then **Stopped. Reset** before the next task |
| Pause | **Pause**, then **Continue** |
| Change the task | Type the new instruction and **Send** while it runs |
| Speak | Hold **Hold to talk**, speak, release. The recording goes to your model provider to be transcribed |
| Hear the answer | Turn on **Speak results** |

An answer ending in **(not confirmed on screen)** means FALCON could not find the model's evidence on screen. Check it yourself.

## 5. Permissions

Every app starts as **Ask**. Change it under **Settings → App permissions**.

| Rule | Effect |
|---|---|
| Ask | Each click, keystroke, scroll and focus asks |
| Allow | Ordinary actions run; risky ones still ask |
| Block | No actions, and the model is not told the app's windows exist |

Starting an app always asks. So do risky actions: buttons such as send, delete, buy or publish, Enter and Delete, closing shortcuts, unnamed buttons, and clicks on anything that cannot be identified. FALCON refuses to type into password fields, to send input to terminals, to act on windows run as administrator, and to operate itself.

Risk is recognised from words and control types, so it can miss a button. Watch what you allow. Details are in the [threat model](THREAT_MODEL.md).

## 6. History and your data

**History** lists finished tasks: **Run again**, **Resume** an unfinished one, or delete them. They are kept for 30 days by default (Settings).

Files are in `%APPDATA%\dev.falcon.desktop`:

| File | Contents |
|---|---|
| `settings.json` | Model, app rules, how long history is kept |
| `tools.json` | MCP servers and delegation |
| `history.jsonl` | Tasks and their outcomes |
| `audit.jsonl` | Actions taken. Typed text is not recorded |

Keys are in Windows Credential Manager, under **Generic Credentials**, named `FALCON/...`. See [Privacy](PRIVACY.md) for what leaves your PC.

## 7. MCP tools

In **Settings → Tools and delegation**:

```json
{ "mcp": [{ "name": "files", "command": "node", "args": ["C:/path/server.mjs"], "allow": [] }] }
```

Every tool call asks unless the tool is listed in `allow`. A server is an ordinary program with your user rights: add only ones you trust. Variables ending in `_API_KEY` are removed from its environment. No third-party MCP server has been tested yet.

## 8. Troubleshooting

| Message or symptom | What to do |
|---|---|
| `no API key: set ...` | Save the key in Settings, or set the environment variable and restart |
| `... error 429` or `503` | The provider is busy or your quota is used up. FALCON already tried three times; wait |
| `computer control is off` | Turn on **Computer control** |
| `... runs as administrator` | FALCON will not drive elevated windows. Start that app normally |
| Stops on its own | You touched the mouse or keyboard, or pressed Esc twice |
| `a different control is at that point` | The screen changed before the click. FALCON refused it; run the task again |
| It cannot see a button | The app gives it no accessibility name. Turn on **Screenshots** |
| Build fails at `link.exe` | Install the C++ Build Tools and Windows SDK |

## 9. Remove it

Uninstall FALCON from Windows Settings (or delete the clone), delete `%APPDATA%\dev.falcon.desktop`, and remove the `FALCON/...` entries from Credential Manager.
