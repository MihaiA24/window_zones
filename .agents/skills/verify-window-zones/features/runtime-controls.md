# Runtime controls

Users keep the background utility alive through a line-oriented CLI, ANSI dashboard or optional tray, inspect status, reload/restart and close the runtime cleanly.

## Sub-features

- `runtime-cli`: `run` accepts status/help/reload/restart/dispatch and remains responsive.
- `runtime-tui`: the dashboard exposes backend/capabilities/config/bindings/action/error and accepts status/refresh aliases. A pending config reload remains visible separately from the last event until it resolves.
- `runtime-exit`: `quit`, `q`, `exit` and terminal EOF end plain interactive sessions without stranded listeners. Plain non-terminal `run` survives stdin EOF; TUI exits on any EOF. Supported tray mode has no stdin reader and uses menu Quit.
- `runtime-tray`: Linux/Windows tray menu exposes Show status, Reload, Restart and Quit. Windows uses the stock application icon. Linux waits for successful StatusNotifier/AppIndicator registration before announcing readiness; missing/refusing hosts fail startup, and watcher/worker loss ends the runtime with exit 1. Unsupported platforms warn and continue without tray.
- `runtime-init`: `init` writes starter bindings once. `--force` replaces an existing file only after the replacement has been written successfully.
- `runtime-owner`: native `run`/`tui` own one session lock; a second exits 75. Unix lock/PID/dispatch files live in an owned private directory; stale PID symlinks cannot overwrite their targets.
- `runtime-notify`: plain CLI and tray runtime problems notify on Linux/macOS when stdout is not a terminal and the backend is native. Config problems/refused hotkeys are eligible immediately; unavailable hotkeys wait twenty seconds without resetting grace for changed diagnostics. Failed delivery is retried while the notice is still relevant; a macOS `osascript` delivery still running after five seconds is killed and counts as failed. Missing config alone is silent; TUI has no notifier.
- `runtime-perf`: opt-in JSONL logging records dispatch outcomes and available native metrics, persists through restart and disables visibly on write failure.
- `runtime-logging`: explicit `--log-file` appends timestamped session/config/hotkey/dispatch events, stays open across restart and closes on normal Quit. File or diagnostic sink errors do not replace operation exit codes. Neither log option can target the config file (Unix also catches hard links; Windows does not) or open a FIFO.
- `runtime-install`: installer ownership survives reinstall/uninstall, duplicate exit 75, inactive graphical-session targets and KDE launcher crashes without changing user config. Linux systemd cutover retains old XDG entries until the replacement units are enabled. Failed `enable` removes the links created by that attempt, not pre-existing links or installed files. Cutover refuses to retire an owned KDE launcher without a replacement and leaves malformed desktop entries alone. The fixture proves preservation of an unowned malformed entry, not one with a matching owned `Exec` line.

## How to get to it (user POV)

- Start `scripts/run.sh … run`, or the binary with no command (the binary defaults to run; the runner itself defaults to safe status).
- Start `scripts/run.sh … tui` and type dashboard commands at `window-zones tui> `.
- Start `scripts/run.sh … run --tray` on a supported desktop, then open `Window Zones` and click Show status, Reload, Restart or Quit.
- In plain `run`/`tui`, type `help`/`?`, `status`, TUI `refresh`, `reload`, `restart`, `dispatch HOTKEY`, a bare hotkey or a quit alias. Supported tray mode ignores stdin and uses menu controls. TUI always exits on EOF; plain non-terminal `run` needs explicit Quit or process supervision.

## Driving it with verify

Preconditions:

- Baseline/current build. Tray menu proof additionally needs a host; GNOME's synthetic smoke supplies AppIndicator, while the baseline CLI/PTY fixtures do not.

