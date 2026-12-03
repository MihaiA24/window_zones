# Settings window

`window_zones_settings` edits the bindings and custom zones in the config file. It only writes the file; a running App applies the change through its watcher. It is a separate workspace member built with GPUI and gpui-component.

## Sub-features

- `settings-load`: `--config PATH` or the platform default path opens the file. The header shows the binding and custom-zone counts and the path. A missing file opens as an empty config; a directory or named pipe shows the read error instead of blocking. On Linux with `WAYLAND_DISPLAY` and `DISPLAY` both unset or empty it exits with status 1 and "cannot open the window: no display; set WAYLAND_DISPLAY or DISPLAY". A window the platform refuses exits with status 1; a display it cannot connect to makes GPUI panic (status 101).
- `settings-bindings`: the Bindings tab lists each hotkey as keys and its action. Add/Edit opens a dialog with a hotkey field, an action list and, for "Move to a zone", a zone list of built-in and custom zones. The field shows the keys it understood, or why it cannot read them. Delete removes the row; deleting the first binding keeps the comments above it, and deleting the last one leaves `bindings = []` under them. A binding change rewrites an inline `bindings = [...]` array, including an empty one, as `[[bindings]]` tables; the comments above the array stay once, above the first table.
- `settings-zones`: the Zones tab draws every built-in and custom zone on a miniature display with the hotkeys bound to it. Custom zones have Edit and delete. The zone dialog takes a name and percentages with a live preview. Renaming a zone renames it in the bindings that use it; when none does, the bindings are left as written.
- `settings-validate`: every dialog change passes the App's own config validation before the window keeps it. A rejected change keeps the dialog open with the reason (empty name, duplicate hotkey, unreadable key, zone outside the display). Deleting a zone a binding uses is refused with a notification.
- `settings-save`: Apply keeps a change in the window; the header then shows "Unsaved changes", Save is enabled and Reload reads "Discard changes". Save replaces the file atomically, keeping comments and untouched entries. A running App reloads it without `reload`; if the system refuses a hotkey, the App keeps its previous bindings and reports the error.
- `settings-conflict`: Save refuses to overwrite a file that changed on disk after the window read it or a config symlink redirected to a different file, even with identical contents. Discard changes reads the file again.
- `settings-invalid`: a file the App would reject shows its error instead of the tabs; nothing can be edited or saved until the file is fixed and reloaded.
- `settings-close`: closing the window with unsaved changes (window manager close or the title-bar close button) asks first: Keep editing, Discard and close, or Save and close. Keep editing preserves both applied changes and an open form's draft. A clean window closes at once.

## How to get to it (user POV)

- `cargo run --release -p window_zones_settings` for the discovered config, or `-- --config PATH` for another file. The installer does not build it.
- Leave a `window_zones run`/`tui`/tray session running to see the saved file applied.

## Driving it with verify

Preconditions:

- `"$V" launch` builds only `--bins` of the App; build the settings window separately: `cargo build --locked -p window_zones_settings`. Linux needs the build packages in `docs/runbooks/installation.md` and a Vulkan or OpenGL driver; under Xvfb, Mesa falls back to software presentation and logs DRI3 warnings.
- Use a private HOME/XDG and a copy of a config; never point it at the user's real config.

- **Not covered by maintained checks.** `check behaviors`, `check sessions` and `check e2e` do not open this window. Drive it directly on a private X display:
  1. Start `Xvfb :N -screen 0 1280x800x24 -nolisten tcp`. Write a starter config with `window_zones --config "$C" init --chord Ctrl+Alt`.
  2. Start the App on the same file with `--backend dry-run run`, its stdin from a FIFO and its output in a log.
  3. Use the private `DISPLAY=:N` and matching `XAUTHORITY` (if configured) for **every** X client, including `window_zones_settings`, `xdotool`, `import`, and the close-message sender. Unset `WAYLAND_DISPLAY` and `WAYLAND_SOCKET` for this X11 journey. Click with `xdotool mousemove X Y click 1`, type with `xdotool type`, and capture with `import -window root`.
  4. Add a custom zone and a binding to it, Apply each, and require the file hash to be unchanged. Save, then require the diff to contain only the new binding and `[zones]` entry, the App log to show the new count without `reload`, and the App to `dispatch` the new hotkey to the expected geometry. A fresh `status` process must report the same count.
- **Error paths.** In the same session: Apply an empty zone name and a duplicate hotkey and require the dialog error; delete a zone in use and require the notification with the hash unchanged; edit the file outside the window, then Save, and require the refusal with the outside edit kept; write invalid TOML and Reload, and require the error card. Restore the valid file afterwards.
- **Symlink conflict.** Open a config symlink, Apply a change, then redirect the symlink to a second file with identical contents. Save must show the conflict and leave both files unchanged. Discard changes should load the new target; reapply the edit and Save, then verify only that target changed.
- **Close guard.** Apply an edit, start another form and type a draft, then send the window manager close: a `WM_PROTOCOLS` client message carrying `WM_DELETE_WINDOW` to the window (`XSendEvent`, for example through Python `ctypes` and `libX11`). Require one confirmation even if close is requested again. Keep editing must restore the form with its draft intact and leave the applied edit staged. Discard and close must exit the process with the file hash unchanged; Save and close must exit with the applied edit written and the App reloaded. A clean or invalid-file window must exit on the first close without a dialog.
- **Hotkey-only edit.** Load a `[[bindings]]` entry with `hotkey = "Alt+A"` and a commented `[bindings.action]` subtable with `type = "center"`. Edit only the hotkey and Save. Require the diff to change only the hotkey value and the App to accept the saved file.
- **Inline bindings.** Load `# my bindings` above `bindings = [{ hotkey = "Alt+A", action = { type = "center" } }]` and an unused custom zone. Rename the zone and Save: require the diff to change only the zone line. Delete the binding and Save: require `# my bindings` above `bindings = []`. Add a binding and Save: require `# my bindings` once, above `[[bindings]]`.
- **No display.** Run `env -u DISPLAY -u WAYLAND_DISPLAY target/debug/window_zones_settings --config "$C"` under `timeout`. Require status 1 and the "no display" message, not a timeout.
- Keep the screenshots, the config before/after and its diff, the App log and the status outputs under `target/verification/`.

## Gotchas

- Xvfb has no window manager, so the title bar has no window controls there, and `xdotool windowclose`/`windowquit` do not deliver `WM_DELETE_WINDOW`; send the client message yourself. The title-bar close button needs a desktop with client-side decorations.
- Typed text reaches the window only while the pointer is over it; click the field first.
- The App debounces file changes; wait for its log line instead of sleeping once.
- The hotkey is typed as text, not recorded from a key press.
- macOS builds only on a macOS host (Metal shaders), so the Linux cross-check skips this crate and the macOS CI job builds it. The Windows cross-check needs MinGW `windres` and MinGW `gcc`, which `windres` runs as its preprocessor. Cargo caches the resource build: after adding or changing those tools, run `cargo clean -p gpui-pre --target x86_64-pc-windows-gnu` so the next check actually runs them.
- Comments inside an inline `bindings = [...]` array, or after it on the same line, can be lost when it becomes `[[bindings]]` tables: toml_edit resets the decor of converted tables. `init` writes `[[bindings]]`, so only hand-written files hit this.
- Seated desktops, Wayland, Windows and macOS windows are separate environments; an Xvfb pass does not cover them.
