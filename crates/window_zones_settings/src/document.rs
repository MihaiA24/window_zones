//! The user's config file as an editable TOML document.
//!
//! An edit rewrites only the entries it touches, so comments and layout
//! elsewhere survive. Each edit must pass the App's own config validation
//! before it is kept, so the document always parses as a valid config. The
//! running App can still refuse it later, when it cannot register a hotkey.

use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;

use toml_edit::{
    Array, ArrayOfTables, DocumentMut, InlineTable, Item, RawString, Table, TableLike, Value,
};
use window_zones::{
    Action, AppConfig, Binding, BindingValidationError, ConfigError, ZoneDefinition, parse_config,
    read_config_file, replace_config_file,
};

pub(crate) struct ConfigDocument {
    path: PathBuf,
    /// The file content when it was loaded or last saved; `None` when there was no file.
    on_disk: Option<String>,
    document: DocumentMut,
    config: AppConfig,
    dirty: bool,
}

#[derive(Debug)]
pub(crate) enum LoadError {
    Read(io::Error),
    Invalid(ConfigError),
    Toml(toml_edit::TomlError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Read(error) => write!(formatter, "cannot read the config: {error}"),
            LoadError::Invalid(error) => error.fmt(formatter),
            LoadError::Toml(error) => write!(formatter, "invalid TOML config: {error}"),
        }
    }
}

#[derive(Debug)]
pub(crate) enum EditError {
    Invalid(BindingValidationError),
    ZoneInUse { zone: String, bindings: usize },
}

impl fmt::Display for EditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::Invalid(error) => error.fmt(formatter),
            EditError::ZoneInUse { zone, bindings } => write!(
                formatter,
                "zone {zone} is used by {bindings} binding{}; change or remove {} first",
                if *bindings == 1 { "" } else { "s" },
                if *bindings == 1 { "it" } else { "them" },
            ),
        }
    }
}

#[derive(Debug)]
pub(crate) enum SaveError {
    /// The file no longer matches what was loaded; saving would discard someone else's edit.
    ChangedOnDisk,
    Io(io::Error),
}

impl fmt::Display for SaveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::ChangedOnDisk => formatter.write_str(
                "the config changed on disk since it was loaded; reload it, then make your edits again",
            ),
            SaveError::Io(error) => write!(formatter, "cannot write the config: {error}"),
        }
    }
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        SaveError::Io(error)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Edit {
    /// Replaces the binding at `index`, or appends one when `index` is `None`.
    PutBinding {
        index: Option<usize>,
        binding: Binding,
    },
    RemoveBinding(usize),
    /// Creates a custom zone, or replaces `previous`; a new name renames it and
    /// the bindings that use it.
    PutZone {
        previous: Option<String>,
        name: String,
        zone: ZoneDefinition,
    },
    RemoveZone(String),
}

impl ConfigDocument {
    /// Reads `path`; a missing file is an empty config that saving creates.
    pub(crate) fn load(path: PathBuf) -> Result<Self, LoadError> {
        let on_disk = read_config_file(&path).map_err(LoadError::Read)?;
        let text = on_disk.as_deref().unwrap_or_default();
        let config = parse_config(text).map_err(LoadError::Invalid)?;
        let document = text.parse::<DocumentMut>().map_err(LoadError::Toml)?;
        Ok(Self {
            path,
            on_disk,
            document,
            config,
            dirty: false,
        })
    }

