# Running Runbook

## Default run (safe)

The app can manipulate real windows by default. Use dry-run for a safe local sanity check:

```bash
./scripts/run.sh
```

This command runs:
- `--backend dry-run`
- `status`

If a debug or release binary exists in `target/debug` or `target/release`, `run.sh` uses it directly.
If no local binary exists, it falls back to `cargo run --release --bin window_zones`.

## Common commands

```bash
# Check runtime status
./scripts/run.sh status

# Execute one hotkey dispatch without starting an interactive loop
./scripts/run.sh dispatch "Ctrl+Alt+Left"

# Start an interactive run loop
./scripts/run.sh run --backend dry-run
```

Value-taking options reject another option token instead of treating it as a
pathname or value. For example, `--log-file --dry-run status` fails before
backend startup; use `./--dry-run` for a literal filename beginning with `--`.

Conflicting backend selections fail before startup, including `--dry-run`
combined with a different `--backend` value. Repeating the same selection is
allowed.

## First run

```bash
window_zones init                      # writes the starter config to the default path
window_zones init --chord "Ctrl+Alt"   # pick another modifier chord
window_zones init --force              # replace an existing config
```

`init` never overwrites an existing config without `--force`. With `--force`,
it writes the replacement before swapping it in, so a failed write leaves the
existing config intact. The default chord is `Ctrl+Super` on GNOME (GNOME binds
`Ctrl+Alt+arrows` to workspaces and `Super+arrows` to tiling), `Ctrl+Alt+Super`
on KDE Plasma, and `Ctrl+Alt` elsewhere.

## Config reference

The config path must point to a regular file, not a directory or named pipe.

```toml
[zones]                                  # optional custom zones, percent of the usable area
wide-center = { x = 10, y = 0, width = 80, height = 100 }

[[bindings]]
hotkey = "Ctrl+Super+Left"
action = { type = "move-to-zone", zone = "left-half" }
```

Actions: `move-to-zone` (`zone = NAME`), `move-to-next-display`, `move-to-previous-display`, `move-to-display` (`direction = "left" | "right" | "up" | "down"`), `center` (keeps the size, shrinks to fit), `restore` (returns the window to its geometry before the App first moved it). Built-in zones: `left-half`, `right-half`, `top-half`, `bottom-half`, `top-left`, `top-right`, `bottom-left`, `bottom-right`, `left-third`, `center-third`, `right-third`, `left-two-thirds`, `right-two-thirds`, `maximize`. Repeated left/right halves use the directional crossing behavior below, not width cycling. Explicit next/previous display actions follow the left-to-right, top-to-bottom layout, wrap, and do nothing with one display. Unknown fields anywhere, including on actions, are rejected.

Zones stay inside the display's usable area and are at least one pixel wide and high. `move-to-display` requires a destination at or beyond the current usable area's edge in the requested direction. If there is no such display, the action reports an error without moving or wrapping.

Moves target the window identity captured at discovery, not a newly focused window; a closed target fails as `WindowGone`. Maximized and tiled windows are restored before they are placed; fullscreen and non-resizable windows are refused. `restore` history remembers windows within one `run`/`tui` session; a window you move by hand starts over.

## Settings window

`window_zones_settings` is a window for the bindings and custom zones in the
config file. It is a separate program; the installer does not build it.

```bash
cargo run --release -p window_zones_settings                   # the default config path
cargo run --release -p window_zones_settings -- --config PATH  # another file
```

- **Bindings** lists each hotkey and its action. The hotkey field shows the keys
  it understood, or why it cannot read them.
- **Zones** draws every built-in and custom zone on a miniature display, with the
  hotkeys that move to it. Renaming a custom zone also renames it in the bindings
  that use it; a zone that a binding uses cannot be deleted.
- Each change must pass the checks the App applies when it loads the file, so the
  window never saves a file the App cannot load. Changes stay in the window until
  **Save**, which replaces the file atomically. A running App picks up the saved
  file on its own. If the system refuses one of its hotkeys, the App keeps its
  previous bindings and reports the error. Comments and the entries you did not
  change keep their text.
