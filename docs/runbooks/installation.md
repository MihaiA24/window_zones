# Installation Runbook

## Prerequisites

- Rust toolchain with `cargo`, and Python 3 for Cargo's JSON artifact stream, in `PATH`.
- On Linux, `pkg-config` and D-Bus development headers are required for tray
  and KWin companion support:
  - Debian/Ubuntu: `sudo apt install pkg-config libdbus-1-dev`
  - Fedora: `sudo dnf install pkgconf-pkg-config dbus-devel`
- To build the optional settings window on Linux, also the fontconfig, Wayland,
  xkbcommon-x11 and X11-xcb development files; running it needs a Vulkan or
  OpenGL driver:
  - Debian/Ubuntu: `sudo apt install libfontconfig-dev libwayland-dev libxkbcommon-x11-dev libx11-xcb-dev`
  - Fedora: `sudo dnf install fontconfig-devel wayland-devel libxkbcommon-x11-devel libxcb-devel`
- (Optional) `$HOME/.local/bin` on `PATH` for default installation location.
- For GNOME Wayland, GNOME Shell 50 or 51, `gnome-extensions`, and
  `glib-compile-schemas` (the GLib schema compiler) are required when using the
  optional companion. The installer checks for the compiler before building or
  replacing installed files; installs without `--gnome-extension` and uninstalls
  do not require it. Install steps are in `docs/runbooks/gnome-wayland.md`.
- For KDE Plasma Wayland, `kpackagetool6` is required to install the KWin
  script; setup steps are in `docs/runbooks/kde-wayland.md`.

Run the installer as your desktop user, not with `sudo`. Binaries use the chosen
prefix; companions and autostart are per-user. On Linux, absolute `XDG_CONFIG_HOME`
and `XDG_DATA_HOME` override `~/.config` and `~/.local/share`; empty or relative
values fall back to those home directories, matching config discovery.

## Install and initialize

The default installs a release build of the App to `~/.local/bin/window_zones`:

```bash
./scripts/install.sh --init-config
```

The installer ends by checking that typing `window_zones` runs the binary it just
installed: it prints `Ready: run window_zones from any terminal` when it does,
a warning naming the other copy when an earlier `PATH` entry shadows it, or the
command that adds `<prefix>/bin` to `PATH` for your login shell. Copy the printed
command as-is: it preserves literal spaces, dollar signs, quotes, backslashes,
and backticks in the prefix for bash, zsh, and fish.

`--init-config` runs the installed `window_zones init`. It writes a starter config
to `$XDG_CONFIG_HOME/window_zones/config.toml` when that variable is absolute,
otherwise `$HOME/.config/window_zones/config.toml` on Linux, and to
`~/Library/Application Support/window_zones/config.toml` on macOS.
It never overwrites an existing config: an existing file is reported and returns
success. An initialization error is printed as a warning; resolve it before
starting the listener. You can run the same step separately:

```bash
"$HOME/.local/bin/window_zones" init
```

Install the appropriate companion (Linux) and start the listener automatically:

```bash
# GNOME Wayland
./scripts/install.sh --gnome-extension --init-config --autostart

# KDE Plasma Wayland
./scripts/install.sh --kwin-script --init-config --autostart

# macOS
./scripts/install.sh --init-config --autostart
```

On KDE, the installer also starts and supervises `window_zones_kwin` when
`--autostart` is selected. Enable the KWin script once in System Settings.

### Installer options

| Option | Effect |
| --- | --- |
| `-p, --prefix PATH` | Binary installation prefix; default `$HOME/.local` or `WINDOW_ZONES_INSTALL_PREFIX`. |
| `-b, --binary NAME` | Select a Cargo binary; default `window_zones`. |
| `--release` | Build/install the release profile (default). |
| `--debug` | Build/install the debug profile. |
| `--gnome-extension` | Linux only: install the GNOME Shell companion and attempt to enable it. Refused on macOS. |
| `--kwin-script` | Linux only: install/upgrade the KWin script and install `window_zones_kwin` alongside the selected binary. Refused on macOS. |
| `--init-config` | Run the installed App's non-overwriting `init` command. Requires `--binary window_zones`. |
| `--autostart` | Linux: install the App's systemd user unit, or an XDG login entry when the user manager or graphical session target is inactive. An installed KWin companion is started and supervised too. macOS: install and load a per-user LaunchAgent. Requires `--binary window_zones`. |
| `--uninstall` | Remove installations recorded for the chosen prefix; preserve the user config. No build is performed. |
| `-h, --help` | Show usage. |