    /// The validated config, with hotkeys and zone names normalized as the App sees them.
    pub(crate) fn config(&self) -> &AppConfig {
        &self.config
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn apply(&mut self, edit: Edit) -> Result<(), EditError> {
        let mut document = self.document.clone();
        match edit {
            Edit::PutBinding { index, binding } => put_binding(&mut document, index, &binding),
            Edit::RemoveBinding(index) => remove_binding(&mut document, index),
            Edit::PutZone {
                previous,
                name,
                zone,
            } => {
                let name = name.trim().to_ascii_lowercase();
                if previous.as_deref() != Some(name.as_str())
                    && self.config.zones.contains_key(&name)
                {
                    return Err(EditError::Invalid(
                        BindingValidationError::DuplicateZoneName { zone: name },
                    ));
                }
                put_zone(&mut document, previous.as_deref(), &name, zone);
            }
            Edit::RemoveZone(name) => {
                let bindings = self.bindings_using_zone(&name);
                if bindings > 0 {
                    return Err(EditError::ZoneInUse {
                        zone: name,
                        bindings,
                    });
                }
                if let Some(zones) = document.get_mut("zones").and_then(Item::as_table_like_mut)
                    && let Some(key) = zone_key(zones, &name)
                {
                    zones.remove(&key);
                }
            }
        }
        self.config = parse_config(&document.to_string()).map_err(|error| match error {
            ConfigError::Validation(error) => EditError::Invalid(error),
            // Edits only write values the document model can represent.
            ConfigError::Toml(error) => unreachable!("edit produced invalid TOML: {error}"),
        })?;
        self.document = document;
        self.dirty = true;
        Ok(())
    }

    pub(crate) fn bindings_using_zone(&self, zone: &str) -> usize {
        self.config
            .bindings
            .iter()
            .filter(|binding| matches!(&binding.action, Action::MoveToZone { zone: used } if used == zone))
            .count()
    }

    /// Writes the document unless the file changed since it was loaded or saved.
    pub(crate) fn save(&mut self) -> Result<(), SaveError> {
        if read_config_file(&self.path)? != self.on_disk {
            return Err(SaveError::ChangedOnDisk);
        }
        let text = self.document.to_string();
        if let Some(parent) = self
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        replace_config_file(&self.path, text.as_bytes())?;
        self.on_disk = Some(text);
        self.dirty = false;
        Ok(())
    }
}

/// The `[[bindings]]` tables; an inline `bindings = [...]` array becomes tables.
fn bindings_mut(document: &mut DocumentMut) -> &mut ArrayOfTables {
    let item = document
        .entry("bindings")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()));
    if !item.is_array_of_tables() {
        *item = match std::mem::take(item).into_array_of_tables() {
            Ok(tables) => Item::ArrayOfTables(tables),
            // toml_edit converts only a non-empty array of inline tables.
            Err(item) if item.as_array().is_some_and(Array::is_empty) => {
                Item::ArrayOfTables(ArrayOfTables::new())
            }
            Err(_) => unreachable!("a validated config holds bindings as an array of tables"),
        };
    }
    match item.as_array_of_tables_mut() {
        Some(tables) => tables,
        None => unreachable!("bindings were just made an array of tables"),
    }
}

fn put_binding(document: &mut DocumentMut, index: Option<usize>, binding: &Binding) {
    let bindings = bindings_mut(document);
    let table = if let Some(index) = index {
        bindings.get_mut(index)
    } else {
        bindings.push(Table::new());
        bindings.get_mut(bindings.len() - 1)
    }
    .expect("binding indexes come from the current config");
    table.insert("hotkey", toml_edit::value(binding.hotkey.trim()));
    table.insert("action", toml_edit::value(action_table(&binding.action)));
}

fn remove_binding(document: &mut DocumentMut, index: usize) {
    let bindings = bindings_mut(document);
    // Comments above the first binding usually describe the whole file. Keep
    // them above the next binding, followed by that binding's own comments.
    if index == 0
        && let Some(header) = bindings
            .get(0)
            .and_then(leading_text)
            .map(str::trim_end)
            .filter(|header| !header.is_empty())
            .map(str::to_owned)
        && let Some(next) = bindings.get_mut(1)
    {
        let prefix = format!(
            "{header}\n\n{}",
            leading_text(next).unwrap_or_default().trim_start()
        );
        next.decor_mut().set_prefix(prefix);
    }
    bindings.remove(index);
}

/// The comments and blank lines above a table's header.
fn leading_text(table: &Table) -> Option<&str> {
    table.decor().prefix().and_then(RawString::as_str)
}

fn action_table(action: &Action) -> InlineTable {
    let (kind, field) = match action {
        Action::MoveToZone { zone } => ("move-to-zone", Some(("zone", zone.clone()))),
        Action::MoveToNextDisplay {} => ("move-to-next-display", None),
        Action::MoveToPreviousDisplay {} => ("move-to-previous-display", None),
        Action::MoveToDisplay { direction } => (
            "move-to-display",
            Some(("direction", direction.to_string())),
        ),
        Action::Center {} => ("center", None),
        Action::Restore {} => ("restore", None),
    };
    let mut table = InlineTable::new();
    table.insert("type", kind.into());
    if let Some((key, value)) = field {
        table.insert(key, value.into());
    }
    table
}

/// The document key of a zone the App knows by its normalized `name`.
fn zone_key(zones: &dyn TableLike, name: &str) -> Option<String> {
    zones
        .iter()
        .map(|(key, _)| key)
        .find(|key| key.trim().eq_ignore_ascii_case(name))
        .map(str::to_owned)
}

fn put_zone(document: &mut DocumentMut, previous: Option<&str>, name: &str, zone: ZoneDefinition) {
    let mut value = InlineTable::new();
    for (key, percent) in [
        ("x", zone.x),
        ("y", zone.y),
        ("width", zone.width),
        ("height", zone.height),
    ] {
        value.insert(key, i64::from(percent).into());
    }
    let item = Item::Value(Value::InlineTable(value));
    let zones = document
        .entry("zones")
        .or_insert(Item::Table(Table::new()))
        .as_table_like_mut()
        .expect("a validated config holds zones as a table");
    match previous.and_then(|previous| zone_key(zones, previous)) {
        // Same zone: keep its key's place and spelling.
        Some(key) if key.trim().eq_ignore_ascii_case(name) => {
            zones.insert(&key, item);
        }
        Some(key) => {
            zones.remove(&key);
            zones.insert(name, item);
            if let Some(previous) = previous {
                rename_zone_references(document, previous, name);
            }
        }
        None => {
            zones.insert(name, item);
        }
    }
}

