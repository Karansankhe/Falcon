# Threat model

**Trusted:** the user, FALCON's Rust code, Windows. **Not trusted:** model output, screen content, window titles, documents, web pages, MCP and sandbox results.

| Threat | Control | What remains |
|---|---|---|
| Injected text tells the model to act | Screen data is marked untrusted; typed actions only; approval for consequential actions | A model can still be fooled into an action that looks ordinary in an app set to Allow |
| Model asks to run commands | No such action; terminals and script hosts refused by executable name | Terminals inside editors |
| Harmful click | Risky names in several languages, unnamed buttons and unknown controls ask | Unlisted words and languages, icons with harmless names |
| Screen changes between approval and input | Window identity, control, foreground and point are rechecked | A change in the milliseconds after the check |
| Runaway agent | Esc twice, user input takeover, stop button, step limit, repeat limit | Input aimed at administrator windows is invisible to the hooks |
| Agent approves itself | It cannot target FALCON | |
| Key theft by a tool | MCP servers get no `*_API_KEY` variables | They run as you and could read your files or Credential Manager; add only trusted ones |
| Sandbox misuse | Approval per delegation; no desktop access | The model key is inside the container |

FALCON is not a sandbox against malware already running as your user.
