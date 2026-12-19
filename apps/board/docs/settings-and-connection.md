# Board: connection status and settings

Status: built on 2026-12-19 in the `board-prototype` branch. Sections 1 to 7 are the proposal as
written before the work. Section 8 says what was built and where it differs from the proposal.

## 1. Summary

The board has no settings now and almost no connection feedback. Build in this order:

1. **Connection status.** Fix what the top bar says and what it hides. This is the larger gain.
2. **A settings dialog.** Small, opened from the top bar. It holds the daemon URL, token, default
   agent and graph options.
3. **Not yet:** a full settings page, a settings search, theme options. There are too few settings.

## 2. What the code does today

### 2.1 Connection

| Fact | Where |
|---|---|
| State holds `online: bool`, `status: String` and `base: String`. | `src/model.rs:192-194` |
| One loop polls `GET /runs` every 2 s (`recv_timeout(2 s)`). | `src/api.rs:303-323` |
| `online` becomes `false` only when `GET /runs` fails. Any success sets it `true`. | `src/api.rs:437-442`, `478` |
| The top bar shows a dot, "Daemon online" or "Daemon offline", and `status` (cut to 120 chars). | `src/main.rs:253-306` |
| `status` is one shared line. Errors, notes ("Sent.") and progress ("Sending…") all write to it. | `src/model.rs`, `src/api.rs` |
| The URL and token come from `ALINEOD_URL` and `ALINEOD_TOKEN`. They are read once in `main()`. | `src/main.rs:1267-1271` |
| `Client` keeps `base` and `token` as private fields. Nothing can change them at run time. | `src/api.rs:50-54` |
| Errors come out as `cannot reach alineod: …` or `<code> from <url>: <body>`. | `src/api.rs:105-116` |
| `alineod` has `GET /health` returning `{"ok":true}`. It needs no token. | `alineod/src/app.ts:34`, `auth.ts:121` |

### 2.2 Problems found

1. **A new error hides the old one.** A "Sent." note can overwrite "cannot reach alineod". The user
   cannot tell if the daemon is down or a single action failed.
2. **The board cannot tell a dead daemon from a bad token.** Both appear as one string. `/health`
   needs no token, so a probe of `/health` then `/runs` can separate them.
3. **Event streams appear to stay closed after a drop.** `watch()` ends when the stream ends or
   fails. `streams.insert(run.id)` never removes the id, so the loop does not open that stream
   again (`src/api.rs:451-454`, `525-540`). If the daemon restarts, approvals for open runs may
   stop arriving until the board restarts. I have not reproduced this. Test it first.
4. **A stream failure does not change `online`.** `watch()` writes only to `status`
   (`src/api.rs:520-522`). The dot can stay green while approvals are cut off.
5. **No stale-data cue.** After a drop the graph and chat keep their last data with no mark.
6. **The URL cannot change without a restart.** The user must quit and set an environment variable.

### 2.3 Settings that exist as hidden inputs

| Setting | Today | Source |
|---|---|---|
| Daemon URL | `ALINEOD_URL`, default `http://127.0.0.1:4600` | `src/main.rs:1267` |
| Token | `ALINEOD_TOKEN`, optional | `src/main.rs:1268` |
| Agent specs folder | `ALINEO_AGENTS_DIR`, then `XDG_CONFIG_HOME`, then `~/.config/alineo/agents` | `src/model.rs:147-155` |
| Default spec for New run | none. `s.spec` is an index, reset on every start | `src/model.rs:212` |
| Minimap | on when the canvas is 520 pt wide or more | `src/flow/minimap.rs` |
| Node positions | kept for the session only | `src/flow/mod.rs` |

The Alineo CLI already keeps its own config in `~/.config/alineo/config.json`
(`serverUrl`, `agentsDir`, `defaults.resources`). That file is for the CLI and the sandbox server,
not for `alineod`. Do not write to it. The board needs its own file.

### 2.4 What Rune gives us

- `El::modal(click_outside, dismiss)` and `modal_tx` make an element a modal that closes on an
  outside click (`rune-el/src/el/focus/modal.rs:72-77`).
- `rune-kit-core` has `overlays/dialog`, `overlays/popover_widget` and `overlays/menu`. I did not
  check if the board can use `rune-kit-core` as a dependency. It uses only `rune` today.
- The board already draws its own dropdown, `spec_menu` (`src/main.rs:918`). It closes only when
  the user picks an item. It has no click-outside close and no Escape key.
