# Window Zones verification map

Maintained source for user-facing verification journeys. `docs/runbooks/testing.md` defines release gates; observed results and retained evidence belong in the PR description. Synthetic evidence does not close seated release gates.

## Baseline preconditions

- Complete the skill's [Launch](../SKILL.md#launch) and [Doctor](../SKILL.md#doctor) steps first; they define `V`, checkout ownership and build freshness.
- New or moved modules and fixture assets under `src/` and `scripts/` are build-freshness inputs. Relaunch after extraction; old proof cannot verify the new layout.
- The isolated TOML has Left → left-half, Up → center-third, Right → left-two-thirds, Down → next display, Shift+Right → previous display; each uses Alt+Ctrl.
- Restore `"$V" drive config valid` before a baseline journey. Each CLI/PTY drive starts a new process; mutations persist in the profile's file, not runtime memory.
- Dry-run's fixed display is 1920×1080 at (0,0), with a second 1280×1024 display at (1920,0); it does not move OS windows. Native smoke uses its own fixtures and observations.
- Native prerequisites come from `docs/runbooks/testing.md`. Missing compositor, display, focus, seat, tray host or capture support is a failed precondition for that journey, not permission to replace it with dry-run.

## Driving conventions

- Follow [Drive](../SKILL.md#drive) for CLI/PTY commands, flag/config variants, deadlines and isolated config mutations.
- Choose maintained [Checks](../SKILL.md#checks) before individual recipes; `check e2e` already owns X11 smoke. Use individual drives only for uncovered paths or diagnosis.
- Seated GNOME/Windows/macOS and a real tray host are separate required environments when affected, not covered by synthetic gates.
- COSMIC's `drive smoke cosmic` requires the locally built patched compositor and an accessible parent Wayland display. Its private nested session is separate from the user's installed desktop; deployment/login restart requires approval.

## Proof and skip reporting

- Apply the skill's [Evidence](../SKILL.md#evidence) matrix and [Cleanup](../SKILL.md#cleanup) procedure. Bind each proof to feature ID, entry point, actual backend, flag/config variant, current build and artifacts; annotate the handoff with feature IDs.
- Native summaries must name the selected gate and have consistent assertion/pass/fail/skip counts. Missing or ambiguous summaries fail verification; unrelated log text saying zero failures is not proof.

## Features

- [Status and backend selection](status-backends.md): one-shot status, dashboard/status refresh, missing/error config, auto/explicit routing and dry-run alias.
- [Window placement and display movement](placement.md): fourteen built-in zones, custom zones, directional/cyclic displays, half crossing, center/restore, identified moves and partial failures.
- [Configuration and atomic reload](configuration.md): discovery/explicit paths, valid replacement, invalid retention, empty/missing configs, restart and disk persistence.
- [Global hotkeys and dispatch](hotkeys.md): physical accelerators, one-shot/interactive/compositor-bound dispatch, exclusive controller ownership, transactional registration and recovery.
- [Runtime controls](runtime-controls.md): CLI/TUI/tray lifecycle, initialization, installer/autostart ownership, notifications, session logs and performance logging.
- [Settings window](settings-window.md): GUI editing of bindings and custom zones, validation, atomic save picked up by a running App, outside-edit and invalid-file refusal, close guard.

## Not yet mapped

### Runnable in isolation on this host

- Explicit directional display actions in dry-run.
- Config discovery with a relative `XDG_CONFIG_HOME`, explicit-file precedence when the candidates differ, and duplicate-binding or unknown-zone validation.
- First-time `init` without `--chord`, and logging flag/sink combinations beyond the one-shot recipe.
- CLI parser errors for missing `--config` and `--backend` values, conflicting backend flags, the binary's implicit `run`, and logging across a PTY restart. These need a private launch path that does not inject verifier flags or discard logging flags. They are separate from the zero-argument launcher and the pipe-fed restart test.

### Require a native environment or separate authorization

- Native no-usable-display behavior and live changes to X11 dock reservations. Adapter tests cover reservation arithmetic and eligibility, not live dock changes.
- Native TUI capability refresh on companion loss/recovery, pending hotkey replacement during an outage, and native duplicate-owner recovery. Use the corresponding isolated desktop session and companion.
- Native Sway/Hyprland dispatch and workspace movement, native desktop notifications, COSMIC multi-output/scaling/XWayland, and Windows/macOS placement and lifecycle including the Windows tray.
- Seated GNOME/KWin/COSMIC input and AppIndicator pointer interaction. Private GNOME exercises the menu through D-Bus events. Follow the [release runbook](../../../../docs/runbooks/testing.md#v1-verification-matrix) for hardware and permissions; a nested gate does not replace seated proof.
- The settings window on Wayland, seated desktops, Windows and macOS, including its title-bar close button, which needs client-side decorations. The [settings-window recipe](settings-window.md#driving-it-with-verify) covers only Xvfb without a window manager.
