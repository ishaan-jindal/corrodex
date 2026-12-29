//! The settings file: what survives a restart, in a small TOML subset under the platform
//! config directory. One flat map in, one flat map out - no serde, no plugin system.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::history::{FolderHistory, History, events_to_text, parse_events_text};

/// The window's last normal frame, in physical pixels on the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

pub(crate) type KeyOverrides = BTreeMap<String, Vec<String>>;

/// Everything the app remembers between launches. A missing key keeps its default.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Settings {
    pub(crate) show_hidden: bool,
    pub(crate) single_click: bool,
    pub(crate) ui_percent: u32,
    pub(crate) restore_session: bool,
    pub(crate) sort_by: String,
    pub(crate) sort_descending: bool,
    pub(crate) folders_first: bool,
    pub(crate) sidebar_expanded: bool,
    pub(crate) pinned: Vec<PathBuf>,
    pub(crate) history: History,
    pub(crate) last_dir: Option<PathBuf>,
    pub(crate) window: Option<Window>,
    /// Action id to its chords, only for the actions the user changed.
    pub(crate) keys: KeyOverrides,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_hidden: false,
            single_click: false,
            ui_percent: 100,
            restore_session: true,
            sort_by: "name".into(),
            sort_descending: false,
            folders_first: true,
            sidebar_expanded: true,
            pinned: Vec::new(),
            history: History::default(),
            last_dir: None,
            window: None,
            keys: BTreeMap::new(),
        }
    }
}

/// The settings file: the platform config dir, `corrodex/settings.toml`.
pub(crate) fn path() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    #[cfg(target_os = "macos")]
    let base = home.join("Library/Application Support");
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData/Roaming"));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    base.join("corrodex").join("settings.toml")
}

/// Whether settings may be read and written: captures (`--snap`, scripts) and tests must stay
/// deterministic and must never touch the user's file.
pub(crate) fn persistent() -> bool {
    !cfg!(test) && !capturing()
}

fn capturing() -> bool {
    std::env::args().skip(1).any(|arg| {
        matches!(
            arg.as_str(),
            "--snap" | "--tree" | "--script" | "--video" | "--trace" | "--strip"
        )
    })
}

pub(crate) fn load() -> (Settings, Vec<String>) {
    if !persistent() {
        return (Settings::default(), Vec::new());
    }
    load_from(&path())
}

/// Reads `path`: a missing file is just the defaults, and a broken one keeps them too, with a
/// warning the settings dialog shows instead of failing the launch.
pub(crate) fn load_from(path: &Path) -> (Settings, Vec<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => Settings::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (Settings::default(), Vec::new())
        }
        Err(error) => (
            Settings::default(),
            vec![format!("settings.toml couldn't be read: {error}.")],
        ),
    }
}

pub(crate) fn save(settings: &Settings) -> Result<(), String> {
    if !persistent() {
        return Ok(());
    }
    save_to(&path(), settings)
}

/// Writes beside the file and renames over it, so a crash can never leave half a settings file.
pub(crate) fn save_to(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, settings.render()).map_err(|error| error.to_string())?;
    std::fs::rename(&tmp, path).map_err(|error| error.to_string())
}