- **Maintained matrix first.** `"$V" check sessions` covers CLI/TUI reload/watcher/cancel variants and all four shutdown forms, with fresh-process persistence and unchanged config checks. It does not cover help/bare-hotkey/default-binary/tray entries; use the recipes below for those paths.
- **CLI lifecycle.** `"$V" drive session --mode run` observes the real prompt, sends status/dispatch/reload/restart, waits for resulting state and exits cleanly.
- **TUI lifecycle.** `"$V" drive session --mode tui` observes `Window Zones TUI`, backend/capability labels, refresh and last action; capture the raw ANSI transcript as the actual surface alongside the readable transcript.
- **Help/refresh.** `"$V" drive session --mode run --command help --expect 'Commands:' --command '?' --expect 'Commands:'`; `"$V" drive session --mode tui --command refresh --expect 'Window Zones TUI'`. A TUI help request redraws the dashboard, not CLI help text.
- **Exit/cancel paths.** Repeat both modes with `--quit quit`, `--quit q`, `--quit exit`, and `--quit eof` for changes affecting shutdown. Require `Session closed.` and exit 0, with no active owned PID afterward. Run a status-only custom session to cancel before dispatch.
- **Error/empty.** `"$V" drive session --mode run --command dispatch --expect 'missing hotkey argument'`; in TUI first use `--command status --expect 'Hotkey state: Registered'`, then `--command dispatch --expect 'Last event: unknown command: missing hotkey argument'`. This is a parser diagnostic, not a dispatch attempt. Use empty/missing fixtures for zero bindings, restore valid, and assert intentional unbound dispatch errors without closing the runtime.
- **Persistence.** `"$V" drive session --mode tui --journey reload` verifies restart reads disk and clears prior runtime action; afterward `"$V" drive cli --expect 'binding count: 5' --expect 'last action: <none>' -- status` confirms a new process.
- **Tray flag validation.** `"$V" drive cli --expect-exit 1 --expect '--tray is only valid' -- status --tray` exercises the invalid combination without starting a desktop tray. It does not exercise menu clicks.
- **Linux tray failure lifecycle.** `drive tests` runs public CLI cases against private D-Bus sessions: missing bus/watcher, refused registration and post-ready watcher/bus loss. Require exit 1 without panic or a false startup announcement; supported tray mode still ignores stdin. `"$V" drive smoke gnome` checks AppIndicator registration, native accelerators and Show status, Reload, Restart and Quit through exported menu events.
- **Native lifecycle.** `"$V" check e2e` owns X11. `"$V" drive smoke gnome` and `"$V" drive smoke kde-live` use their own TUI/runtime lifecycle assertions. Inspect backend/capability diagnostics and each action, not just a banner or growing log.
- **COSMIC lifecycle.** After building the custom compositor locally, `"$V" drive smoke cosmic` covers real CLI/TUI dispatch and clean Quit, shared Restore within each runtime, fresh-process config persistence and cleared history, session-owned profiling, and PID/start-checked cleanup. Build/smoke helpers never install a compositor, rewrite host shortcuts, or restart the user's session.
- **COSMIC build provenance.** The build helper captures bridge input hashes before staging and rejects changes before publishing its source/binary stamp. `python3 scripts/smoke/test_helpers.py` exercises an unchanged build and an edit during Cargo through the real helper and private Git checkout, with a fixture at the Cargo command boundary. This desktop-free regression does not prove native compositor behavior.
- **Initialization/persistence.** With the valid fixture, run `"$V" drive cli --expect 'Config already exists' -- init --chord Ctrl+Alt` and compare the recorded before/after config hashes. `"$V" drive session --mode run --journey starter` proves forced replacement, all eighteen bindings, within-session history and fresh-process persistence, then restores the baseline fixture. Its explicit chord does not prove the desktop default.
- **Service ownership/safety.** In an isolated native runtime directory, start `run` with closed stdin, then another `run`/`tui`: require exit 75 and the first process remaining usable. Close the first and require a fresh session to acquire ownership. Refuse symlink/non-private runtime directories; verify a stale PID symlink's unrelated target remains unchanged.
- **Notifications/profiling.** On an explicitly controlled desktop, observe problem/recovery notifications through terminal versus non-terminal and tray versus plain run. Dry-run must send none. On Sway, Hyprland and COSMIC, enable performance logging on the persistent session, not the dispatch client.
- **One-shot logging.** With the valid fixture, run:

  ```sh
  E=$("$V" logs --path-only)
  "$V" drive cli -- --log-file "$E/session-events.log" status
  "$V" drive cli --expect 'Dispatch state: Succeeded' -- \
    --log-file "$E/session-events.log" --perf-log "$E/dispatch.jsonl" dispatch Alt+Ctrl+Left
  "$V" drive cli --expect 'NoBindingForHotkey' -- \
    --log-file "$E/session-events.log" --perf-log "$E/dispatch.jsonl" dispatch Alt+Ctrl+F12
  ```

  Require the event log to retain the status session and append both dispatch outcomes. In `dispatch.jsonl`, require `ok` and `error` dispatch rows, each matching its own App PID's `session` row. These are separate dry-run processes, not profiling across restart.
