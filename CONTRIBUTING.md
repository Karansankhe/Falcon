# Contributing

Setup is in the [user guide](docs/USER_GUIDE.md), the code layout in the [developer guide](docs/DEVELOPMENT.md), and open work in the [roadmap](docs/ROADMAP.md). Before a pull request:

```powershell
cargo fmt --all
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo test --workspace
```

Build the UI once first (`bun install; bun run build` in `apps/desktop`); the Tauri crate needs `dist`.

- Every desktop action goes through `falcon_core::Executor`. Do not add another path.
- A change to the policy needs a test that shows what it allows, asks and denies.
- Say what you tested on real Windows and what you did not.

## Releasing

Update the version in `Cargo.toml`, `tauri.conf.json` and `CHANGELOG.md`, run the checks and the ignored real-desktop tests, then `bun run tauri build` in `apps/desktop`. The installer is in `target/release/bundle/nsis`. It is unsigned: Windows SmartScreen will warn until releases are code-signed.
