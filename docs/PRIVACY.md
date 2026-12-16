# Privacy

FALCON has no account, server or telemetry of its own.

## What is sent, and to whom

Only while a task runs, to the model provider you chose:

- your instruction and messages, and the task's earlier steps;
- titles and app names of open windows, except apps you blocked;
- names of the controls in the window being worked on;
- with screenshots allowed, an image of that window;
- with voice input, the recording, for transcription.

A local provider (Ollama, LM Studio, vLLM) keeps all of this on your PC. MCP servers receive what the model puts in a tool call, after you approve it. Alineo delegation sends the task text and your Gemini key into a local container, whose agent calls the model provider. Alineo's CLI has its own anonymous telemetry: turn it off with `bunx alineo telemetry disable`.

## What is stored

In `%APPDATA%\dev.falcon.desktop`: `settings.json`, `tools.json`, `history.jsonl` (tasks and results, which may contain what was read from your screen) and `audit.jsonl` (actions, never the typed text). API keys are in Windows Credential Manager. Screenshots and audio are not saved.

Delete history in the app, or delete the folder. Set history retention to 0 days to keep none.
