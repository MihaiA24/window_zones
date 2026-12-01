use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::actions::{Action, Binding};
use crate::logging::open_checked;
use crate::zones::{ZoneDefinition, built_in_zone_from_name};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    #[serde(default)]
    pub bindings: Vec<Binding>,
    #[serde(default)]
    pub zones: BTreeMap<String, ZoneDefinition>,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid TOML config: {0}")]
    Toml(#[from] toml::de::Error),
    #[error(transparent)]
    Validation(#[from] BindingValidationError),
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BindingValidationError {
    #[error("malformed hotkey {raw}: {reason}")]
    MalformedHotkey { raw: String, reason: String },
    #[error("duplicate binding for hotkey {hotkey}")]
    DuplicateHotkey { hotkey: String },
    #[error("empty zone name")]
    EmptyZoneName,
    #[error("zone name {zone} conflicts with built-in zone name")]
    BuiltInZoneConflict { zone: String },
    #[error("duplicate zone name {zone}")]
    DuplicateZoneName { zone: String },
    #[error("invalid zone definition for {zone}: {reason}")]
    InvalidZoneDefinition { zone: String, reason: String },
    #[error("unknown zone {zone}")]
    UnknownZone { zone: String },
}

pub fn parse_config(input: &str) -> Result<AppConfig, ConfigError> {
    Ok(validate_and_normalize_app_config(toml::from_str(input)?)?)
}

pub fn validate_and_normalize_app_config(
    config: AppConfig,
) -> Result<AppConfig, BindingValidationError> {
    let mut normalized_zones = BTreeMap::new();
    for (name, zone) in config.zones {
        let normalized_name = normalize_zone_name_name(&name)?;
        if built_in_zone_from_name(&normalized_name).is_some() {
            return Err(BindingValidationError::BuiltInZoneConflict {
                zone: normalized_name,
            });
        }

        validate_zone_definition(&normalized_name, &zone)?;

        if normalized_zones
            .insert(normalized_name.clone(), zone)
            .is_some()
        {
            return Err(BindingValidationError::DuplicateZoneName {
                zone: normalized_name,
            });
        }
    }

    let mut bindings = validate_and_normalize_bindings(config.bindings)?;

    for binding in bindings.iter_mut() {
        if let Action::MoveToZone { zone } = &mut binding.action {
            let normalized_zone = normalize_zone_name_name(zone)?;

            if built_in_zone_from_name(&normalized_zone).is_none()
                && !normalized_zones.contains_key(&normalized_zone)
            {
                return Err(BindingValidationError::UnknownZone {
                    zone: normalized_zone,
                });
            }

            *zone = normalized_zone;
        }
    }

    Ok(AppConfig {
        bindings,
        zones: normalized_zones,
    })
}

pub fn validate_and_normalize_bindings(
    mut bindings: Vec<Binding>,
) -> Result<Vec<Binding>, BindingValidationError> {
    let mut seen = HashSet::new();

    for binding in bindings.iter_mut() {
        let normalized = normalize_hotkey(&binding.hotkey)?;
        if !seen.insert(normalized.clone()) {
            return Err(BindingValidationError::DuplicateHotkey { hotkey: normalized });
        }
        binding.hotkey = normalized;
    }

    Ok(bindings)
}

pub fn normalize_hotkey(input: &str) -> Result<String, BindingValidationError> {
    let mut modifiers = Vec::new();
    let mut key = None;

    if input.trim().is_empty() {
        return Err(BindingValidationError::MalformedHotkey {
            raw: input.to_string(),
            reason: "empty hotkey".to_string(),
        });
    }

    for token in input.split('+') {
        let canonical = canonicalize_hotkey_token(token)?;
        if is_modifier_token(&canonical) {
            modifiers.push(canonical);
        } else if key.is_none() {
            key = Some(canonical);
        } else {
            return Err(BindingValidationError::MalformedHotkey {
                raw: input.to_string(),
                reason: "multiple non-modifier keys".to_string(),
            });
        }
    }

    let key = key.ok_or_else(|| BindingValidationError::MalformedHotkey {
        raw: input.to_string(),
        reason: "missing key".to_string(),
    })?;

    modifiers.sort_by_key(|token| modifier_sort_key(token.as_str()));
    modifiers.dedup();

    modifiers.push(key);
    Ok(modifiers.join("+"))
}

fn normalize_zone_name_name(raw: &str) -> Result<String, BindingValidationError> {
    let normalized = raw.trim().to_ascii_lowercase();

    if normalized.is_empty() {
        return Err(BindingValidationError::EmptyZoneName);
    }

    Ok(normalized)
}

fn validate_zone_definition(
    name: &str,
    zone: &ZoneDefinition,
) -> Result<(), BindingValidationError> {
    let reason = if zone.width == 0 {
        "width must be greater than 0"
    } else if zone.height == 0 {
        "height must be greater than 0"
    } else if zone.x > 100 {
        "x must be in 0..=100"
    } else if zone.y > 100 {
        "y must be in 0..=100"
    } else if zone.width > 100 {
        "width must be in 1..=100"
    } else if zone.height > 100 {
        "height must be in 1..=100"
    } else if zone.x.saturating_add(zone.width) > 100 {
        "x + width must be <= 100"
    } else if zone.y.saturating_add(zone.height) > 100 {
        "y + height must be <= 100"
    } else {
        return Ok(());
    };

    Err(BindingValidationError::InvalidZoneDefinition {
        zone: name.to_string(),
        reason: reason.to_string(),
    })
}

fn canonicalize_hotkey_token(raw: &str) -> Result<String, BindingValidationError> {
    let token = raw.trim();
    if token.is_empty() {
        return Err(BindingValidationError::MalformedHotkey {
            raw: raw.to_string(),
            reason: "empty hotkey token".to_string(),
        });
    }

    let mut token = token.to_ascii_lowercase();
    let canonical = match token.as_str() {
        "control" => "ctrl",
        "option" => "alt",
        "command" | "meta" | "super" | "win" | "windows" => "cmd",
        "esc" => "escape",
        "enter" => "return",
        "spacebar" => "space",
        "pgup" | "page_up" => "pageup",
        "pgdn" | "page_dn" | "page_down" => "pagedown",
        "leftarrow" | "left_arrow" => "left",
        "rightarrow" | "right_arrow" => "right",
        "uparrow" | "up_arrow" => "up",
        "downarrow" | "down_arrow" => "down",
        "del" => "delete",
        "ins" => "insert",
        "period" => "dot",
        "alt" | "ctrl" | "shift" | "cmd" | "escape" | "return" | "space" | "tab" | "backspace"
        | "delete" | "insert" | "home" | "end" | "pageup" | "pagedown" | "left" | "right"
        | "up" | "down" | "minus" | "equal" | "comma" | "dot" | "slash" | "quote" | "semicolon"
        | "leftbracket" | "rightbracket" | "backslash" | "backquote" | "printscreen"
        | "scrolllock" | "capslock" | "numlock" | "pause" => {
            return Ok(token);
        }
        _ if matches!(
            token.as_bytes(),
            [b'a'..=b'z' | b'0'..=b'9']
                | [b'f', b'1'..=b'9']
                | [b'f', b'1', b'0'..=b'9']
                | [b'f', b'2', b'0'..=b'4']
        ) =>
        {
            return Ok(token);
        }
        _ => {
            return Err(BindingValidationError::MalformedHotkey {
                raw: raw.to_string(),
                reason: format!("unknown key: {token}"),
            });
        }
    };
    token.replace_range(.., canonical);
    Ok(token)
}

fn is_modifier_token(token: &str) -> bool {
    matches!(token, "alt" | "ctrl" | "shift" | "cmd")
}

fn modifier_sort_key(token: &str) -> u8 {
    match token {
        "alt" => 0,
        "ctrl" => 1,
        "shift" => 2,
        "cmd" => 3,
        _ => 4,
    }
}

/// A commented starter config for zones, center, restore, and next/previous display,
/// under one modifier chord. Directional display bindings can be added by the user.
pub fn starter_config(chord: &str) -> String {
    let mut config = String::from(
        "# Window Zones config. Changes are picked up while the App runs.\n\
         #\n\
         # Actions: move-to-zone (zone = NAME), move-to-next-display, move-to-previous-display,\n\
         #   move-to-display (direction = left|right|up|down), center, restore.\n\
         # Built-in zones: left-half, right-half, top-half, bottom-half, top-left, top-right,\n\
         #   bottom-left, bottom-right, left-third, center-third, right-third, left-two-thirds,\n\
         #   right-two-thirds, maximize. Repeating left-half or right-half crosses to the\n\
         #   nearest horizontal display's opposite half, without wrapping at outer edges.\n\
         # Custom zones are percentages of the display's usable area:\n\
         #   [zones]\n\
         #   wide-center = { x = 10, y = 0, width = 80, height = 100 }\n\
         # Modifiers: ctrl, alt, shift, super (also cmd/meta/win). Keys: a-z, 0-9, f1-f24,\n\
         #   left, right, up, down, return, space, tab, backspace, escape, home, end, pageup,\n\
         #   pagedown, minus, equal, comma, dot, slash, quote, semicolon, leftbracket,\n\
         #   rightbracket, backslash, backquote.\n\n",
    );
    for (key, name) in [
        ("Left", "left-half"),
        ("Right", "right-half"),
        ("Up", "top-half"),
        ("Down", "bottom-half"),
        ("U", "top-left"),
        ("I", "top-right"),
        ("J", "bottom-left"),
        ("K", "bottom-right"),
        ("D", "left-third"),
        ("F", "center-third"),
        ("G", "right-third"),
        ("E", "left-two-thirds"),
        ("T", "right-two-thirds"),
        ("Return", "maximize"),
    ] {
        writeln!(
            config,
            "[[bindings]]\nhotkey = \"{chord}+{key}\"\naction = {{ type = \"move-to-zone\", zone = \"{name}\" }}\n"
        )
        .unwrap();
    }
    for (key, action) in [
        ("C", "center"),
        ("Backspace", "restore"),
        ("Shift+Right", "move-to-next-display"),
        ("Shift+Left", "move-to-previous-display"),
    ] {
        writeln!(
            config,
            "[[bindings]]\nhotkey = \"{chord}+{key}\"\naction = {{ type = \"{action}\" }}\n"
        )
        .unwrap();
    }
    config.truncate(config.trim_end().len());
    config.push('\n');
    config
}

/// Reads the config file at `path`; `None` when there is no file.
///
/// The type check runs before opening, so a named pipe fails instead of
/// blocking the reader.
///
/// # Errors
///
/// Fails when `path` is not a regular file, such as a directory or named pipe,
/// or cannot be read as UTF-8 text.
pub fn read_config_file(path: &Path) -> io::Result<Option<String>> {
    let input = (|| {
        let mut file = open_checked(path, OpenOptions::new().read(true), |metadata| {
            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "config must be a regular file",
                ));
            }
            Ok(())
        })?;
        let mut input = String::new();
        file.read_to_string(&mut input)?;
        Ok::<_, io::Error>(input)
    })();
    match input {
        Ok(input) => Ok(Some(input)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Atomically replaces the config file at `path` with `contents`.
///
/// A symlinked config keeps its link and the link's target is replaced. An
/// existing file keeps its permissions, and replacing it requires write
/// permission on it. A running App reads either the old or the new file, never
/// a partial write.
///
/// # Errors
///
/// Fails when `path` is not a regular file or not writable, or when the staged
/// copy cannot be written or renamed into place. The original file is unchanged
/// after a failure.
pub fn replace_config_file(path: &Path, contents: &[u8]) -> io::Result<()> {
    static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);
    let (target, permissions) = match path.canonicalize() {
        Ok(target) => {
            if !target.metadata()?.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "config must be a regular file",
                ));
            }
            // Replacing the directory entry must not bypass write permission on the config.
            let permissions = File::options()
                .write(true)
                .open(&target)?
                .metadata()?
                .permissions();
            (target, Some(permissions))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Ok(link) = fs::read_link(path) {
                return replace_config_file(&path.with_file_name(link), contents);
            }
            (path.to_owned(), None)
        }
        Err(error) => return Err(error),
    };

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if permissions.is_some() {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let (temporary, mut file) = loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temporary = target.with_file_name(format!(
            ".window-zones-config-{}-{id}.tmp",
            std::process::id()
        ));
        match options.open(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };
    let staged = (|| {
        file.write_all(contents)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()
    })();
    drop(file);
    let result = staged.and_then(|()| fs::rename(&temporary, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_normalized_bindings_with_kebab_case_actions() {
        let config = parse_config(
            r#"
[[bindings]]
hotkey = "Ctrl+Alt+Left"
action = { type = "move-to-zone", zone = "left-half" }

[[bindings]]
hotkey = "Ctrl+Alt+Shift+Right"
action = { type = "move-to-next-display" }
"#,
        )
        .unwrap();

        assert_eq!(config.bindings.len(), 2);
        assert_eq!(config.bindings[0].hotkey, "alt+ctrl+left");
        assert_eq!(
            config.bindings[0].action,
            Action::MoveToZone {
                zone: "left-half".to_string()
            }
        );
        assert_eq!(config.bindings[1].action, Action::MoveToNextDisplay {});
    }

    #[test]
    fn parses_display_direction_center_and_restore_actions() {
        let config = parse_config(
            r#"
[[bindings]]
hotkey = "Ctrl+Alt+Shift+Up"
action = { type = "move-to-display", direction = "up" }

[[bindings]]
hotkey = "Ctrl+Alt+C"
action = { type = "center" }

[[bindings]]
hotkey = "Ctrl+Alt+Backspace"
action = { type = "restore" }
"#,
        )
        .unwrap();

        assert_eq!(
            config
                .bindings
                .iter()
                .map(|binding| binding.action.clone())
                .collect::<Vec<_>>(),
            vec![
                Action::MoveToDisplay {
                    direction: crate::Direction::Up
                },
                Action::Center {},
                Action::Restore {},
            ]
        );
    }

    #[test]
    fn rejects_fields_that_an_action_does_not_take() {
        for action in [
            r#"{ type = "move-to-next-display", zone = "left-half" }"#,
            r#"{ type = "move-to-previous-display", direction = "left" }"#,
            r#"{ type = "center", zone = "left-half" }"#,
            r#"{ type = "restore", zone = "left-half" }"#,
            r#"{ type = "move-to-zone", zone = "left-half", direction = "left" }"#,
            r#"{ type = "move-to-display", direction = "sideways" }"#,
        ] {
            let input = format!("[[bindings]]\nhotkey = \"Ctrl+Alt+X\"\naction = {action}\n");
            assert!(
                matches!(parse_config(&input), Err(ConfigError::Toml(_))),
                "{action}"
            );
        }
    }

    #[test]
    fn starter_config_is_a_valid_config_for_each_chord() {
        for chord in ["Ctrl+Alt", "Ctrl+Super"] {
            let config = parse_config(&starter_config(chord)).unwrap();
            assert_eq!(config.bindings.len(), 18, "{chord}");
        }
    }

    #[test]
    fn parses_and_validates_custom_zones() {
        let config = parse_config(
            r#"
[zones]

a = { x = 10, y = 0, width = 40, height = 100 }

[[bindings]]
hotkey = "Ctrl+Alt+Left"
action = { type = "move-to-zone", zone = "a" }
"#,
        )
        .unwrap();

        assert_eq!(config.zones["a"].height, 100);
        assert_eq!(
            config.bindings[0].action,
            Action::MoveToZone {
                zone: "a".to_string()
            }
        );
    }

    #[test]
    fn rejects_unknown_zone_names_when_parsing() {
        let err = parse_config(
            r#"
[[bindings]]
hotkey = "Ctrl+Alt+Left"
action = { type = "move-to-zone", zone = "left-quarter" }
"#,
        )
        .unwrap_err();

        assert!(matches!(
            err,
            ConfigError::Validation(BindingValidationError::UnknownZone { .. })
        ));
    }

    #[test]
    fn rejects_duplicate_zone_names_with_builtin_collisions() {
        let err = parse_config(
            r#"
[zones]
left-half = { x = 0, y = 0, width = 50, height = 100 }

[[bindings]]
hotkey = "Ctrl+Alt+Left"
action = { type = "move-to-zone", zone = "left-half" }
"#,
        )
        .unwrap_err();
        assert!(matches!(
            err,
            ConfigError::Validation(BindingValidationError::BuiltInZoneConflict { zone })
                if zone == "left-half"
        ));
    }

    #[test]
    fn rejects_invalid_custom_zone_geometry() {
        let err = parse_config(
            r#"
[zones]
a = { x = 90, y = 0, width = 20, height = 100 }

[[bindings]]
hotkey = "Ctrl+Alt+Left"
action = { type = "move-to-zone", zone = "a" }
"#,
        )
        .unwrap_err();
        assert!(matches!(
            err,
            ConfigError::Validation(BindingValidationError::InvalidZoneDefinition { zone, .. })
                if zone == "a"
        ));
    }

    #[test]
    fn rejects_unknown_config_fields_as_parse_errors() {
        let err = parse_config(
            r#"
[[bindngs]]
hotkey = "Ctrl+Alt+Left"
action = { type = "move-to-zone", zone = "left-half" }
"#,
        )
        .unwrap_err();

        assert!(matches!(err, ConfigError::Toml(_)));
    }

    #[test]
    fn defaults_missing_bindings_to_empty_config() {
        let config = parse_config("").unwrap();
        assert!(config.bindings.is_empty());
    }

    #[test]
    fn normalizes_hotkey_spacing_case_and_modifier_order() {
        let normalized = normalize_hotkey(" ctrl + Alt + Left ").unwrap();
        assert_eq!(normalized, "alt+ctrl+left");
    }

    #[test]
    fn normalizes_hotkey_aliases() {
        assert_eq!(normalize_hotkey("Ctrl+Alt+Esc").unwrap(), "alt+ctrl+escape");
        assert_eq!(normalize_hotkey("Shift+Enter").unwrap(), "shift+return");
        assert_eq!(normalize_hotkey("Super+Page_Up").unwrap(), "cmd+pageup");
    }

    #[test]
    fn accepts_f24_and_rejects_unknown_keys() {
        assert_eq!(normalize_hotkey("ctrl+f24").unwrap(), "ctrl+f24");
        for hotkey in ["ctrl+foo", "ctrl+f0", "ctrl+f25", "ctrl+f01"] {
            assert!(matches!(
                normalize_hotkey(hotkey),
                Err(BindingValidationError::MalformedHotkey { reason, .. })
                    if reason.starts_with("unknown key")
            ));
        }
    }

    #[test]
    fn validates_and_normalizes_bindings() {
        let config = vec![
            Binding {
                hotkey: " Ctrl + Alt + Left ".to_string(),
                action: Action::MoveToNextDisplay {},
            },
            Binding {
                hotkey: "ctrl+alt+shift+right ".to_string(),
                action: Action::MoveToPreviousDisplay {},
            },
        ];

        let validated = validate_and_normalize_bindings(config).unwrap();
        assert_eq!(validated[0].hotkey, "alt+ctrl+left");
        assert_eq!(validated[1].hotkey, "alt+ctrl+shift+right");
    }

    #[test]
    fn rejects_duplicate_hotkeys_after_normalization() {
        let err = validate_and_normalize_bindings(vec![
            Binding {
                hotkey: " Ctrl + Alt + Left ".to_string(),
                action: Action::MoveToNextDisplay {},
            },
            Binding {
                hotkey: "ctrl+alt+left".to_string(),
                action: Action::MoveToPreviousDisplay {},
            },
        ])
        .unwrap_err();

        assert_eq!(
            err,
            BindingValidationError::DuplicateHotkey {
                hotkey: "alt+ctrl+left".to_string()
            }
        );
    }

    #[test]
    fn rejects_malformed_hotkeys_on_validation() {
        let err = validate_and_normalize_bindings(vec![Binding {
            hotkey: "  +left ".to_string(),
            action: Action::MoveToNextDisplay {},
        }])
        .unwrap_err();

        assert!(matches!(
            err,
            BindingValidationError::MalformedHotkey { .. }
        ));
    }
}
