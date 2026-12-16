# Security

FALCON can see your screen and control your mouse and keyboard. It is early software; do not use it around sensitive data.

## Reporting

Report vulnerabilities privately to the maintainers. Do not open a public issue.

## Controls

- Computer control and screenshots are off until you turn them on, each run.
- A model can only request typed actions. None runs a command or opens a path.
- Input into terminals, script hosts, password fields, administrator windows and FALCON itself is refused.
- Sending, deleting, paying, installing and similar actions ask, even in allowed apps.
- Screen content is passed to the model as untrusted data.
- Esc twice stops everything.

## Limits

- Prompt injection cannot be fully prevented. The permission checks limit what a fooled model can do.
- Risky controls are recognised by words in their names, in English and a short list for about a dozen other languages. A harmful button outside those lists can be clicked in an app you set to Allow. Unnamed buttons ask, recognised by their role on English Windows only.
- Terminals are recognised by executable name. A terminal inside an editor is not detected.
- The stop hooks cannot see input aimed at administrator windows.
- While a task runs, window titles, control names and allowed screenshots go to your model provider. See [Privacy](docs/PRIVACY.md).
- MCP servers are programs running as you. Add only ones you trust.

Full analysis: [Threat model](docs/THREAT_MODEL.md).
