# Status and backend selection

Users inspect the resolved backend, loaded configuration, bindings and recent runtime activity before moving windows; the TUI adds capability and diagnostic labels.

## Sub-features

- `status-cli`: one-shot status reports config path/state, count, hotkey state, last action and dispatch state.
- `status-runtime`: interactive status and TUI refresh show the running instance rather than a fresh process.
- `status-routing`: auto/explicit X11 or Wayland routing identifies the real backend; missing companions remain visible without X11 fallback.
- `status-dry-run`: `--backend dry-run` and `--dry-run` provide a safe core-only status path.
- `status-options`: missing option values and conflicting backend selections fail before backend startup. An option token cannot become a config or log path.

## How to get to it (user POV)

- Run `scripts/run.sh` with no arguments (defaults to dry-run status), or explicitly pass `status` and backend/config options.
- Type `status` in `run`; type `status` or `refresh` in `tui`.
- Use `Show status` in the optional tray menu.
- Choose `--backend auto`, `x11`, `wayland`, `dry-run`, or the `--dry-run` alias on Linux. Windows/macOS have their platform-specific backend flags.

## Driving it with verify

Preconditions:

- Baseline profile and current build; `V` is defined in the index.

- **CLI success.** `"$V" drive cli --expect 'config state: Loaded' --expect 'binding count: 5' -- status` reports the private config and five bindings.
- **Flag/discovery variants.** Repeat with `"$V" drive cli --backend-flag alias --discovery --expect 'config state: Loaded' -- status`; also exercise alias/explicit-path and backend/discovery combinations when affected.
- **Runtime views.** `"$V" drive session --mode run --command status --expect 'binding count: 5'`; for TUI use `--mode tui --command refresh --expect 'Window backend: dry-run' --command status --expect 'Last error: none'`. Each assertion waits for a completed post-action prompt. Native capability degradation/recovery is a separate journey below; a TUI banner alone does not establish it.
- **Missing values.** `"$V" drive cli --expect-exit 1 --expect '--log-file requires a value' -- --log-file --dry-run status`; repeat with `--expect '--perf-log requires a value' -- --perf-log --dry-run status`. Both reach the App parser before startup. `drive cli` rejects `run`/`tui` arguments itself, so they cannot demonstrate this parser error. No file named `--dry-run` may be created; use `./--dry-run` when intentionally selecting that literal filename.
- **Empty/error.** Run `"$V" drive config missing`, then `"$V" drive cli --expect 'config state: Missing' --expect 'binding count: 0' -- status`. Repeat with `drive config invalid` and expect `config state: Error`; empty TOML must be `Loaded` with count 0, not Missing. Restore `drive config valid`.
- **Real routing.** `"$V" check e2e` asserts that auto resolves X11. `"$V" drive smoke gnome` and `"$V" drive smoke kde-live` check their own native status and capabilities. The private GNOME gate also runs `scripts/run.sh` with no arguments and requires dry-run status, discovery of the private config, four bindings, and unchanged native geometry. It exercises tray `Show status` through the exported AppIndicator menu. Retain the backend/capability logs, not just the gate summary.
- **COSMIC routing.** Build the custom compositor as described in the [running runbook](../../../../docs/runbooks/running.md#cosmic-wayland-custom-compositor), then `"$V" drive smoke cosmic`. Require `cosmic-wayland` with auto and explicit Wayland selection, live bridge capabilities, an explicit missing-bridge diagnostic with opt-in disabled, and refusal of a bridge attached to a different Wayland socket. A backend label alone is not a native pass.
- **Live capability refresh (manual native variant).** In an owned GNOME session, inspect capabilities, disable the companion, then request TUI `refresh`. Require unavailable labels without first dispatching. Re-enable it and require fresh capabilities. The GNOME gate drives loss and recovery in `run`; it does not verify this TUI action.
- **Persistence/cancel.** Re-run one-shot status after a config mutation and after session quit. Config survives; runtime last action starts at `<none>`. Status does not edit config or move windows, but explicit `--log-file` can create/append logs. There is no status edit/cancel dialog; session quit is its cancellation boundary.

## Gotchas

- `scripts/run.sh` normally prefers a release binary even if debug is newer; the verifier pins the stamped debug binary to avoid stale evidence.
- A new `status` process cannot prove another runtime's last action. Use that runtime's `status` before quitting.
- The helper deliberately removes seated display/session addresses; dry-run cannot establish native backend health or companion absence behavior.
- The GNOME companion declares Shell 50/51 compatibility. Synthetic Shell 51 proof covers companion discovery, capabilities, displays and runtime controls, not seated focus or accelerator capture.
- A missing or uncompiled companion settings schema makes GNOME Shell report an activation error before the companion requests its D-Bus name.
- `drive cli` injects explicit arguments, so even `--discovery` cannot prove the launcher's zero-argument default. It also rejects raw `--backend` and `--config` arguments. See [Not yet mapped](README.md#not-yet-mapped) for native and parser variants without a verifier recipe.
- A backend label is selection, not health: X11 status does not connect to X11, while GNOME/KDE status probes companion capabilities. A TUI banner proves redraw, not correct dashboard state; inspect its post-action fields and diagnostics.
- Unsupported hosts reject native `auto` selection during backend resolution, not through an unsupported runtime adapter. Preserve the existing diagnostic and parser/help/initialization precedence; dry-run remains a separate supported path.