impl Settings {
    pub(crate) fn parse(text: &str) -> (Settings, Vec<String>) {
        let map = match toml_map(text) {
            Ok(map) => map,
            Err(error) => {
                return (
                    Settings::default(),
                    vec![format!(
                        "settings.toml couldn't be read ({error}), so defaults are in use."
                    )],
                );
            }
        };
        let mut values = Values(map);
        let mut warnings = Vec::new();
        let mut settings = Settings::default();

        settings.show_hidden = values
            .boolean("general.show_hidden", &mut warnings)
            .unwrap_or_default();
        if let Some(click) = values.text("general.click", &mut warnings) {
            match click.as_str() {
                "single" => settings.single_click = true,
                "double" => settings.single_click = false,
                other => warnings.push(format!(
                    "settings.toml: click is \"single\" or \"double\", not \"{other}\"."
                )),
            }
        }
        settings.ui_percent = values
            .integer("general.scale", &mut warnings)
            .map(|percent| percent.clamp(80, 200) as u32)
            .unwrap_or(100);

        if let Some(key) = values.text("sort.by", &mut warnings) {
            match key.as_str() {
                "name" | "modified" | "size" | "created" => settings.sort_by = key,
                other => warnings.push(format!(
                    "settings.toml: by is name, modified, size or created, not \"{other}\"."
                )),
            }
        }
        settings.sort_descending = values
            .boolean("sort.descending", &mut warnings)
            .unwrap_or_default();
        settings.folders_first = values
            .boolean("sort.folders_first", &mut warnings)
            .unwrap_or(true);

        settings.sidebar_expanded = values
            .boolean("sidebar.expanded", &mut warnings)
            .unwrap_or(true);
        settings.pinned = values
            .paths("sidebar.pinned", &mut warnings)
            .unwrap_or_default();
        let has_history = [
            "history.paths",
            "history.counts",
            "history.last_visit",
            "history.events",
        ]
        .iter()
        .any(|key| values.0.contains_key(*key));
        if has_history {
            let paths = values
                .paths("history.paths", &mut warnings)
                .unwrap_or_default();
            let counts = values
                .numbers("history.counts", &mut warnings)
                .unwrap_or_default();
            let last_visit = values
                .numbers("history.last_visit", &mut warnings)
                .unwrap_or_default();
            let events = values
                .strings("history.events", &mut warnings)
                .unwrap_or_default();
            let same_length = paths.len() == counts.len()
                && paths.len() == last_visit.len()
                && paths.len() == events.len();
            if !same_length {
                warnings.push(
                    "settings.toml: history paths, counts, last_visit and events must be the same length."
                        .into(),
                );
            } else {
                let mut folders = Vec::with_capacity(paths.len());
                let mut parsed_all = true;
                for index in 0..paths.len() {
                    let Some(times) = parse_events_text(&events[index]) else {
                        warnings.push(format!(
                            "settings.toml: history.events entry {} should be space-separated numbers.",
                            index + 1
                        ));
                        parsed_all = false;
                        continue;
                    };
                    folders.push(FolderHistory {
                        path: paths[index].clone(),
                        visits: counts[index].clamp(0, u32::MAX as i64) as u32,
                        last_visit: last_visit[index].clamp(0, i64::MAX) as u64,
                        events: times,
                    });
                }
                if parsed_all {
                    settings.history = History { folders };
                }
            }
        } else {
            settings.history = legacy_history(&mut values, &mut warnings);
        }

        settings.restore_session = values
            .boolean("session.restore", &mut warnings)
            .unwrap_or(true);
        settings.last_dir = values.path("session.last_dir", &mut warnings);

        let frame = (
            values.integer("window.x", &mut warnings),
            values.integer("window.y", &mut warnings),
            values.integer("window.width", &mut warnings),
            values.integer("window.height", &mut warnings),
        );
        if let (Some(x), Some(y), Some(width), Some(height)) = frame {
            settings.window = Some(Window {
                x: x as i32,
                y: y as i32,
                width: width.clamp(1, u32::MAX as i64) as u32,
                height: height.clamp(1, u32::MAX as i64) as u32,
            });
        }

        // Every remaining `keys.<action>` is a binding override.
        let ids: Vec<String> = values.0.keys().cloned().collect();
        for id in ids {
            let Some(action) = id.strip_prefix("keys.") else {
                continue;
            };
            if let Some(chords) = values.strings(&id, &mut warnings) {
                settings.keys.insert(action.to_owned(), chords);
            }
        }

        (settings, warnings)
    }