fn rename_zone_references(document: &mut DocumentMut, previous: &str, name: &str) {
    if !document.contains_key("bindings") {
        return;
    }
    for table in bindings_mut(document).iter_mut() {
        let Some(action) = table.get_mut("action").and_then(Item::as_table_like_mut) else {
            continue;
        };
        if action
            .get("zone")
            .and_then(Item::as_str)
            .is_some_and(|zone| zone.trim().eq_ignore_ascii_case(previous))
        {
            action.insert("zone", toml_edit::value(name));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use window_zones::{Action, Binding, BindingValidationError, ZoneDefinition, starter_config};

    use super::{ConfigDocument, Edit, EditError, SaveError};

    fn temp_dir(name: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "window-zones-settings-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn starter_document(name: &str) -> (PathBuf, ConfigDocument) {
        let directory = temp_dir(name);
        let path = directory.join("config.toml");
        fs::write(&path, starter_config("Ctrl+Super")).unwrap();
        (directory, ConfigDocument::load(path).unwrap())
    }

    fn zone(x: u32, y: u32, width: u32, height: u32) -> ZoneDefinition {
        ZoneDefinition {
            x,
            y,
            width,
            height,
        }
    }

    fn move_to(zone: &str) -> Action {
        Action::MoveToZone {
            zone: zone.to_string(),
        }
    }

    #[test]
    fn edits_keep_comments_and_save_a_config_the_app_loads() {
        let (directory, mut document) = starter_document("edits");
        document
            .apply(Edit::PutZone {
                previous: None,
                name: "Wide-Center".to_string(),
                zone: zone(10, 0, 80, 100),
            })
            .unwrap();
        document
            .apply(Edit::PutBinding {
                index: Some(1),
                binding: Binding {
                    hotkey: "Ctrl+Super+Right".to_string(),
                    action: move_to("wide-center"),
                },
            })
            .unwrap();
        document
            .apply(Edit::PutBinding {
                index: None,
                binding: Binding {
                    hotkey: " Ctrl+Super+W ".to_string(),
                    action: Action::MoveToDisplay {
                        direction: window_zones::Direction::Up,
                    },
                },
            })
            .unwrap();
        document.apply(Edit::RemoveBinding(0)).unwrap();
        document.save().unwrap();

        let path = directory.join("config.toml");
        let saved = fs::read_to_string(&path).unwrap();
        let reloaded = ConfigDocument::load(path).unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert!(saved.starts_with("# Window Zones config. Changes are picked up"));
        assert!(saved.contains("wide-center = { x = 10, y = 0, width = 80, height = 100 }"));
        assert!(saved.contains(
            "hotkey = \"Ctrl+Super+W\"\naction = { type = \"move-to-display\", direction = \"up\" }"
        ));
        let config = reloaded.config();
        assert_eq!(config.bindings.len(), 18);
        assert_eq!(config.bindings[0].hotkey, "ctrl+cmd+right");
        assert_eq!(config.bindings[0].action, move_to("wide-center"));
        assert_eq!(config.bindings[17].hotkey, "ctrl+cmd+w");
        assert_eq!(config.zones["wide-center"], zone(10, 0, 80, 100));
        assert!(!reloaded.is_dirty());
    }

    #[test]
    fn invalid_edits_leave_the_document_unchanged() {
        let (directory, mut document) = starter_document("invalid");
        let before = document.config().clone();
        let duplicate = document.apply(Edit::PutBinding {
            index: None,
            binding: Binding {
                hotkey: "super+ctrl+left".to_string(),
                action: Action::Center {},
            },
        });
        let too_wide = document.apply(Edit::PutZone {
            previous: None,
            name: "edge".to_string(),
            zone: zone(50, 0, 60, 100),
        });
        let built_in = document.apply(Edit::PutZone {
            previous: None,
            name: "Left-Half".to_string(),
            zone: zone(0, 0, 50, 100),
        });
        let unknown_zone = document.apply(Edit::PutBinding {
            index: Some(0),
            binding: Binding {
                hotkey: "Ctrl+Super+Left".to_string(),
                action: move_to("nowhere"),
            },
        });
        fs::remove_dir_all(directory).unwrap();

        assert!(matches!(
            duplicate,
            Err(EditError::Invalid(
                BindingValidationError::DuplicateHotkey { .. }
            ))
        ));
        assert!(matches!(
            too_wide,
            Err(EditError::Invalid(
                BindingValidationError::InvalidZoneDefinition { .. }
            ))
        ));
        assert!(matches!(
            built_in,
            Err(EditError::Invalid(
                BindingValidationError::BuiltInZoneConflict { .. }
            ))
        ));
        assert!(matches!(
            unknown_zone,
            Err(EditError::Invalid(
                BindingValidationError::UnknownZone { .. }
            ))
        ));
        assert_eq!(document.config(), &before);
        assert!(!document.is_dirty());
    }

    #[test]
    fn renaming_a_zone_moves_its_bindings_and_a_used_zone_cannot_be_removed() {
        let directory = temp_dir("rename");
        let path = directory.join("config.toml");
        fs::write(
            &path,
            "[zones]\nWide = { x = 10, y = 0, width = 80, height = 100 }\nother = { x = 0, y = 0, width = 10, height = 10 }\n\n\
             [[bindings]]\nhotkey = \"Alt+W\"\naction = { type = \"move-to-zone\", zone = \"WIDE\" }\n",
        )
        .unwrap();
        let mut document = ConfigDocument::load(path).unwrap();

        let taken = document.apply(Edit::PutZone {
            previous: Some("wide".to_string()),
            name: "Other".to_string(),
            zone: zone(10, 0, 80, 100),
        });
        document
            .apply(Edit::PutZone {
                previous: Some("wide".to_string()),
                name: "centered".to_string(),
                zone: zone(20, 0, 60, 100),
            })
            .unwrap();
        let in_use = document.apply(Edit::RemoveZone("centered".to_string()));
        document
            .apply(Edit::RemoveZone("other".to_string()))
            .unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert!(matches!(
            taken,
            Err(EditError::Invalid(
                BindingValidationError::DuplicateZoneName { .. }
            ))
        ));
        assert!(matches!(
            in_use,
            Err(EditError::ZoneInUse { bindings: 1, .. })
        ));
        let config = document.config();
        assert_eq!(config.bindings[0].action, move_to("centered"));
        assert_eq!(config.zones.keys().collect::<Vec<_>>(), ["centered"]);
    }

    #[test]
    fn adding_a_binding_to_an_empty_inline_bindings_array() {
        let directory = temp_dir("empty-inline");
        let path = directory.join("config.toml");
        fs::write(&path, "bindings = []\n").unwrap();
        let mut document = ConfigDocument::load(path.clone()).unwrap();
        document
            .apply(Edit::PutBinding {
                index: None,
                binding: Binding {
                    hotkey: "Alt+C".to_string(),
                    action: Action::Center {},
                },
            })
            .unwrap();
        document.save().unwrap();
        let reloaded = ConfigDocument::load(path).unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(reloaded.config().bindings.len(), 1);
        assert_eq!(reloaded.config().bindings[0].action, Action::Center {});
    }

    #[test]
    fn deleting_the_first_binding_keeps_the_file_header_and_the_next_comment() {
        let directory = temp_dir("delete-first");
        let path = directory.join("config.toml");
        fs::write(
            &path,
            "# file header\n\n[[bindings]]\nhotkey = \"Alt+A\"\naction = { type = \"center\" }\n\n\
             # restores the window\n[[bindings]]\nhotkey = \"Alt+B\"\naction = { type = \"restore\" }\n",
        )
        .unwrap();
        let mut document = ConfigDocument::load(path.clone()).unwrap();
        document.apply(Edit::RemoveBinding(0)).unwrap();
        document.save().unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(
            saved,
            "# file header\n\n# restores the window\n[[bindings]]\nhotkey = \"Alt+B\"\naction = { type = \"restore\" }\n"
        );
    }

    #[test]
    fn save_creates_a_missing_config_and_refuses_to_overwrite_an_outside_edit() {
        let directory = temp_dir("save");
        let path = directory.join("nested").join("config.toml");
        let mut document = ConfigDocument::load(path.clone()).unwrap();
        document
            .apply(Edit::PutBinding {
                index: None,
                binding: Binding {
                    hotkey: "Alt+C".to_string(),
                    action: Action::Center {},
                },
            })
            .unwrap();
        document.save().unwrap();
        let created = fs::read_to_string(&path).unwrap();

        fs::write(&path, "# edited by hand\n").unwrap();
        document.apply(Edit::RemoveBinding(0)).unwrap();
        let conflict = document.save();
        let kept = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(
            created,
            "[[bindings]]\nhotkey = \"Alt+C\"\naction = { type = \"center\" }\n"
        );
        assert!(matches!(conflict, Err(SaveError::ChangedOnDisk)));
        assert_eq!(kept, "# edited by hand\n");
        assert!(document.is_dirty());
    }
}
