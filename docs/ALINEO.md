# Using Alineo with FALCON

[Alineo](https://alineo.tech) runs agents in isolated sandboxes on Docker ([docs](https://docs.alineo.tech), [source](https://github.com/DrejT/alineo)). It is **optional**: FALCON controls your desktop without it.

## What it is for

Delegation hands research or coding work to an agent in a sandbox. That agent cannot see or touch your desktop. A sandbox is not your Windows PC: "open Calculator" must never be delegated.

```mermaid
sequenceDiagram
    participant F as FALCON
    participant You
    participant B as bridge.ts (Bun)
    participant S as Alineo sandbox
    F->>You: delegate this task?
    You->>F: Allow once
    F->>B: task text on stdin
    B->>S: start sandbox, send task
    S-->>B: answer
    B-->>F: stdout, treated as untrusted data
```

## Set up

You need [Docker Desktop](https://www.docker.com/products/docker-desktop/) running, Bun, and a Gemini key.

**The key is copied into the sandbox.** Use a separate key with a low spending limit.

From the repository root:

```powershell
cd integrations/alineo
```

```powershell
bun install
```

```powershell
bunx alineo init
```

`init` starts OpenSandbox in Docker and writes `alineo.config.json` here. That file holds a server key, is ignored by git, and must not be shared. Telemetry is Alineo's own setting:

```powershell
bunx alineo telemetry status
```

```powershell
bunx alineo telemetry disable
```

Then test the bridge on its own, with `GEMINI_API_KEY` or `GOOGLE_API_KEY` set:

```powershell
"Run the command 'echo hello' and tell me what it printed" | bun bridge.ts
```

The first run downloads images and can take several minutes.

## Turn it on in FALCON

In **Settings → Tools and delegation**, with the full path to your clone:

```json
{ "delegate": ["bun", "C:/path/to/FALCON/integrations/alineo/bridge.ts"] }
```

FALCON must be able to see the key variable, so set it as a user environment variable and restart the app. A key saved in Settings is **not** passed to the bridge.

Now ask, for example: `Delegate to the sandbox: write a Python script that prints the first 20 primes, run it, and tell me the output.` Approve the delegation when asked. A tested run took about 3 minutes.

## Settings

| Environment variable | Default | Meaning |
|---|---|---|
| `GEMINI_API_KEY` or `GOOGLE_API_KEY` | none | Key for the sandbox agent |
| `FALCON_DELEGATE_MODEL` | `gemini-2.5-flash` | Model used in the sandbox |
| `FALCON_DELEGATE_SECONDS` | `600` | Time limit |

The bridge uses the `pi` harness with 1 CPU and 2 GiB of memory; change `spec` in [`bridge.ts`](../integrations/alineo/bridge.ts) to alter that. Only Gemini is wired in: it passes `GEMINI_API_KEY` to the sandbox.

## Cleaning up

The bridge closes its sandbox when it finishes. If you press Stop, or the time limit is hit, the bridge is ended and **the sandbox may keep running**:

```powershell
bunx alineo agents
```

```powershell
bunx alineo stop <sandbox-id>
```

Runs can also leave volumes and Docker images behind. `bunx alineo volumes list` shows volumes, and `docker images` shows images. Check what they belong to before removing any: other Alineo projects on your PC share the same Docker.

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `set GEMINI_API_KEY for the sandbox agent` | The variable is not visible to FALCON. Set it and restart |
| `cannot connect` or a hang at start | Docker is not running, or `bunx alineo init` has not been run |
| Docker Desktop will not start | Check Docker's own troubleshooting menu and logs |
| `no result after 600 seconds` | Raise `FALCON_DELEGATE_SECONDS`, then stop the leftover sandbox |
| An error naming `503` or a quota | The model service refused the sandbox agent. Retry later |
| `host.docker.internal` resolves to an old address | The bridge already redirects it to your configured server |

## Writing your own delegate

`delegate` can be any command. It gets the task on stdin, prints the answer on stdout, and exits with code 0; otherwise the last line of stderr is shown as the error. It inherits FALCON's environment, **including your keys**, so only use a command you trust.