    pub(crate) fn render(&self) -> String {
        let mut out = String::from("[general]\n");
        set(&mut out, "show_hidden", self.show_hidden.to_string());
        set(
            &mut out,
            "click",
            quote(if self.single_click {
                "single"
            } else {
                "double"
            }),
        );
        set(&mut out, "scale", self.ui_percent.to_string());

        out.push_str("\n[sort]\n");
        set(&mut out, "by", quote(&self.sort_by));
        set(&mut out, "descending", self.sort_descending.to_string());
        set(&mut out, "folders_first", self.folders_first.to_string());

        out.push_str("\n[sidebar]\n");
        set(&mut out, "expanded", self.sidebar_expanded.to_string());
        set(&mut out, "pinned", list(&self.pinned));

        out.push_str("\n[history]\n");
        let paths: Vec<PathBuf> = self
            .history
            .folders
            .iter()
            .map(|folder| folder.path.clone())
            .collect();
        let counts: Vec<u32> = self
            .history
            .folders
            .iter()
            .map(|folder| folder.visits)
            .collect();
        let last_visit: Vec<u64> = self
            .history
            .folders
            .iter()
            .map(|folder| folder.last_visit)
            .collect();
        let events: Vec<String> = self
            .history
            .folders
            .iter()
            .map(|folder| events_to_text(&folder.events))
            .collect();
        set(&mut out, "paths", list(&paths));
        set(&mut out, "counts", number_list(&counts));
        set(&mut out, "last_visit", number_list(&last_visit));
        set(&mut out, "events", string_list(&events));

        out.push_str("\n[session]\n");
        set(&mut out, "restore", self.restore_session.to_string());
        if let Some(dir) = &self.last_dir {
            set(&mut out, "last_dir", quote(&dir.to_string_lossy()));
        }

        if let Some(window) = self.window {
            out.push_str("\n[window]\n");
            set(&mut out, "x", window.x.to_string());
            set(&mut out, "y", window.y.to_string());
            set(&mut out, "width", window.width.to_string());
            set(&mut out, "height", window.height.to_string());
        }

        if !self.keys.is_empty() {
            out.push_str("\n[keys]\n");
            for (action, chords) in &self.keys {
                let specs: Vec<String> = chords.iter().map(|chord| quote(chord)).collect();
                set(&mut out, action, format!("[{}]", specs.join(", ")));
            }
        }
        out
    }
}

fn set(out: &mut String, key: &str, value: String) {
    out.push_str(&format!("{key} = {value}\n"));
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(paths: &[PathBuf]) -> String {
    let items: Vec<String> = paths
        .iter()
        .map(|path| quote(&path.to_string_lossy()))
        .collect();
    format!("[{}]", items.join(", "))
}

fn number_list<T: ToString>(values: &[T]) -> String {
    let items: Vec<String> = values.iter().map(ToString::to_string).collect();
    format!("[{}]", items.join(", "))
}

fn string_list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|value| quote(value)).collect();
    format!("[{}]", items.join(", "))
}

fn legacy_history(values: &mut Values, warnings: &mut Vec<String>) -> History {
    let recent = values.paths("sidebar.recent", warnings).unwrap_or_default();
    let frequent = values
        .paths("sidebar.frequent", warnings)
        .unwrap_or_default();
    let counts = values
        .numbers("sidebar.frequent_counts", warnings)
        .unwrap_or_default();
    let visits = if frequent.len() == counts.len() {
        frequent
            .into_iter()
            .zip(counts)
            .map(|(path, count)| (path, count.clamp(0, u32::MAX as i64) as u32))
            .collect()
    } else {
        warnings
            .push("settings.toml: frequent and frequent_counts must be the same length.".into());
        Vec::new()
    };
    crate::history::History::from_legacy(&recent, &visits)
}

// ── The TOML subset ─────────────────────────────────────────────────────────────────────────
// Sections, `key = value` with booleans, integers, strings and string arrays, and `#` comments.
// Anything else is a read error, and the defaults win.

/// One item of a list: strings for paths and chords, numbers for counts.
#[derive(Debug, PartialEq)]
enum Item {
    Str(String),
    Int(i64),
}

#[derive(Debug, PartialEq)]
enum Value {
    Bool(bool),
    Int(i64),
    Str(String),
    List(Vec<Item>),
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Value::Bool(_) => "true or false",
            Value::Int(_) => "a number",
            Value::Str(_) => "a string",
            Value::List(_) => "a list",
        }
    }
}

