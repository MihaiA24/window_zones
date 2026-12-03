//! The user's config file as an editable TOML document.
//!
//! An edit rewrites only the entries it touches, so comments and layout
//! elsewhere survive. Each edit must pass the App's own config validation
//! before it is kept, so the document always parses as a valid config. The
//! running App can still refuse it later, when it cannot register a hotkey.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{
    Array, ArrayOfTables, Decor, DocumentMut, InlineTable, Item, RawString, Table, TableLike, Value,
};
use window_zones::{
    Action, AppConfig, Binding, BindingValidationError, ConfigError, ZoneDefinition, parse_config,
    read_config_file, replace_config_file,
};

pub(crate) struct ConfigDocument {
    path: PathBuf,
    target: PathBuf,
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
        let target = config_target(&path).map_err(LoadError::Read)?;
        let on_disk = read_config_file(&target).map_err(LoadError::Read)?;
        let text = on_disk.as_deref().unwrap_or_default();
        let config = parse_config(text).map_err(LoadError::Invalid)?;
        let document = text.parse::<DocumentMut>().map_err(LoadError::Toml)?;
        Ok(Self {
            path,
            target,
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
            Edit::PutBinding { index, binding } => {
                let action_changed =
                    index.is_none_or(|index| self.config.bindings[index].action != binding.action);
                put_binding(&mut document, index, &binding, action_changed);
            }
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
                // Bindings change only when one uses the zone, so an inline
                // `bindings` array otherwise stays as written.
                if let Some(previous) = previous
                    && previous != name
                    && self.bindings_using_zone(&previous) > 0
                {
                    rename_zone_references(&mut document, &previous, &name);
                }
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
        move_bindings_key_comments(&mut document);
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
        // Check the requested path, but write to the target we checked.
        if config_target(&self.path)? != self.target
            || read_config_file(&self.target)? != self.on_disk
        {
            return Err(SaveError::ChangedOnDisk);
        }
        let text = self.document.to_string();
        if let Some(parent) = self
            .target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        replace_config_file(&self.target, text.as_bytes())?;
        self.on_disk = Some(text);
        self.dirty = false;
        Ok(())
    }
}

/// Resolves links even for a missing config, which the editor can create.
fn config_target(path: &Path) -> io::Result<PathBuf> {
    match path.canonicalize() {
        Ok(target) => Ok(target),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Ok(link) = fs::read_link(path) {
                return config_target(&path.with_file_name(link));
            }
            let name = path.file_name().ok_or(error)?;
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            Ok(config_target(parent)?.join(name))
        }
        Err(error) => Err(error),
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
        // `toml_edit` prints the key's decor inside every header unless its prefix
        // holds comments, so indentation and the space before `=` would read
        // `[[ bindings ]]`.
        if let Some(mut key) = document.key_mut("bindings") {
            let decor = key.leaf_decor_mut();
            if let Some(prefix) = decor.prefix().and_then(RawString::as_str) {
                let comments = prefix.trim_end_matches([' ', '\t']).to_owned();
                decor.set_prefix(comments);
            }
            decor.set_suffix("");
        }
    }
    match document
        .get_mut("bindings")
        .and_then(Item::as_array_of_tables_mut)
    {
        Some(tables) => tables,
        None => unreachable!("bindings were just made an array of tables"),
    }
}

/// Comments above an inline `bindings = [...]` stay on its key, and `toml_edit`
/// prints a key's comments above every `[[bindings]]` table. Moves them above
/// the first table once there is one.
fn move_bindings_key_comments(document: &mut DocumentMut) {
    if let Some((mut key, Item::ArrayOfTables(tables))) = document.get_key_value_mut("bindings")
        && let Some(first) = tables.get_mut(0)
        && let Some(comments) = key_comments(key.leaf_decor())
    {
        let prefix = format!("{comments}{}", leading_text(first).unwrap_or_default());
        first.decor_mut().set_prefix(prefix);
        key.leaf_decor_mut().set_prefix("");
    }
}

