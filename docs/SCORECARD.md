# Production readiness

A self-assessment from 2026-12-16, by the AI assistant that built this version. It is not an independent review.

**Overall: 6 / 10.** A solid, documented early release for people who watch it work. Not ready to run unattended or to hand to non-technical users.

| Area | Score | Why |
|---|---|---|
| Architecture | 8 | Small crates, one execution path, pure testable policy |
| Security design | 7 | Typed actions, rechecks, approvals, emergency stop. Risk words cover only some languages; no outside review |
| Tests | 7 | Unit, scripted-model, UI, real-desktop and repeatable live tests. One machine; CI never run |
| Reliability | 5 | 18 of 21 small tasks passed (below); Calculator only 3 of 5 |
| Speed | 5 | About 1.7 s per action, one action per model call |
| Compatibility | 4 | Only Gemini, Windows 11 and one display have been tried |
| Documentation | 8 | Setup, decisions, threat model, privacy, performance |
| Release and operations | 4 | CI and release workflows written but never run; unsigned installer, not yet installed anywhere; no updater |

## Measured success rate

Two runs of the live test on 2026-12-16 with `gemini-2.5-flash`, new numbers each time. Attempts stopped by user input are not counted.

| Task | Passed |
|---|---|
| Type a phrase into a window | 7 of 8 (one model service error) |
| Read a total from a window | 8 of 8 |
| Multiply two numbers in Calculator | 3 of 5 |

The two Calculator failures followed repeated refusals, "a different control is at that point": one then repeated the same click until FALCON gave up, the other ran out of the test's 14 steps. The refusal is the safety check working, but why the control differed is not yet known. The sample is small.

```powershell
$env:FALCON_RUNS = 5; cargo test -p falcon-agent --test live -- --ignored --nocapture
```

## To reach 8

1. Publish the repository and get CI and the release workflow passing.
2. Sign the installer and test install and uninstall on a clean PC.
3. Run the live tasks against OpenAI, Anthropic and Ollama, on Windows 10 and two monitors.
4. Find the cause of the Calculator refusals, and recognise more languages.
5. Have someone else review the security model.
6. Run a larger task set many times and reach a success rate above 95%.
