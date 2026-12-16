# How FALCON can be improved

Ordered by value. Each item says where to start and how to know it is done. Nothing here exists yet. Current ratings are in the [scorecard](SCORECARD.md).

## Prove it works elsewhere (good first contributions)

| Improvement | Start at | Done when |
|---|---|---|
| Run OpenAI, Anthropic, Ollama and LM Studio | `provider.rs`, live test | Success counts per model are published |
| Windows 10, two monitors, mixed DPI | real-desktop test | It passes, or bugs are filed |
| A real microphone and permission prompt | `voice.ts` | Push-to-talk works on a second PC |
| Real MCP servers | `tools.rs` | Two common servers work and are documented |
| Install and uninstall on a clean PC | `tauri.conf.json` | Both leave no surprises |

## Reliability

- **Find why Calculator clicks are sometimes refused** ("a different control is at that point"). Log both controls in `executor.rs`, reproduce with `FALCON_RUNS`, and do not weaken the check to hide it.
- **Wait for the screen to settle** instead of a fixed 400 ms (`agent.rs`).
- **A larger task set** in the live test, with a target above 95%.

## Speed

- Stream the model's reply and act when the JSON is complete (`provider.rs`).
- Use prompt caching where a provider has it.
- Let the model propose several steps, rechecking the screen between them.

## Safety

- Approve a whole task or plan once, within limits, to cut repeated prompts without allowing risky actions.
- Recognise risky controls in more languages, and unnamed buttons on non-English Windows.
- Highlight the target on screen before acting.
- An outside security review.

## Features

- Saved workflows with parameters.
- Background and scheduled tasks, with approvals that wait for you.
- More sandbox models and harnesses in the Alineo bridge.
- Sound and a choice of mascot, with a switch to hide it.
- Translations of the interface.

## Releases

Publish the repository, get CI passing on GitHub, sign the installer, then add automatic updates with signature checks.

To take something on, open an issue first so work is not done twice.