For example, use a custom prefix or a debug build:

```bash
./scripts/install.sh --prefix "$HOME/apps/window-zones" --binary window_zones --init-config
./scripts/install.sh --debug
```

The script resolves the repository relative to its location, builds the selected
binaries with `cargo build --locked`, and installs the executable paths reported
by Cargo's JSON artifact stream. `CARGO_TARGET_DIR`, configured target directories
and `CARGO_BUILD_TARGET`/`build.target` are honored; stale unqualified binaries
are not selected. Prefixes are canonicalized for ownership and autostart.
Reinstall preserves user config and ownership records. Re-run with `--autostart`
after changing prefix so the service points at the new binary.

## GNOME Shell companion

`--gnome-extension` installs `metadata.json` and `extension.js` into
`${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/window-zones@mihai-a24/`,
along with `schemas/org.gnome.shell.extensions.window-zones.gschema.xml`. It
compiles the per-extension schema directory with `glib-compile-schemas` to create
`schemas/gschemas.compiled`, then enables the companion. No system-wide schema
installation or root access is needed. GNOME Shell only knows extensions it
scanned at login, so `gnome-extensions enable` refuses one installed during the
session; the installer then adds `window-zones@mihai-a24` to
`org.gnome.shell enabled-extensions` itself, which the next login reads.

**GNOME on Wayland needs a log out/in after installing or upgrading the companion.**
Re-run the installer with `--gnome-extension` to replace the companion sources,
install its schema XML and rebuild its compiled schema cache, including when
upgrading an older installation without schemas. A running Shell keeps its loaded
companion until the fresh login; follow the [GNOME lifecycle runbook](gnome-wayland.md).
Reinstall preserves user config and existing extension settings. The installer
records the owning prefix in the companion's `.window-zones-install-prefix`
marker. Uninstall disables the extension, removes its enabled-list entry and
deletes its files, including the schema XML and compiled cache, only while that
marker matches the selected prefix. Missing or different ownership leaves the
companion, schemas and activation unchanged; reinstall with `--gnome-extension`
from the intended prefix before removing it. Removing the owned companion does
not reset its saved GSettings values.

Upgrade the binary and companion together: the combined contract uses
`org.window_zones.Gnome2`, with identified-window moves and optional
`transition-metrics`; a previously loaded `Gnome1` companion is incompatible.

Verify after logging back in:

```bash
gnome-extensions info window-zones@mihai-a24
gsettings get org.gnome.shell disable-user-extensions
```

The extension must report **State: ACTIVE** and `disable-user-extensions` must
be **false**. If user extensions are globally disabled, explicitly enable them
with `gsettings set org.gnome.shell disable-user-extensions false`.

## KWin script and companion

`--kwin-script` installs the `KWin/Script` package from `kwin-script/` with
`kpackagetool6`, or upgrades the installed package with `--upgrade`. Its package
ID is **`window-zones`**. It also builds and installs
`<prefix>/bin/window_zones_kwin`; upgrade the script and binary together.

The App, KWin script and Rust companion use protocol major 4 for identified-window
moves and queue-aware completion deadlines. Upgrade all three together; older
files are incompatible.

Enable **Window Zones** in **System Settings -> Window Management -> KWin
Scripts**. After upgrading, disable/re-enable the script to reload its code and
release old shortcut registrations.

With `--kwin-script --autostart`, the installer manages both the Rust companion
and App on the graphical user's session bus. Running `--autostart` later also
recognizes the companion recorded for the same prefix. With user systemd it
installs `window-zones-kwin.service` and orders the App after the companion
acquires `org.window_zones.KWin`. The App stays running while the companion
recovers, reconnecting when it becomes available again.

Without an active systemd `graphical-session.target`, `window_zones_kwin.desktop`
starts an installed KDE session launcher at login. It starts the companion,
waits for its bus name, then starts the App and supervises both. This fallback
needs `flock` (util-linux) and `busctl` or `dbus-send`. Reinstall restarts the
owned launcher onto new binaries; the KWin script still needs the reload above.

For an install **without `--autostart`**, start the Rust companion manually
before the App and keep it running:

```bash
"$HOME/.local/bin/window_zones_kwin"
```

A second companion exits 75 instead of queueing behind the service-name owner.
Both the systemd unit and XDG supervisor stop retrying that duplicate-owner
exit; stop the existing companion before starting another.

See [KDE Wayland](kde-wayland.md) for startup and runtime checks.

## Autostart, supervision, and logs

### Linux: systemd user unit

On Linux, `--autostart` writes
`${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/window-zones.service` with:

```ini
[Unit]
Description=Window Zones hotkey listener
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=simple
ExecStart="<prefix>/bin/window_zones" run
Restart=on-failure
RestartSec=2
RestartPreventExitStatus=75

[Install]
WantedBy=graphical-session.target
```

The installer substitutes and escapes the absolute installed binary path.
It selects systemd only when the user manager is reachable and
`graphical-session.target` is active, then reloads/enables the owned units and
requests startup. The App and KWin companion units are enabled in one call, so
if systemd refuses either, neither is enabled and the XDG login entries stay.
Diagnostics report the observed service state, including
duplicate-owner exit 75, rather than assuming a successful start job is a live App.
On GNOME, when the companion is not on the session bus yet (it was just
installed and GNOME Shell loads it at login), the service is only enabled and
starts at the next login instead of retrying until then. Re-running the
installer without `--autostart` also restarts active services only when their
installed executable paths still belong to the selected prefix.

The unit participates in the graphical session lifecycle: it starts with the
desktop session and stops at logout. The `run` command continues when stdin
is closed or is not a terminal, and writes logs to stdout/stderr, captured
by the user journal:

```bash
systemctl --user status window-zones      # state, pid, last log lines
systemctl --user stop window-zones        # stop until the next login
systemctl --user start window-zones
systemctl --user disable --now window-zones   # stop and no longer start at login
journalctl --user -u window-zones -f
```

For KDE, use the same commands with `window-zones-kwin` to manage the companion
and `journalctl --user -u window-zones-kwin -f` for its logs. Both units stop at
graphical logout. Stop the App first when deliberately shutting down both.

While the service runs, it uses one desktop notification that updates in place.
It sends config errors and refused hotkeys immediately, and waits through 20
seconds of continuous outage before reporting an unavailable companion. If
delivery fails, it retries while the notice is still relevant.

The App's single-instance lock rejects a second listener with exit status **75**
(`EX_TEMPFAIL`). `RestartPreventExitStatus=75` stops systemd retrying that exit,
so an already-running instance does not cause a restart/log loop. Other failures
are retried after two seconds. Stop the other listener before manually starting
or restarting the service.

If the user manager or its graphical-session target is unavailable, non-KDE
installs use `${XDG_CONFIG_HOME:-$HOME/.config}/autostart/window_zones.desktop`,
without supervision or guaranteed journal capture. KDE instead uses
`window_zones_kwin.desktop` and the owned session launcher above.
It retries crashes after two seconds, but does not retry exit 75 or an App
that exits normally.

KDE launcher state lives in an owned private runtime directory. `flock` releases
ownership on a crash; the lock inode remains so competing launchers cannot
lock different files. PID/start-tick and boot identities are timezone-independent,
and guarded cleanup handles orphaned supervisors before replacement/removal.
Stopping the launcher stops its supervised App and companion.

Installs from earlier commits of this unpublished branch must be stopped and
uninstalled with that revision before reinstalling; legacy KDE state is not
migrated.

To switch from XDG to systemd, re-run the installer with `--autostart` inside a
desktop with an active graphical target. If an owned KDE XDG launcher exists
and the selected prefix has no recorded KWin companion, run with
`--kwin-script --autostart` or uninstall the old setup first. Otherwise the
installer refuses the switch before making changes.

The installer checks the previous prefix's desktop entries, ownership record,
and KDE launcher marker. It stops the owned KDE launcher and removes the owned
XDG entries only after writing the replacement units, reloading user systemd,
and enabling all the replacement units. A failure in those steps leaves the
XDG entries and running launcher in place. Unowned or malformed desktop
entries are preserved. The switch does not replace the user config.

### macOS LaunchAgent