- **Save** refuses to overwrite a file that changed on disk after the window read
  it, or to follow a config symlink that was redirected in the meantime. It checks
  just before writing, so a program that saves in that same instant can still
  lose its edit. **Reload** reads the file again and drops unsaved changes.
  A file the App would reject shows its error instead; fix it in a text editor,
  then Reload.
- Closing the window with unsaved changes asks whether to keep editing, discard
  them or save them first. **Keep editing** leaves any open form intact.

## Directional half placement

Left/right-half actions snap within the current display first. Repeating Left
when the window already occupies the left half moves it to the right half of
the nearest display physically to the left; repeating Right does the reverse.
The neighbour must overlap vertically. There is no double-press time limit,
and the outer edge stays put rather than wrapping. Explicit next/previous
display actions still wrap and preserve the window's layout.

GNOME animates placement for 150 ms by default using compositor transforms
and a fading snapshot, not repeated client resize requests. Its native
[per-extension setting](#gnome-wayland) accepts 0..1000 ms, with 0 disabling
only Window Zones' custom animation. Global disabled animations and GNOME 51
reduced motion remain dominant; other backends are unchanged. Maximized/tiled
restoration completes before the destination frame is requested, preventing a
late Wayland restore acknowledgement from overwriting it.

## Session event logging

`--log-file PATH` appends human-readable session events; it is off unless explicitly requested:

```bash
window_zones --log-file "$HOME/window-zones-events.log" status
window_zones --log-file "$HOME/window-zones-events.log" run
```

Records have RFC 3339 UTC timestamps and escaped control characters. They include command start/end, the App's configuration/hotkey transitions, dispatch successes/failures, and runtime restart. Normal exit or explicit `quit` closes the session record; forced termination cannot guarantee an end record. Separate processes append rather than truncate, and runtime `restart` keeps the open log.

File open/write failures disable the file sink and warn best-effort; even unwritable stderr does not abort the command. Genuine CLI/startup errors retain their failure exit status. No default session file is created.

This is distinct from `--perf-log` JSONL below. Both may be enabled with separate destinations. For full Sway/Hyprland/COSMIC runtime events, enable session logging on the persistent `run`/`tui`; an optional dispatch-client log contains that client's lifecycle and forwarded result.

Both log options reject the config file as a destination, including symlinks
and Unix hard links to that file; Windows does not detect hard links. Named
pipes are not accepted as log destinations.

## Performance logging

Logging is opt-in for `dispatch`, `run` (including tray mode), and `tui`:

```bash
$HOME/.local/bin/window_zones --backend auto \
  --perf-log "$HOME/window-zones-perf.jsonl" tui

# Optional: inspect individual moves with jq.
jq 'select(.event == "dispatch") | {hotkey, result, dispatch_ms, request_ms, completion_ms, rss_kib, peak_rss_kib, error, metrics_error}' \
  "$HOME/window-zones-perf.jsonl"
```

The file is append-only JSONL: a startup `session` row and one `dispatch` row
per attempted action, including failures. Each row has a timestamp, PID,
action/result/error, and memory scope. Choose a fresh path for an isolated
measurement; runtime `restart` preserves the open log.

On Sway/Hyprland/COSMIC, set `--perf-log` on the persistent `run`/`tui` session.
Compositor-bound dispatches are logged by that session (its PID and memory),
not by the short-lived CLI clients. Passing `--perf-log` to those clients is
an error; other backends retain one-shot dispatch logging.

| Field | Measurement |
|---|---|
| `dispatch_ms` | Rust action execution, including adapter calls and completion waits; excludes hotkey queue/polling latency, metrics retrieval, memory sampling, and log I/O |
| `request_ms` | GNOME elapsed time until the destination move/resize request is submitted, including any restoration wait |
| `completion_ms` | GNOME elapsed time through frame settling and the completed visual transition, not just request acknowledgement |
| `rss_kib` | Current Linux `VmRSS` of the `window_zones` process, in KiB |
| `peak_rss_kib` | Linux process-lifetime `VmHWM`, not the peak of an individual transition |
| `metrics_error` | Failed optional timing retrieval; action success is independent |

Native transition metrics belong to the current action and are consumed once.
A one-display next/previous no-op has no native request/completion timings;
it cannot reuse those from an earlier move.

`memory_scope` is `window_zones-process`: it excludes the shared GNOME Shell
process, compositor/GPU snapshot memory, and other applications. Memory is
sampled at startup and after dispatch, not continuously. Unsupported memory
or companion timings are `null`, never fabricated zeroes.

An unwritable destination fails startup visibly. A later write failure emits
a diagnostic and disables logging without stopping window movement. Without
`--perf-log`, no performance log, process-memory sampling, or timing-retrieval RPC
is performed; `--log-file` remains an independent opt-in sink.

## Running in the background

Start the listener with `window_zones run`; it keeps serving hotkeys when stdin is closed. For login startup, see the [installer options](installation.md#installer-options). Linux uses systemd or an XDG login entry, and macOS uses a LaunchAgent. Only one live `run`/`tui` session owns the hotkeys: a second exits with status `75` and names the owning pid. Do not stop someone else's session to run a smoke check.

On Unix, the lock directory must be owned by the current effective UID, non-symlinked, and private (`0700`). Linux uses `XDG_RUNTIME_DIR` when set; otherwise Unix uses `<temporary-directory>/window_zones-<uid>/`. Lock/PID/dispatch files share that directory. PID sidecars are recreated without following stale symlinks.

See [Linux supervision](installation.md#linux-systemd-user-unit) and [macOS LaunchAgent](installation.md#macos-launchagent) for service commands, logs, ownership, and permissions.

Linux `--tray` requires a running StatusNotifier/AppIndicator host on the session bus. Startup waits for actual registration; missing/refusing hosts exit 1 without announcing a working tray. Losing the watcher or worker bus after startup also closes the runtime with exit 1 instead of leaving an uncontrollable background process. The first menu status reflects the initial hotkey-registration attempt.

The App prints runtime events once per change, never per retry:

- `Config state: Loaded (N bindings)` / `Config state: Missing; run window_zones init ...`
- `Config reload error: ...` — a broken file, or a file whose hotkeys were refused; the previous bindings stay active.
- `Config reload pending: ...` — valid replacement TOML is waiting for unavailable capture; the previous config stays active. Explicit reload reports this outcome even when the outage diagnostic is unchanged.
- `Hotkeys registered: N`, `Hotkey registration now recovered: ...`
- `Hotkey registration refused: ...` — a binding is taken by the desktop or another program; nothing is retried until the config changes.
- `Hotkey registration failed: ...; retrying` — the companion is absent or busy; retried every second.
- `Dispatch failed for <hotkey>: ...` — once per press.

The TUI displays a pending config reload separately from the last event until
the reload succeeds or fails.

With non-terminal stdout, Linux and macOS notify about background problems, including tray mode; terminal and `--backend dry-run` sessions do not. Config errors and refused hotkeys are eligible immediately; unavailable hotkeys wait for 20 seconds of continuous outage even if diagnostics change. If delivery fails, the runtime retries while the notice is still relevant; on macOS, an `osascript` delivery still running after 5 seconds is killed and counts as failed. Linux updates its notification in place, including a matching recovery notice. macOS sends separate problem/recovery notices through Standard Additions; visibility follows [macOS notification preferences](https://developer.apple.com/library/archive/documentation/LanguagesUtilities/Conceptual/MacAutomationScriptingGuide/DisplayNotifications.html).

One-shot `dispatch` prints its state and exits `0`, including dispatch errors (no binding, no focused window, adapter failure). Inspect `Dispatch state` and diagnostics rather than treating exit status as proof of movement. Compositor-bound dispatch clients (Sway/Hyprland/COSMIC) exit nonzero when their session-owned request fails.

## Backend resolution

`--backend auto` reads `XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`, and `DISPLAY` on Linux. It resolves X11 or Wayland only when the signals agree; otherwise it fails with `cannot resolve desktop session from XDG_SESSION_TYPE, WAYLAND_DISPLAY, and DISPLAY: <reason>; use --backend x11|wayland`, where the reason is one of: conflicting `XDG_SESSION_TYPE=x11` and `WAYLAND_DISPLAY`; unrecognized `XDG_SESSION_TYPE`; `WAYLAND_DISPLAY` and `DISPLAY` both set without `XDG_SESSION_TYPE`; all three unset. An explicit `--backend wayland` overrides an unresolved identity; `--backend x11` is refused whenever `WAYLAND_DISPLAY` or `XDG_SESSION_TYPE=wayland` is set, because inside a Wayland session it would only reach XWayland windows.

## Hotkey vocabulary

Config and `dispatch` hotkeys are canonicalized once by the App: modifiers `alt`, `ctrl`, `shift`, `cmd` (aliases `control`, `super`, `win`, `meta`, `command`, `option` are accepted in config and normalized), then one key from `a`-`z`, `0`-`9`, `f1`-`f24`, `escape`, `return`, `space`, `tab`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, `left`, `right`, `up`, `down`, `minus`, `equal`, `comma`, `dot`, `slash`, `quote`, `semicolon`, `leftbracket`, `rightbracket`, `backslash`, `backquote`, `printscreen`, `scrolllock`, `capslock`, `numlock`, `pause`. Key aliases such as `esc`, `enter`, `page_up` normalize to the canonical names; anything else is `unknown key`. Unknown config fields and tables are rejected.

## Sway and Hyprland

The compositor owns key capture; one persistent App owns configuration, actions,
and restore history. Start it inside the compositor session before using bindings:

```bash
window_zones run
# Or use `window_zones tui` for the dashboard.
```

Keep the same compositor bindings, including Restore:

```text
# sway
bindsym $mod+Left exec window_zones dispatch ctrl+alt+left
bindsym $mod+BackSpace exec window_zones dispatch ctrl+alt+backspace
# hyprland
bind = CTRL ALT, left, exec, window_zones dispatch ctrl+alt+left
bind = CTRL ALT, backspace, exec, window_zones dispatch ctrl+alt+backspace
```

Each CLI client forwards its action to the running session over a local Unix
socket, so a later Restore returns to the geometry before the first App move.
Config reloads stay active without asking the compositor to capture keys.
There is no one-shot fallback: without a runtime, dispatch exits nonzero and
asks you to start `window_zones run`. Use the same resolved compositor and
`--config` path on the runtime and its clients; mismatches are refused.
The runtime uses its current accepted config, including reloads.

Clients must inherit the runtime's compositor connection: `SWAYSOCK` for Sway,
or `HYPRLAND_INSTANCE_SIGNATURE` and the same runtime namespace for Hyprland.
The watched config pathname remains valid when its symlink is retargeted.
Compositor socket replacement fails closed, including queued and interactive
dispatch. Interactive dispatch closes the runtime with exit 1 without running
the action; close and relaunch to adopt the new connection. In-process
`restart` does not change transport identity.

The socket has mode `0600` inside an owned `0700` directory next to the instance
lock (`$XDG_RUNTIME_DIR/window_zones.dispatch/dispatch.sock` on a normal Linux
login). Quit removes the owned socket; after a crash the next lock-owning session
can remove its stale socket, but refuses foreign files and symlinks.

Window and display state come from `swaymsg`/`hyprctl`; both integrations are ungated (no Smoke run on record).

Hyprland cross-output placement transfers the captured window to the destination
output's active regular workspace before resizing and moving it. Readback
confirms that the window is still on the destination output's current active
workspace, floating, and ungrouped. A failed check reports a partial move if
the frame changed, so Restore remains available. Same-output and off-screen
targets keep their workspace. Geometry remains approximate for grouped or
plugin decorations, some XWayland frames, and older fractional-scale IPC.

## Linux X11

X11 placement includes window-manager decorations (`_NET_FRAME_EXTENTS`) and excludes invisible GTK shadows (`_GTK_FRAME_EXTENTS`). It restores maximized windows before applying the target and waits for the window manager's observed visible frame. Constrained placement reports the actual partial frame so Restore remains available. RandR usable areas exclude effective current/all-desktop reservations, not withdrawn clients or another desktop's docks.

Exclusive `XGrabKey` bindings use XKB modifier state and follow keyboard and modifier remapping. Mapped Caps Lock, Num Lock, and Scroll Lock do not affect a chord. Holding a chord does not repeat its action, and releasing the key that started capture does not suppress the next press of another binding. A failed remap releases obsolete grabs and reports unavailable capture; resolve the conflict and use `restart`.

## COSMIC Wayland (custom compositor)

Stock COSMIC exposes window observation and limited management, but not arbitrary
window placement. This integration requires the compositor patch and bridge in
`cosmic-comp/`; it is not an applet or loadable desktop plugin. Auto selection and
`--backend wayland` report `cosmic-wayland`, with an explicit unavailable-bridge
diagnostic on an unmodified desktop. There is no XWayland-only fallback.

Build both programs locally:

```bash
cargo build --locked --bins
CARGO_PROFILE_DEV_DEBUG=0 ./scripts/build-cosmic.sh
./scripts/smoke.sh cosmic
```

The helper fetches the revision in `cosmic-comp/revision`, verifies a pristine or
exactly patched checkout, and builds `target/cosmic-comp-build/debug/cosmic-comp`.
It records bridge input hashes before staging and refuses to publish a build
stamp if those inputs change during the build; rebuild after finishing edits.
Use `--release` for a release build. It never installs binaries, changes desktop
settings, or restarts a session. Native compositor development dependencies are
required in addition to the App's dependencies.

Using the bridge in a login session is a separate deployment step: that session
must deliberately launch the patched compositor with
`WINDOW_ZONES_COSMIC_BRIDGE=1`. Setting this variable on `window_zones` cannot
extend an already-running stock compositor. Preserve the distro compositor and
a working login-session rollback path; do not replace or restart a desktop
without its owner's approval.

Inside that patched session, check `window_zones status` for the three COSMIC
capabilities (`focused-window`, `displays`, `move-resize`), initialize the App's
config if needed, then start `window_zones run` or `tui`. Create COSMIC
custom-command shortcuts in Settings, using an absolute executable path:

```text
/absolute/path/window_zones dispatch Ctrl+Alt+Left
```

Use the same resolved config path for the runtime and its dispatch clients.
COSMIC owns capture; there is no automatic GlobalShortcuts registration.
App TOML reloads do not rewrite COSMIC's shortcut map. TUI hotkey capabilities
remain `<none>` and its mode is `compositor-bound dispatch`.

Moves use identified windows, global logical frame coordinates, compositor
usable areas, and committed client geometry. Tiled/maximized windows are made
floating/restored before placement. Fullscreen, minimized, stacked/grouped,
fixed-size, busy, and locked-session requests are refused before changes;
constrained partial placements retain the observed frame for Restore.
Restart Window Zones after replacing its compositor/bridge; it will not redirect
captured IDs to another bus owner or silently adopt a replaced display socket.

The native smoke runs a private nested COSMIC on the current Wayland display.
Its evidence is not a seated release gate, physical-keyboard, multi-display,
fractional-scale, XWayland, or tray certification; see the testing runbook.

## KDE Plasma Wayland

Install and enable the KWin script, then start the companion before launching
the native KDE backend:

```bash
cargo build --release --locked --bin window_zones --bin window_zones_kwin
kpackagetool6 --type=KWin/Script --install ./kwin-script
./target/release/window_zones_kwin
```

Use `docs/runbooks/kde-wayland.md` for Plasma setup, D-Bus diagnostics,
hotkey cleanup, and the full native-window smoke checklist.

## GNOME Wayland

Install and enable the Shell companion before starting the native Wayland backend:

```bash
./scripts/install.sh --prefix "$HOME/.local" --gnome-extension --init-config
# log out and back in once, then:
$HOME/.local/bin/window_zones status
$HOME/.local/bin/window_zones run
```

Use `docs/runbooks/gnome-wayland.md` for extension installation, reload/restart checks, companion disconnect recovery, and the full two-display smoke checklist.

For a new source/metadata/schema upgrade, rerun the installer with
`--gnome-extension` and log out and back in; copying files does not refresh a
running Shell. Once that companion is loaded, its GNOME-only native setting
changes the next move immediately without App restart or TOML/companion reload:

```bash
# Default 150 ms; unsigned 0..1000 ms. Use 0 for no custom placement animation.
gsettings --schemadir "$HOME/.local/share/gnome-shell/extensions/window-zones@mihai-a24/schemas" \
  set org.gnome.shell.extensions.window-zones animation-duration-ms 150

# Reset restores 150 ms; another accepted value, e.g. 300, sets a custom duration.
gsettings --schemadir "$HOME/.local/share/gnome-shell/extensions/window-zones@mihai-a24/schemas" \
  reset org.gnome.shell.extensions.window-zones animation-duration-ms
```

Out-of-range values are rejected without changing the accepted setting. A move
already in progress keeps its selected duration. Global GNOME disabled
animations and GNOME 51 reduced motion still override nonzero values; 0 skips
only the custom Window Zones effect, not native frame completion or GNOME's
own restoration effects. This setting is not part of the TOML config and does
not affect other backends.

## macOS

Use an explicit live backend: `./scripts/run.sh --backend macos run`; the runner's
default is dry-run. Native Accessibility references preserve the selected window
across title, focus, and ordering changes. Native display coordinates use
`NSScreen.visibleFrame` converted to global top-left coordinates.
Display enumeration runs on the main thread, initializes a nonactivating
AppKit application and drains pending native events before reading screens.
Library callers must keep display queries on that thread; native hotplug and
Dock/menu-bar changes still require independent desktop verification.

Placement restores exposed zoom/minimized state, releases ordinary AppKit
zoom/tiling through size and position, and verifies the resulting frame. Resize
first releases native state; a resize clamped at the old origin is completed at
the target origin. Fullscreen and unwritable geometry are rejected before
mutation. App-imposed minimum sizes and other frame constraints remain errors.
Let native zoom/tiling animations settle before checking final placement.

If a native listener reports stopped/error, restore input/Accessibility permission
and type `restart`. A live process-owned listener is reused; a recorded stopped
one is replaced. There is no automatic hook reconstruction on registration
retries. A LaunchAgent needs permission for its installed binary rather than
relying on the terminal's grant.

## Windows

On Windows, the process owns the keyboard-hook thread and waits for native
readiness. `restart` stops and joins it before installing a replacement, even
when Windows silently removed the old hook. Left-Ctrl plus right-Alt is
reserved for AltGr typing; use left-Alt for Ctrl+Alt placement bindings.

## TUI

Start the stdlib ANSI dashboard with the same backend and config options:

```bash
./scripts/run.sh --backend dry-run tui
```

The dashboard keeps the existing line-oriented input model. Use:

```text
status
refresh
reload
restart
dispatch Ctrl+Alt+Left
quit
```

For a release-gated manual smoke run, verify the dashboard on each supported
backend, confirm the resolved window and hotkey capability labels, exercise
reload/restart/status/dispatch, and exit with `quit`. Missing GNOME or KDE
companions must remain visible as in-band diagnostics; the TUI must not fall
back to X11.

You can also pass a custom config path:

```bash
./scripts/run.sh --config ./path/to/config.toml status
```