fn toml_map(text: &str) -> Result<BTreeMap<String, Value>, String> {
    let mut map = BTreeMap::new();
    let mut section = String::new();
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = strip_comment(raw).trim().to_owned();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err(format!("line {number}: unterminated section"));
            };
            section = name.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {number}: expected key = value"));
        };
        let key = key.trim();
        let full = if section.is_empty() {
            key.to_owned()
        } else {
            format!("{section}.{key}")
        };
        map.insert(full, parse_value(value.trim(), number)?);
    }
    Ok(map)
}

fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (index, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..index],
            _ => {}
        }
    }
    line
}

fn parse_value(raw: &str, number: usize) -> Result<Value, String> {
    match raw {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        _ => {}
    }
    if raw.starts_with('"') {
        return parse_string(raw, number).map(Value::Str);
    }
    if raw.starts_with('[') {
        return parse_list(raw, number);
    }
    raw.parse::<i64>()
        .map(Value::Int)
        .map_err(|_| format!("line {number}: can't read {raw}"))
}

fn parse_string(raw: &str, number: usize) -> Result<String, String> {
    let error = || format!("line {number}: unterminated string");
    let inner = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(error)?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => return Err(error()),
        }
    }
    Ok(out)
}

fn parse_list(raw: &str, number: usize) -> Result<Value, String> {
    let error = || format!("line {number}: unterminated list");
    let inner = raw
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(error)?;
    let mut items = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    let push = |item: &str, items: &mut Vec<Item>| -> Result<(), String> {
        let item = item.trim();
        if item.is_empty() {
            return Ok(());
        }
        if item.starts_with('"') {
            items.push(Item::Str(parse_string(item, number)?));
        } else if let Ok(number) = item.parse::<i64>() {
            items.push(Item::Int(number));
        } else {
            return Err(format!("line {number}: lists hold strings or numbers"));
        }
        Ok(())
    };
    for (index, c) in inner.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                push(&inner[start..index], &mut items)?;
                start = index + 1;
            }
            _ => {}
        }
    }
    push(&inner[start..], &mut items)?;
    Ok(Value::List(items))
}

/// The parsed map, with each read key removed: what stays is unknown and ignored, so an older
/// app reading a newer file just skips what it doesn't know.
struct Values(BTreeMap<String, Value>);

impl Values {
    fn take(&mut self, key: &str, want: &str, warnings: &mut Vec<String>) -> Option<Value> {
        let value = self.0.remove(key)?;
        let matches = match (&value, want) {
            (Value::Bool(_), "true or false")
            | (Value::Int(_), "a number")
            | (Value::Str(_), "a string")
            | (Value::List(_), "a list") => true,
            _ => false,
        };
        if !matches {
            warnings.push(format!(
                "settings.toml: {key} should be {want}, not {}.",
                value.kind()
            ));
            return None;
        }
        Some(value)
    }