On macOS, `--autostart` writes
`~/Library/LaunchAgents/org.window_zones.run.plist`, which runs
`"<prefix>/bin/window_zones" run` (absolute path, XML-escaped) with `RunAtLoad`
and sends stdout/stderr to `~/Library/Logs/window_zones.log`. It then runs
`launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/org.window_zones.run.plist`
for a new registration. A loaded agent already pointing to the same executable
is restarted with `launchctl kickstart -k`, avoiding an immediate unload/reload.
Changing the installation prefix unloads the earlier registration and bootstraps
the replacement. launchd loads the agent at every GUI login and stops it at
logout. If `bootstrap` fails (for example over SSH without a GUI login), the
installer warns; the agent still loads at the next login. Re-running the
installer without `--autostart` restarts a running agent only when its plist
still names this prefix's executable.

The agent has no `KeepAlive`: launchd cannot exempt exit status **75** (another
instance owns the hotkeys) from restarts, so the listener starts once per login
or load and is never respawned. Restart it yourself after a crash:

```bash
launchctl print gui/$(id -u)/org.window_zones.run      # state, pid, last exit status
launchctl kickstart -k gui/$(id -u)/org.window_zones.run   # start or restart
launchctl bootout gui/$(id -u)/org.window_zones.run    # stop until the next login
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/org.window_zones.run.plist   # load again
tail -f ~/Library/Logs/window_zones.log
```

The log is appended to and never rotated; truncate it with
`: > ~/Library/Logs/window_zones.log` if it grows. To stop autostart permanently,
uninstall (below) or remove the plist after `bootout`.

Window moves use native Accessibility, not `osascript` or System Events. Under
launchd the installed `<prefix>/bin/window_zones` binary needs the grant:

- **Accessibility**: System Settings > Privacy & Security > Accessibility, click
  **+**, press Cmd+Shift+G, enter the binary path (for example
  `~/.local/bin/window_zones`) and enable it. Global input capture must also be
  permitted; follow any Input Monitoring prompt for the responsible process.

If macOS no longer recognizes the grant after a rebuild or reinstall, re-add the
installed binary, then
`launchctl kickstart -k gui/$(id -u)/org.window_zones.run`. A terminal run may use
the terminal app's permission instead. A listener that failed to register needs
runtime `restart` or a process restart after permission is restored;
registration retries alone do not reconstruct it.

Background problem/recovery notices use `osascript` Standard Additions, with
text passed as arguments rather than interpolated code. Check the sender shown
in Notification Center and its preferences when notices are not visible.
Follow the [native macOS smoke procedure](testing.md#macos-native-smoke-ungated).

## Verify and uninstall

```bash
"$HOME/.local/bin/window_zones" --help
"$HOME/.local/bin/window_zones" status
```

Substitute your prefix if it differs. Follow the compositor-specific runbook for
companion and hotkey verification. Report observed results, limitations, and
retained evidence paths in the PR description. Verifier cleanup preserves its
evidence; do not check verification artifacts into the repository.
`bash scripts/test-install.sh` verifies these lifecycle and ownership paths
against isolated Linux/systemd/XDG and macOS/launchd command boundaries.
It does not prove real login-session startup, systemd or launchd behavior.

Uninstall using the same prefix used for installation:

```bash
./scripts/install.sh --uninstall
./scripts/install.sh --prefix "$HOME/apps/window-zones" --uninstall
```

The installer records its installed binaries and optional features in
`<prefix>/share/window-zones/install-record`. On Linux, uninstall stops/disables
the App and KWin companion services only when their units still reference this
prefix, then removes their owned units and desktop entries. It stops the owned
KDE fallback launcher before removing its binaries. GNOME extension cleanup and
KWin script cleanup each require their package's ownership marker to match this
prefix; an old prefix cannot disable or delete a replacement companion. KWin
activation cleanup also requires the Plasma tools. On macOS, it boots out
the loaded LaunchAgent and removes its plist only if the plist's executable
still belongs to the selected prefix; an old prefix cannot uninstall another
prefix's replacement agent. The log file is kept. It then removes recorded
binaries (including the KWin companion). No other extension, KWin package,
launch agent, or binary is removed. **The config is kept.**
Repeated uninstall is safe. Older installations without an ownership record must
first be upgraded with this installer and the same feature flags, or be removed
manually.

If session tools are unreachable, stop any manually running App or KWin
companion and log out/in to unload a removed compositor companion. The installer
prints warnings for session operations it cannot complete.