/// The comments above a key. A `[[bindings]]` header is one line, so a line
/// break in its key's prefix means comments.
fn key_comments(decor: &Decor) -> Option<&str> {
    decor
        .prefix()
        .and_then(RawString::as_str)
        .filter(|prefix| prefix.contains('\n'))
}

fn put_binding(
    document: &mut DocumentMut,
    index: Option<usize>,
    binding: &Binding,
    action_changed: bool,
) {
    let bindings = bindings_mut(document);
    let table = if let Some(index) = index {
        bindings.get_mut(index)
    } else {
        bindings.push(Table::new());
        bindings.get_mut(bindings.len() - 1)
    }
    .expect("binding indexes come from the current config");
    let hotkey = binding.hotkey.trim();
    if let Some(current) = table.get_mut("hotkey").and_then(Item::as_value_mut) {
        if current.as_str() != Some(hotkey) {
            let mut replacement = Value::from(hotkey);
            *replacement.decor_mut() = std::mem::take(current.decor_mut());
            *current = replacement;
        }
    } else {
        table.insert("hotkey", toml_edit::value(hotkey));
    }
    if action_changed {
        table.insert("action", toml_edit::value(action_table(&binding.action)));
    }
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
    let removed = bindings.remove(index);
    // No table is left to carry the comments: keep them above `bindings = []`.
    if bindings.is_empty()
        && let Some((mut key, item)) = document.get_key_value_mut("bindings")
    {
        let comments = format!(
            "{}{}",
            key_comments(key.leaf_decor()).unwrap_or_default(),
            leading_text(&removed).unwrap_or_default()
        );
        if !comments.trim().is_empty() {
            let decor = key.leaf_decor_mut();
            decor.clear();
            decor.set_prefix(comments);
            *item = Item::Value(Value::Array(Array::new()));
        }
    }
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
        }
        None => {
            zones.insert(name, item);
        }
    }
}