    fn boolean(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<bool> {
        match self.take(key, "true or false", warnings)? {
            Value::Bool(value) => Some(value),
            _ => unreachable!(),
        }
    }

    fn integer(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<i64> {
        match self.take(key, "a number", warnings)? {
            Value::Int(value) => Some(value),
            _ => unreachable!(),
        }
    }

    fn text(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<String> {
        match self.take(key, "a string", warnings)? {
            Value::Str(value) => Some(value),
            _ => unreachable!(),
        }
    }

    fn list(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<Vec<Item>> {
        match self.take(key, "a list", warnings)? {
            Value::List(value) => Some(value),
            _ => unreachable!(),
        }
    }

    fn strings(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<Vec<String>> {
        let items = self.list(key, warnings)?;
        let mut strings = Vec::new();
        for item in items {
            match item {
                Item::Str(text) => strings.push(text),
                Item::Int(_) => {
                    warnings.push(format!("settings.toml: {key} should be a list of strings."));
                    return None;
                }
            }
        }
        Some(strings)
    }

    fn numbers(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<Vec<i64>> {
        let items = self.list(key, warnings)?;
        let mut numbers = Vec::new();
        for item in items {
            match item {
                Item::Int(number) => numbers.push(number),
                Item::Str(_) => {
                    warnings.push(format!("settings.toml: {key} should be a list of numbers."));
                    return None;
                }
            }
        }
        Some(numbers)
    }

    fn path(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<PathBuf> {
        self.text(key, warnings).map(PathBuf::from)
    }

    fn paths(&mut self, key: &str, warnings: &mut Vec<String>) -> Option<Vec<PathBuf>> {
        self.strings(key, warnings)
            .map(|items| items.into_iter().map(PathBuf::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_survives_a_write_and_a_read() {
        let settings = Settings {
            show_hidden: true,
            single_click: true,
            ui_percent: 120,
            restore_session: false,
            sort_by: "size".into(),
            sort_descending: true,
            folders_first: false,
            sidebar_expanded: false,
            pinned: vec![PathBuf::from("/home/a"), PathBuf::from("/home/b c")],
            history: History {
                folders: vec![
                    FolderHistory {
                        path: PathBuf::from("/home/a"),
                        visits: 3,
                        last_visit: 1_700_000_000,
                        events: vec![1_699_000_000, 1_700_000_000],
                    },
                    FolderHistory {
                        path: PathBuf::from("/home/c"),
                        visits: 1,
                        last_visit: 0,
                        events: Vec::new(),
                    },
                ],
            },
            last_dir: Some(PathBuf::from("/home/a/Dev")),
            window: Some(Window {
                x: -4,
                y: 12,
                width: 900,
                height: 640,
            }),
            keys: BTreeMap::from([("copy".to_owned(), vec!["mod+k".to_owned()])]),
        };
        let (read, warnings) = Settings::parse(&settings.render());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(read, settings);
    }

    #[test]
    fn the_sidebar_expanded_state_round_trips() {
        let settings = Settings {
            sidebar_expanded: false,
            ..Settings::default()
        };
        let (read, warnings) = Settings::parse(&settings.render());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!read.sidebar_expanded);
        assert!(
            Settings::default().sidebar_expanded,
            "the sidebar starts expanded"
        );
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        let (settings, warnings) = load_from(Path::new("/nonexistent/corrodex/settings.toml"));
        assert_eq!(settings, Settings::default());
        assert!(warnings.is_empty());
    }

    #[test]
    fn a_malformed_file_keeps_the_defaults_and_says_so() {
        let (settings, warnings) = Settings::parse("[general]\nshow_hidden = maybe\n");
        assert_eq!(settings, Settings::default());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("couldn't be read"), "{warnings:?}");
    }

    #[test]
    fn one_bad_value_does_not_discard_the_rest() {
        let (settings, warnings) = Settings::parse(
            "[general]\nshow_hidden = true\nscale = \"big\"\n[sort]\nby = \"size\"\n",
        );
        assert!(settings.show_hidden);
        assert_eq!(settings.ui_percent, 100);
        assert_eq!(settings.sort_by, "size");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("general.scale"), "{warnings:?}");
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let (settings, warnings) = Settings::parse(
            "[general]\nshow_hidden = true\nfrom_the_future = 1\n[other]\nx = \"y\"\n",
        );
        assert!(settings.show_hidden);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn legacy_frequent_counts_must_line_up_with_their_paths() {
        let (settings, warnings) =
            Settings::parse("[sidebar]\nfrequent = [\"/a\", \"/b\"]\nfrequent_counts = [3]\n");
        assert!(settings.history.folders.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("same length"), "{warnings:?}");

        let (settings, warnings) =
            Settings::parse("[sidebar]\nfrequent = [\"/a\", \"/b\"]\nfrequent_counts = [3, 1]\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let folders = &settings.history.folders;
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].path, PathBuf::from("/a"));
        assert_eq!(folders[0].visits, 3);
        assert_eq!(folders[1].path, PathBuf::from("/b"));
        assert_eq!(folders[1].visits, 1);
        assert!(folders.iter().all(|folder| folder.last_visit == 0));
        assert!(folders.iter().all(|folder| folder.events.is_empty()));
    }

    #[test]
    fn a_legacy_file_migrates_recent_order_and_ignores_the_old_tab() {
        let (settings, warnings) = Settings::parse(
            "[sidebar]\ntab = \"frequent\"\nrecent = [\"/b\", \"/a\"]\nfrequent = [\"/a\", \"/c\"]\nfrequent_counts = [4, 2]\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let paths: Vec<PathBuf> = settings
            .history
            .folders
            .iter()
            .map(|folder| folder.path.clone())
            .collect();
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/b"),
                PathBuf::from("/a"),
                PathBuf::from("/c")
            ]
        );
        let recent: Vec<PathBuf> = settings
            .history
            .recent()
            .into_iter()
            .map(|folder| folder.path.clone())
            .collect();
        assert_eq!(
            recent,
            [
                PathBuf::from("/b"),
                PathBuf::from("/a"),
                PathBuf::from("/c")
            ]
        );
        assert_eq!(settings.history.get(Path::new("/a")).unwrap().visits, 4);
    }

    #[test]
    fn history_lists_must_all_have_the_same_length() {
        let (settings, warnings) = Settings::parse(
            "[history]\npaths = [\"/a\", \"/b\"]\ncounts = [3]\nlast_visit = [10, 20]\nevents = [\"\", \"\"]\n",
        );
        assert!(settings.history.folders.is_empty());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("same length"), "{warnings:?}");
    }

    #[test]
    fn malformed_event_times_warn_and_keep_the_rest_of_the_settings() {
        let (settings, warnings) = Settings::parse(
            "[history]\npaths = [\"/a\"]\ncounts = [2]\nlast_visit = [10]\nevents = [\"1 nope\"]\n[general]\nshow_hidden = true\n",
        );
        assert!(settings.history.folders.is_empty());
        assert!(settings.show_hidden);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("space-separated"), "{warnings:?}");
    }

    #[test]
    fn unknown_history_keys_are_ignored() {
        let (settings, warnings) = Settings::parse(
            "[history]\npaths = [\"/a\"]\ncounts = [2]\nlast_visit = [10]\nevents = [\"5 6\"]\nfuture = 1\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let folder = &settings.history.folders[0];
        assert_eq!(folder.path, PathBuf::from("/a"));
        assert_eq!(folder.visits, 2);
        assert_eq!(folder.last_visit, 10);
        assert_eq!(folder.events, vec![5, 6]);
    }

    #[test]
    fn a_count_in_a_path_list_is_a_warning() {
        let (_, warnings) = Settings::parse("[sidebar]\npinned = [1, \"/b\"]\n");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("list of strings"), "{warnings:?}");
    }

    #[test]
    fn a_scale_outside_the_ui_range_is_clamped() {
        assert_eq!(
            Settings::parse("[general]\nscale = 500\n").0.ui_percent,
            200
        );
        assert_eq!(Settings::parse("[general]\nscale = 10\n").0.ui_percent, 80);
    }

    #[test]
    fn quoted_paths_round_trip() {
        let settings = Settings {
            pinned: vec![PathBuf::from(r#"/a/"quoted"/back\slash"#)],
            ..Settings::default()
        };
        let (read, _) = Settings::parse(&settings.render());
        assert_eq!(read.pinned, settings.pinned);
    }

    #[test]
    fn comments_after_values_are_stripped() {
        let (settings, warnings) =
            Settings::parse("[general]\nshow_hidden = true # the dotfiles\n# a whole comment\n");
        assert!(settings.show_hidden);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn saving_creates_the_folder_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("corrodex-settings-{}", std::process::id()));
        let path = dir.join("nested/settings.toml");
        save_to(&path, &Settings::default()).unwrap();
        let (read, warnings) = load_from(&path);
        assert_eq!(read, Settings::default());
        assert!(warnings.is_empty());
        assert!(!path.with_extension("toml.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