- There is no ready switch, slider or segmented control in what I found. The board draws its
  own controls. A switch is a small `el()` with a moving knob.

## 3. Design research

Sources are summaries from web search results. I read the summaries and did not open every page.

### 3.1 Settings

- **Open settings in a dialog on desktop.** KDE advises a dialog window for a desktop app's
  settings. [KDE HIG, settings](https://develop.kde.org/hig/platform/settings). Microsoft advises
  a full-window settings page with one entry point.
  [Microsoft, app settings](https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings).
  The board is small, so a dialog fits better.
- **Show simple settings first. Put the rest behind a step.** NN/g: hide secondary options so
  novices make fewer mistakes. The hard part is the split between first and second level.
  [NN/g, progressive disclosure](https://www.nngroup.com/articles/progressive-disclosure/).
  [KDE HIG, powerful when needed](https://develop.kde.org/hig/powerful_when_needed/).
- **Keep a task's options inside that task.** Apple: if an option affects one task only, put it in
  the task and not in a settings panel.
  [Apple HIG, settings](https://developer.apple.com/design/human-interface-guidelines/settings.md).
  For us: the agent picker stays in the New-run screen. Settings holds only the default.
- **Apply independent settings at once. Use Apply only for linked values.** This is a forum
  opinion and not a standard.
  [KDE forum](https://discuss.kde.org/t/why-wont-settings-automatically-apply-changes/51669.md).
  The URL and token are linked. They need one Apply. The graph options apply at once.
- **Tell the user when a change needs a restart.** Chrome DevTools does this for its language
  setting. [Chrome DevTools settings](https://developer.chrome.com/docs/devtools/settings).
- **Offer a way to find a setting by name.** Chrome has a Command Menu for it. With 6 settings
  the board does not need this.

### 3.2 Connection status

- **Wait before the banner.** Stream's chat SDK shows "Reconnecting…" only if the drop lasts about
  5 s. Most drops end in under 1 s. [Stream, connection status](https://getstream.io/chat/docs/sdk/react/features/app-experience/connection-status/).
- **Name the cause.** "Waiting for network…" differs from "Reconnecting…". The text must say which
  one it is. Same source.
- **Show a persistent mark and a short message.** Vaadin shows a message on each change, then
  shrinks it to a mark that can grow on hover.
  [Vaadin, connection indicator](https://vaadin.com/docs/next/hilla/lit/reference/connection-indicator).
- **Say what still works.** web.dev: tell users which parts of the app work now.
  [web.dev, offline UX](https://web.dev/articles/offline-ux-design-guidelines).
- **Mark stale data.** Oracle suggests graying out content that may be old.
  [Oracle, offline pattern](https://www.oracle.com/webfolder/ux/mobile/pattern/offline.html).
- **Make the state readable by a screen reader.** Next.js uses `role="status"` for its banner.
  [Next.js, offline support](https://nextjs.org/docs/app/guides/offline-support). Colour alone
  must not carry the meaning. Use a word as well.

## 4. Proposal

### 4.1 Connection status (do first)

**States.** One enum replaces `online: bool`. The enum name and variants are proposals.

| State | Meaning | Top-bar text | Dot |
|---|---|---|---|
| `Connecting` | first poll not done | "Connecting…" | grey |
| `Online` | `/runs` answers | "Connected" | green |
| `Reconnecting` | poll failed for 5 s or more, `/health` also fails | "Cannot reach alineod. Retrying…" | amber |
| `Rejected` | `/health` works, `/runs` returns 401 or 403 | "alineod rejected the token" | red |
| `Degraded` | `/runs` works, an event stream is closed | "Approvals are paused. Reconnecting…" | amber |

**Rules.**
- Show the amber or red state only after 5 s. A shorter drop shows nothing. (Stream's pattern.)
- Keep the last data on screen. Dim the graph a little and add "Last updated 12 s ago" while the
  state is not `Online`. Do not clear the graph.
- Show a count of seconds to the next try. Add a "Retry now" button.
- Separate **connection state** from **notes**. Notes ("Sent.", "Sending…") go to a transient
  line. The connection state keeps its own mark and is never overwritten.
- `Rejected` has one action: "Open settings". It opens the dialog on the token field.
- Reopen the event stream when it ends. Remove the run id from `streams` when `watch()` returns.
  Use a back-off of 1 s, 2 s, 4 s, up to 30 s.
- Add `role`/`description` text on the indicator for accessibility. Rune has `.description(...)`
  and the board already uses it on the close button.

**Code touch points:** `src/model.rs` (state enum), `src/api.rs` (`refresh`, `watch`, a `/health`
probe), `src/main.rs` (`topbar`).

### 4.2 Settings dialog (do second)

**Entry.** A gear button in the top bar, left of the close button. Shortcut: `Ctrl+,`. Escape and an
outside click close it. Use `El::modal_tx(true, …)`.

**Layout.** One column, 420 pt wide, on a scrim. Two groups. No sidebar and no tabs. A sidebar
helps only when there are more than about 10 settings.

```
Settings                                              ×

Connection
  Daemon URL     [ http://127.0.0.1:4600          ]
  Token          [ ••••••••••            ] [Show]
                 Status: Connected          [Test]
                                           [Apply]

New run
  Default agent  [ starter-bugfix-agent   ▾ ]

Graph
  Minimap        ( • )  on
  Layout         [ Reset node positions ]

                                      Board 0.0.1
```

**Rules.**
- URL and token are linked. Show one **Apply** button. Disable it until the value changes.
  Apply runs a test first. If the test fails, keep the old connection and show the error under
  the field. Do not drop a working connection for a typing mistake.
- **Test** calls `/health`, then `/runs`. It reports one of the states in 4.1.
- Default agent, minimap and Reset apply at once. No Save button for them.
- Mask the token. A Show toggle reveals it. Never print it to the status line or to a log.
- Show a short reason under each field. Example: "The address of `alineod`. Default
  `http://127.0.0.1:4600`."
- Say "Set by environment variable `ALINEOD_URL`" when an environment variable gave the value
  and the user has not saved one. Priority: saved file, then environment, then default. Or the
  reverse. See question 2 in section 6.

**Storage.** A new file `~/.config/alineo/board.json` (use `XDG_CONFIG_HOME` as `load_specs` does).
Fields: `daemonUrl`, `token`, `defaultSpec`, `minimap`. The token in plain text needs mode `0600`.
Say this in the dialog. A keyring is out of scope.

**Code touch points:** a new `src/settings.rs` (load, save, defaults), `src/api.rs` (a command
`Reconnect { base, token }` so the worker swaps its `Client`), `src/main.rs` (dialog view, gear
button, key), `src/flow/view.rs` and `minimap.rs` (the minimap switch).

### 4.3 Things to skip for now

- Theme choice. The design system is light mode only (`src/design.rs`).
- A settings page with a sidebar and a search box.
- Per-agent settings. They belong in the stats panel or the New-run screen.
- Notification settings. I did not check if Rune can send desktop notifications.

## 5. Work order

| # | Step | Size | Test |
|---|---|---|---|
| 1 | Connection enum, 5 s delay, separate notes from state | small | unit test the state machine with a fake clock |
| 2 | `/health` probe and the `Rejected` state | small | serve 401 with `serve_once` (exists in `api.rs` tests) |
| 3 | Reopen event streams with back-off | small | stop and start `alineod`, watch for approvals |
| 4 | Stale mark and "Retry now" | small | headless snapshot with a new scene `offline` |
| 5 | `settings.rs` and the saved file | small | round-trip test, missing-file test |
| 6 | Dialog view and gear button | medium | snapshot scenes `settings`, `settings-error` |
| 7 | `Reconnect` command, Test and Apply | medium | worker test with two fake servers |

Steps 1 to 4 do not depend on 5 to 7. Ship them first in one PR. The dialog is a second PR.

## 6. Open questions

1. Is a token in `board.json` acceptable, or must it stay in the environment only?
2. If the environment variable and the saved file disagree, which wins? I suggest the saved file,
   because the user chose it in the UI. The dialog must then say where the value came from.
3. Does the Rune checkout allow `rune-kit-core` dialogs, or do we draw our own with `.modal_tx`?
   Check before step 6.
4. Should the board keep the last run open after a restart? It is outside this proposal.

## 7. What I did not check

- I did not run `alineod` down and up to confirm problem 3 in section 2.2.
- I did not test any Rune overlay widget.
- I did not read the full text of the sources in section 3. I used search summaries.
- I found no source on the settings of Linear, Zed or VS Code. The advice above comes from OS and
  framework guides.

## 8. What was built

Both parts are in. Files: `src/connection.rs`, `src/settings.rs`, `src/dialog.rs`, and edits to
`src/api.rs`, `src/model.rs`, `src/main.rs`, `src/swarm.rs` and `src/flow/minimap.rs`.

### 8.1 Where it differs from the proposal

| Proposal | Built |
|---|---|
| A `/health` probe on every poll. | The poll is `GET /runs`. A 401 or 403 there already tells "refused token" from "not there". `/health` runs only in Test and Apply, where it tells "no daemon at this address" from "daemon, but refused". |
| A count of seconds to the next try. | Not built. The board polls every 2 s, and "Retry now" polls at once and opens every event stream again. |
| Dim the graph while offline. | Not built. The graph shows an "Out of date · N s ago" badge, and the top bar shows "data from N s ago". |
| Priority of saved file and environment: open question. | The saved value wins, then `ALINEOD_URL` and `ALINEOD_TOKEN`, then the default. The dialog says when a value comes from the environment. |
| Token in the file: open question. | Built as proposed: plain text in `board.json`, mode 0600. The dialog says so. Question 1 in section 6 stays open. A "no" needs a small change: stop saving the token. |
| Test button and Apply button. | Same. Enter in either field runs Apply. Apply uses the new address only if the check passes. |

### 8.2 Behaviour

- **Health states:** Connecting, Online, Reconnecting, Rejected, Degraded. A failed poll shows
  after 5 s. A refused token shows at once. The rules are in `src/connection.rs`.
- **Notes and state:** the top bar keeps the connection state apart from the note line
  ("Sent.", "Sending…"). A note can no longer hide "cannot reach alineod".
- **Event streams:** when a stream ends, the worker opens it again after 1 s, 2 s, 4 s, up to 30 s.
  This fixes problem 3 in section 2.2. An event reader of an old address stops when the user
  applies a new one.
- **Dialog:** the gear is a "Settings" text button in the top bar. Ctrl+, opens and closes it.
  Escape and a click outside close it. The address field has the caret when the dialog opens.
- **Layout:** the dialog is 960 pt wide. The left side holds the connection and the graph options.
  The right side lists the saved agents and shows the selected spec from its file: title, name,
  description, harness, provider, model, packages, CPU, memory, environment names and the setup
  steps with their commands. A literal `env` value is never shown, because it may be a secret.
  A `${NAME}` placeholder is shown as it is.
- **Spec editor:** "Edit JSON" (Ctrl+E) opens the raw file in a text field, like a settings.json.
  The line under it says if the JSON is valid and points at the line of a syntax error. Save
  (Ctrl+S) needs valid JSON that is an object with a `name`. alineod checks the rest with its
  full schema when a run starts, and the board shows what it says. Save keeps the old file as
  `<name>.json.bak`, writes the new file whole and keeps the file's permissions. Escape and a
  click outside do not close the dialog while an edit is unsaved. The board uses the new spec the
  next time a run starts. A run that is already going keeps the spec it started with.
- **Saved at once:** default agent ("Start new runs with this agent"), minimap switch.
  **Reset** puts nodes back to the layout.
- **File:** `~/.config/alineo/board.json`. A broken file is not overwritten: the board shows the
  error and uses the environment and the defaults.

### 8.3 Checks

- `cargo fmt --check`, `cargo clippy --all-targets` and `cargo test` pass. 46 tests, 24 of them new.
  They cover the health rules, the stream back-off, `probe` against a stand-in server (accepted,
  refused token, server error, no server) and the settings file.
- Headless scenes: `offline`, `rejected`, `degraded`, `settings`, `settings-error`.
- Live, against the real `alineod` on port 4600, with the keyboard:
  - Start on a closed port: the bar shows "Connecting…", then "Cannot reach alineod" and
    "Retry now" after about 7 s.
  - Ctrl+, opens the dialog. Typing and Backspace edit the address.
  - Enter with `http://127.0.0.1:4600`: the board connects, lists the runs and writes
    `board.json` with mode 0600.
  - Enter with a closed port: the dialog says "The board keeps the old address", the board stays
    connected, and the file does not change.
  - Escape closes the dialog.

### 8.4 Not checked

- Mouse clicks on the dialog (Test, Show, the switch, the agent list, Reset). No tool here sends
  mouse clicks. The handlers are the same kind as the ones that work in the board.
- The token field with a real token, and the "Show" button.
- A restart of the real `alineod` while the board runs. The stream back-off has unit tests only.
- The `Rejected` state against a daemon that needs a token. It has a unit test and a scene.
- Windows and macOS. Ctrl+, uses the text-with-modifier form that Rune gives for punctuation keys.
  I saw it work on Linux only.