fn rename_zone_references(document: &mut DocumentMut, previous: &str, name: &str) {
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
        for text in ["bindings = []\n", "  bindings = []\n"] {
            let directory = temp_dir("empty-inline");
            let path = directory.join("config.toml");
            fs::write(&path, text).unwrap();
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
            let saved = fs::read_to_string(&path).unwrap();
            let reloaded = ConfigDocument::load(path).unwrap();
            fs::remove_dir_all(directory).unwrap();

            assert_eq!(
                saved, "[[bindings]]\nhotkey = \"Alt+C\"\naction = { type = \"center\" }\n",
                "from {text:?}"
            );
            assert_eq!(reloaded.config().bindings[0].action, Action::Center {});
        }
    }

    #[test]
    fn an_inline_bindings_array_keeps_its_comment_once_above_the_tables() {
        let alt_a = "[[bindings]]\nhotkey = \"Alt+A\"\naction = { type = \"center\" }\n\n";
        for (text, first) in [
            ("# my bindings\nbindings = []\n", ""),
            (
                "# my bindings\nbindings = [{ hotkey = \"Alt+A\", action = { type = \"center\" } }]\n",
                alt_a,
            ),
        ] {
            let directory = temp_dir("inline-comment");
            let path = directory.join("config.toml");
            fs::write(&path, text).unwrap();
            let mut document = ConfigDocument::load(path.clone()).unwrap();
            for hotkey in ["Alt+B", "Alt+C"] {
                document
                    .apply(Edit::PutBinding {
                        index: None,
                        binding: Binding {
                            hotkey: hotkey.to_string(),
                            action: Action::Restore {},
                        },
                    })
                    .unwrap();
            }
            document.save().unwrap();
            let saved = fs::read_to_string(&path).unwrap();
            fs::remove_dir_all(directory).unwrap();

            assert_eq!(
                saved,
                format!(
                    "# my bindings\n{first}[[bindings]]\nhotkey = \"Alt+B\"\naction = {{ type = \"restore\" }}\n\n\
                     [[bindings]]\nhotkey = \"Alt+C\"\naction = {{ type = \"restore\" }}\n"
                ),
                "from {text:?}"
            );
        }
    }

    #[test]
    fn renaming_a_zone_no_binding_uses_leaves_the_bindings_as_written() {
        let directory = temp_dir("rename-unused");
        let path = directory.join("config.toml");
        fs::write(
            &path,
            "# none yet\nbindings = []\n\n[zones]\nwide = { x = 0, y = 0, width = 50, height = 100 }\n",
        )
        .unwrap();
        let mut document = ConfigDocument::load(path.clone()).unwrap();
        document
            .apply(Edit::PutZone {
                previous: Some("wide".to_string()),
                name: "wider".to_string(),
                zone: zone(0, 0, 60, 100),
            })
            .unwrap();
        document.save().unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(
            saved,
            "# none yet\nbindings = []\n\n[zones]\nwider = { x = 0, y = 0, width = 60, height = 100 }\n"
        );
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
    fn deleting_the_last_binding_keeps_the_comments_above_it() {
        for (text, expected) in [
            (
                "# my bindings\nbindings = [{ hotkey = \"Alt+A\", action = { type = \"center\" } }]\n",
                "# my bindings\nbindings = []\n",
            ),
            (
                "# file header\n\n[[bindings]]\nhotkey = \"Alt+A\"\naction = { type = \"center\" }\n",
                "# file header\n\nbindings = []\n",
            ),
        ] {
            let directory = temp_dir("delete-last");
            let path = directory.join("config.toml");
            fs::write(&path, text).unwrap();
            let mut document = ConfigDocument::load(path.clone()).unwrap();
            document.apply(Edit::RemoveBinding(0)).unwrap();
            document.save().unwrap();
            let saved = fs::read_to_string(&path).unwrap();
            fs::remove_dir_all(directory).unwrap();

            assert_eq!(saved, expected, "from {text:?}");
        }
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

    #[test]
    fn hotkey_edit_preserves_the_action_subtable_and_comments() {
        let directory = temp_dir("hotkey-only");
        let path = directory.join("config.toml");
        let original = "\
[[bindings]]
hotkey = 'Alt+A' # hotkey comment

# action comment
[bindings.action]
type = 'center' # type comment
";
        fs::write(&path, original).unwrap();
        let mut document = ConfigDocument::load(path.clone()).unwrap();
        document
            .apply(Edit::PutBinding {
                index: Some(0),
                binding: Binding {
                    hotkey: "Alt+B".into(),
                    action: Action::Center {},
                },
            })
            .unwrap();
        document.save().unwrap();
        let saved = fs::read_to_string(path).unwrap();
        fs::remove_dir_all(directory).unwrap();

        assert_eq!(saved, original.replace("'Alt+A'", "\"Alt+B\""));
    }

    #[cfg(unix)]
    #[test]
    fn save_refuses_retargeted_links_even_with_identical_or_missing_contents() {
        use std::os::unix::fs::symlink;

        for contents in [Some("# identical config\n"), None] {
            let directory = temp_dir("retarget");
            let first = directory.join("first.toml");
            let second = directory.join("second.toml");
            let link = directory.join("link.toml");
            if let Some(contents) = contents {
                fs::write(&first, contents).unwrap();
                fs::write(&second, contents).unwrap();
            }
            symlink("first.toml", &link).unwrap();
            let edit = Edit::PutBinding {
                index: None,
                binding: Binding {
                    hotkey: "Alt+C".into(),
                    action: Action::Center {},
                },
            };
            let mut document = ConfigDocument::load(link.clone()).unwrap();
            document.apply(edit.clone()).unwrap();
            fs::remove_file(&link).unwrap();
            symlink("second.toml", &link).unwrap();

            assert!(matches!(document.save(), Err(SaveError::ChangedOnDisk)));
            assert!(document.is_dirty());
            assert_eq!(fs::read_to_string(&first).ok().as_deref(), contents);
            assert_eq!(fs::read_to_string(&second).ok().as_deref(), contents);

            let mut reloaded = ConfigDocument::load(link.clone()).unwrap();
            reloaded.apply(edit).unwrap();
            reloaded.save().unwrap();
            assert!(fs::read_to_string(second).unwrap().contains("Alt+C"));
            assert_eq!(fs::read_link(link).unwrap(), PathBuf::from("second.toml"));
            fs::remove_dir_all(directory).unwrap();
        }
    }
}