- **Logging across restart.** `drive session` cannot pass either logging flag. `tests/logging.rs` checks session-log continuity through the pipe-fed `run` command. Runtime tests check performance-log survival; the native GNOME gate checks performance logging through a TUI restart.
- **Sink/error boundaries.** With session logging, `/dev/null/window_zones.log` (open failure) and `/dev/full` (write failure) must leave `status` usable. `tests/logging.rs` also routes stderr to `/dev/full`, requires invalid arguments and fatal performance-log startup errors to remain exit 1, and bounds explicit service Quit to avoid EOF hangs.
- **Installer boundaries.** On Linux, `bash scripts/test-install.sh` drives the real installer with isolated Linux/systemd/XDG and macOS/launchd command boundaries; other hosts explicitly skip this Linux fixture. Require target-qualified Cargo artifact selection despite stale unqualified binaries, cross-prefix XDG-to-systemd cutover, stale-lock/crash recovery, duplicate-owner diagnostics, prefix protection and preserved config. Execute the printed bash/zsh/fish PATH suggestion with an isolated HOME and a literal-metacharacter prefix. These fixtures are not a real systemd/launchd or login-session pass.
- **Native profiling.** After a measured GNOME move, attempt next/previous display on a one-display fixture. Its no-op row must have no previous transition timings. Current-action metrics are consumed once; a capability refresh is a live probe, not an action.

## Gotchas

- `verify launch` builds/seeds/probes; it intentionally leaves no idle daemon. Each `drive session` owns a fresh PTY and records exact input/result pairs.
- Native GNOME Shell 50/51 starts with the companion pre-enabled and its first-login welcome tour already acknowledged in the private fixture. The gate still requires actual native focus and input; failed focus retains a compositor screenshot, Overview state and GTK state. No seated settings are changed.
- The dashboard is line-oriented, not a cursor-key widget. Use actual command strings instead of screen coordinates, tab order or internal setters.
- GNOME's synthetic smoke drives the AppIndicator menu through its exported D-Bus events. It checks Show status, Reload, Restart, the live status row and Quit; it does not click the panel. Other tray hosts and Windows require their own menu evidence.
- Explicit backend/config flags, discovery, the binary's default run entry, help aliases and quit aliases are separate affected variants. A default lifecycle pass only covers the entry/options it records.
- Desktop state created by native fixtures differs from hardware/seated sessions. Synthetic evidence does not prove login-seat ownership, real monitor hardware, tray host integration or platform-specific lifecycle behavior.
- Native smoke uses Linux pidfds/start identities. KWin publishes and registers its identity before exec can make `/proc/<pid>/environ` unreadable; failed handoffs stop startup. Private registries retain discovered identities for inner and outer cleanup, including reparented helpers. `python3 scripts/smoke/test_helpers.py` covers unreadable environments, reused PIDs, foreign-process refusal, signal exit and completed TUI proof.
- A blocked seated companion-dependent phase emits one phase-level `SKIP` with the prerequisite reason. Its failed preflight assertions remain failures; this does not establish coverage of the checks that could not run.
- `verify drive tests` builds in persistent `target/verification-tests`, separate from the pinned App. Test/dev feature unification must not replace its binaries; generated Python bytecode must not invalidate source freshness.
