# Performance

Measured on one PC on 2026-12-16: Intel Core i5-1135G7, Windows 11, one 1920×1080 display, release build. Your numbers will differ.

```powershell
cargo run --release -p falcon-agent --example bench
```

## One turn

| Step | Median | Worst seen | Runs |
|---|---|---|---|
| List windows | 0.7 ms | 6.8 ms | 20 |
| Read controls, a window at the 300-control limit | 220 ms | 272 ms | 20 |
| Capture that window as PNG | 100 ms | 328 ms | 20 |
| Capture the full display as PNG | 101 ms | 134 ms | 20 |
| Model, short text prompt (`gemini-2.5-flash`) | 994 ms | 5.6 s | 5 |
| Wait after an action | 400 ms | 2.5 s after a launch | fixed |

A typical action is therefore about **1.7 s**, most of it the model and the fixed wait. Real prompts are longer than the benchmark's, so expect slower model turns. A simple window is much faster to read than the 300-control case.

Reading controls took 760 ms before FALCON fetched them in one cached request ([ADR 0007](adr/0007-speed.md)). Capture time varies with what is on screen.

## Whole tasks

Three small tasks through the engine (type text, read a total, multiply in Calculator) took 51 to 81 s together across runs. Alineo delegation took about 3 minutes, mostly setting up the sandbox.

## Size and footprint

| | |
|---|---|
| Installer | 3.2 MB |
| App executable | 12.9 MB |
| Window shown after start | about 0.2 s (content loads after) |
| Memory at idle, app and its WebView2 processes | 182 MB private |
| CPU at idle | 0.28 s of CPU time over 10 s, all processes |

## Where to improve

1. Wait for the UI to settle instead of a fixed 400 ms.
2. Stream the model's reply and act as soon as the JSON is complete.
3. Use prompt caching where the provider offers it.
4. Let a model propose several safe actions, rechecking the screen between them.
