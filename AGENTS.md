## Verification

- `/verify-window-zones` (`.agents/skills/verify-window-zones/`) launches, drives and checks this app. Run the checks that cover your change and trust their result. Prove new behavior on the real user path, and show the evidence.
- Never change an approved check's expected result yourself. When behavior changes on purpose, show me the old and new result and wait for my approval.
- When you change a feature on purpose, update its file in `.agents/skills/verify-window-zones/features/` in the same change.
- Ask before committing, pushing, opening a PR, or touching production, credentials or infrastructure.

## Rules and what enforces them

`bash scripts/test.sh` runs every check below; CI runs the same script on Linux, Windows and macOS. Baselines record only violations that predate a check.

| Rule | Enforced by |
|---|---|
| Rust compiles warning-free on the pinned toolchain | `rust-toolchain.toml`; `CARGO_BUILD_WARNINGS=deny cargo check` |
| No Clippy default or pedantic warning beyond `clippy-baseline.json` | `scripts/clippy-baseline.py check` |
| Windows and macOS code compiles and lints before push | Linux `--target` cross-checks in `scripts/test.sh`; CI matrix |
| Scripts signal recorded processes by PID/start identity through `scripts/smoke/owned_process.py` | `scripts/check-signals.py` |
| The Verification rules above | Judgment only |
