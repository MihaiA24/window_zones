# Window Zones

Window Zones is a Rust, cross-platform window positioning utility.

V1 is a background utility, not a replacement window manager. It listens for configured bindings and moves or resizes the currently focused OS-managed window into a named zone or onto another display.

See:

- `CONTEXT.md` for domain language.
- `docs/adr/0001-v1-window-positioning-utility.md` for the utility's architectural scope.
- `docs/adr/0003-wayland-compositor-integrations.md` for compositor ownership and native Wayland routing.
- `docs/adr/0009-identified-moves-window-history-and-transactional-hotkeys.md` for window identity, history ownership, and transactional bindings.

## Quick start (GNOME Wayland)

```bash
./scripts/install.sh --prefix "$HOME/.local" --gnome-extension --init-config --autostart
# log out and back in once so GNOME Shell loads the companion extension
window_zones status   # expects gnome-wayland and the companion capabilities
```

`init` writes `~/.config/window_zones/config.toml` with `Ctrl+Super` bindings on GNOME (`Ctrl+Alt+Super` on KDE, `Ctrl+Alt` elsewhere): arrows for halves (repeat Left/Right at a matching half to cross to the nearest physical horizontal display's opposite half, without wrapping), `U`/`I`/`J`/`K` corners, `D`/`F`/`G` thirds, `E`/`T` two-thirds, `Return` maximize, `C` center, `Backspace` restore, `Shift+Left`/`Shift+Right` previous/next display. The App picks up edits while it runs; Linux service problems are printed to the journal (`journalctl --user -u window-zones`) and shown as desktop notifications.

## Implemented today

The platform-neutral core and runtime paths currently include:

- integer pixel geometry;
- built-in zones (halves, top/bottom halves, quarters, thirds, two-thirds, maximize) and validated custom zones;
- actions: move to zone, next/previous display, display by direction, center, restore;
- display-to-display movement calculations;
- repeated left/right-half actions cross to the nearest physical neighbouring display, landing on its opposite (source-facing) half without wrapping;
- TOML config parsing, discovery, `init` starter config, and transactional hot reload that keeps the last valid config when a file or its hotkeys are rejected;
- the `WindowSystem` and `HotkeySystem` adapter contracts, with moves addressed to an identified window;
- action execution and config-driven dispatch;
- GNOME Shell 50/51 companion integration over the versioned user-session D-Bus contract (`org.window_zones.Gnome2`);
- automatic restoration of GNOME-maximized/tiled windows for zones and display moves, preserving their layout on the destination display;
- GNOME compositor animations for placement and display moves, respecting disabled animations and reduced motion;
- native KDE Plasma Wayland KWin script and protocol-4 companion integration;
- native COSMIC Wayland placement through an opt-in [custom compositor bridge](docs/runbooks/running.md#cosmic-wayland-custom-compositor), with compositor-owned shortcuts forwarding to the running App;
- exclusive global hotkeys on X11 (`XGrabKey`), Windows and macOS (grabbing hook), GNOME, and KDE companion paths;
- CLI, stdlib ANSI TUI, optional Linux/Windows tray, single-instance `run`, and desktop notifications for background problems;
- a settings window for bindings and custom zones (`window_zones_settings`; see [settings window](docs/runbooks/running.md#settings-window));
- opt-in `--log-file PATH` timestamped session events, with nonfatal sink failures and restart-safe append; see [session logging](docs/runbooks/running.md#session-event-logging).
- opt-in `--perf-log PATH` JSONL profiling for dispatch/transition timing and Linux process RSS/peak RSS; see [profiling commands and measurement scope](docs/runbooks/running.md#performance-logging).

## Source layout

- `src/main.rs` delegates to the binary-private `src/application/` composition root. CLI parsing, backend selection, session lifecycle, control surfaces, ownership and notifications have separate modules.
- `src/kwin_integration.rs` preserves the public KWin interface; `src/kwin_integration/` separates client adapters, protocol, companion state, D-Bus dispatch and native shortcut handling.
- `cosmic-comp/` contains the pinned compositor patch and bridge overlay; `scripts/build-cosmic.sh` builds it locally without installation or desktop restart.
- `scripts/smoke.sh` remains the smoke entry point. `scripts/smoke/` holds shared helpers and platform journeys; `fixtures/` holds literal generated helper programs.
- `crates/window_zones_settings/` is the settings window, built with GPUI and gpui-component. It is a separate workspace member, so `cargo build` and the installer skip its dependencies. It only edits the config file; the running App's hot reload applies the change.

The executable still owns one runtime, one library `App` and one instruction queue. Module boundaries do not add service layers.

On Windows/macOS, the public native hotkey adapter is `NativeHotkeySystem`. It maps canonical bindings directly to OS keycodes while retaining native hook/tap ownership and key-release handling.

## V1 verification

- Blocking Release gates: GNOME Wayland (`./scripts/smoke.sh gnome` in a Synthetic session plus `./scripts/smoke.sh gnome-live` on the seated session) and Linux X11 (`./scripts/smoke.sh x11`), each including the TUI lifecycle Smoke run.
- KDE Plasma Wayland (`./scripts/smoke.sh kde-live` on a nested KWin) and Windows (`docs/runbooks/windows-smoke.md`) are implemented but deferred and non-blocking until a seated KWin 6.x Smoke run and the manual Windows run pass.
- macOS, Sway, Hyprland, and patched COSMIC are ungated integrations. Sway, Hyprland, and COSMIC use compositor-bound dispatch (`window_zones dispatch <hotkey>` from compositor custom-command bindings) into a running `run`/`tui` session, retaining Restore history without automatic global hotkey capture.
- `docs/runbooks/testing.md` contains gate requirements and reproduction commands. Report observed results, exact configurations, dates, unverified limits, and retained evidence paths in the PR description. Verifier cleanup preserves evidence under ignored `target/verification/`; do not check verification artifacts into the repository.

## Configuration discovery

`App::start()` resolves one startup config path using this precedence:

- Linux: `$XDG_CONFIG_HOME/window_zones/config.toml` when `$XDG_CONFIG_HOME` is absolute; otherwise `$HOME/.config/window_zones/config.toml`.
- Windows: `%APPDATA%\window_zones\config.toml` (the roaming application-data directory).
- macOS: `~/Library/Application Support/window_zones/config.toml`.

A missing file boots with empty bindings and `ConfigState::Missing`; `window_zones init` creates a starter config. Discovery, read, and TOML parse failures do not panic and expose an actionable `ConfigState::Error`. Live reload retains the last valid bindings; cold startup and explicit runtime restart have no in-memory fallback. `App::start_at(path)` provides an explicit path for launchers and deterministic tests.

## Scripts and runbooks

Use these helper scripts for common workflows:

- `./scripts/install.sh` — build and install the binary; optional `--gnome-extension`, `--kwin-script`, `--init-config`, `--autostart` (Linux systemd user service or macOS LaunchAgent), `--uninstall`.
- `./scripts/run.sh` — run the binary with safe defaults for quick checks.
- `./scripts/test.sh` — run every check: formatting, compiler strict mode, Clippy against its baseline, tests, and the script and extension checks. CI runs the same command.
- `./scripts/smoke.sh` — run GNOME Wayland or Linux X11 Synthetic session Smoke runs; `gnome-live` runs the seated GNOME session checks.
- [`.agents/skills/verify-window-zones/SKILL.md`](.agents/skills/verify-window-zones/SKILL.md) — checkout-owned verification CLI, maintained feature journeys, build freshness checks, and retained evidence.

- `docs/runbooks/installation.md`
- `docs/runbooks/running.md`
- `docs/runbooks/testing.md`
- `docs/runbooks/gnome-wayland.md`
- `docs/runbooks/kde-wayland.md`

## macOS adapter caveats

The macOS backend retains native Accessibility window references and reads
`NSScreen.visibleFrame`; titles and focus changes do not redirect captured moves.
Allow Window Zones (or its terminal) under
`System Settings -> Privacy & Security -> Accessibility`.
Fullscreen and non-resizable windows are refused before changes. App-imposed
frame constraints are reported explicitly, not as successful placement; a partial
move keeps its original Restore point. Both Control keys activate Ctrl bindings.
The owned native keyboard tap reconciles held keys and re-enables itself after
macOS disables it. Runtime `restart` reuses a live tap and replaces a recorded
failed listener only after native cleanup. See the installation and running
runbooks for LaunchAgent permissions.
