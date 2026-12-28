//! The command table: every action the app can run, its default chords, the user's overrides,
//! and the chord matching that dispatches a key event to one of them. Rune's [`Chord`] owns the
//! chord syntax (`mod+shift+t`, `mod` being Cmd on macOS and Ctrl elsewhere), so the settings
//! file stores exactly what the keycap labels read back.

use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent, KeyPlatform, Tx};

use crate::settings::KeyOverrides;

/// One command. The order is the settings list's, and the tie-break when two actions end up on
/// the same chord: the first one in the table wins, and both rows say they share it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    MoveDown,
    MoveUp,
    ExtendDown,
    ExtendUp,
    PageDown,
    PageUp,
    ExtendPageDown,
    ExtendPageUp,
    First,
    Last,
    SelectAll,
    Open,
    Parent,
    Back,
    Forward,
    NewFolder,
    Rename,
    Delete,
    Copy,
    Cut,
    Paste,
    CopyPath,
    Pin,
    ToggleHidden,
    ToggleSidebar,
    Refresh,
    Search,
    CycleSort,
    FlipSort,
    FoldersFirst,
    Address,
    Settings,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionGroup {
    Navigation,
    Selection,
    Search,
    Files,
    View,
    App,
}

impl ActionGroup {
    pub(crate) const ALL: &'static [ActionGroup] = &[
        ActionGroup::Navigation,
        ActionGroup::Selection,
        ActionGroup::Search,
        ActionGroup::Files,
        ActionGroup::View,
        ActionGroup::App,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            ActionGroup::Navigation => "Navigation",
            ActionGroup::Selection => "Selection",
            ActionGroup::Search => "Search",
            ActionGroup::Files => "File operations",
            ActionGroup::View => "View",
            ActionGroup::App => "Application",
        }
    }
}

impl Action {
    pub(crate) const ALL: &'static [Action] = &[
        Action::MoveDown,
        Action::MoveUp,
        Action::ExtendDown,
        Action::ExtendUp,
        Action::PageDown,
        Action::PageUp,
        Action::ExtendPageDown,
        Action::ExtendPageUp,
        Action::First,
        Action::Last,
        Action::SelectAll,
        Action::Open,
        Action::Parent,
        Action::Back,
        Action::Forward,
        Action::NewFolder,
        Action::Rename,
        Action::Delete,
        Action::Copy,
        Action::Cut,
        Action::Paste,
        Action::CopyPath,
        Action::Pin,
        Action::ToggleHidden,
        Action::ToggleSidebar,
        Action::Refresh,
        Action::Search,
        Action::CycleSort,
        Action::FlipSort,
        Action::FoldersFirst,
        Action::Address,
        Action::Settings,
        Action::Help,
    ];

    pub(crate) fn group(self) -> ActionGroup {
        match self {
            Action::MoveDown
            | Action::MoveUp
            | Action::PageDown
            | Action::PageUp
            | Action::First
            | Action::Last
            | Action::Open
            | Action::Parent
            | Action::Back
            | Action::Forward
            | Action::Address => ActionGroup::Navigation,
            Action::ExtendDown
            | Action::ExtendUp
            | Action::ExtendPageDown
            | Action::ExtendPageUp
            | Action::SelectAll => ActionGroup::Selection,
            Action::Search => ActionGroup::Search,
            Action::NewFolder
            | Action::Rename
            | Action::Delete
            | Action::Copy
            | Action::Cut
            | Action::Paste
            | Action::CopyPath
            | Action::Pin => ActionGroup::Files,
            Action::ToggleHidden
            | Action::ToggleSidebar
            | Action::Refresh
            | Action::CycleSort
            | Action::FlipSort
            | Action::FoldersFirst => ActionGroup::View,
            Action::Settings | Action::Help => ActionGroup::App,
        }
    }

    /// The settings file's name for the action.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Action::MoveDown => "move_down",
            Action::MoveUp => "move_up",
            Action::ExtendDown => "extend_down",
            Action::ExtendUp => "extend_up",
            Action::PageDown => "page_down",
            Action::PageUp => "page_up",
            Action::ExtendPageDown => "extend_page_down",
            Action::ExtendPageUp => "extend_page_up",
            Action::First => "first",
            Action::Last => "last",
            Action::SelectAll => "select_all",
            Action::Open => "open",
            Action::Parent => "parent",
            Action::Back => "back",
            Action::Forward => "forward",
            Action::NewFolder => "new_folder",
            Action::Rename => "rename",
            Action::Delete => "delete",
            Action::Copy => "copy",
            Action::Cut => "cut",
            Action::Paste => "paste",
            Action::CopyPath => "copy_path",
            Action::Pin => "pin",
            Action::ToggleHidden => "toggle_hidden",
            Action::ToggleSidebar => "toggle_sidebar",
            Action::Refresh => "refresh",
            Action::Search => "search",
            Action::CycleSort => "cycle_sort",
            Action::FlipSort => "flip_sort",
            Action::FoldersFirst => "folders_first",
            Action::Address => "address",
            Action::Settings => "settings",
            Action::Help => "help",
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|action| action.id() == id)
    }

    /// The row's name in the keybinding editor.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Action::MoveDown => "Move down",
            Action::MoveUp => "Move up",
            Action::ExtendDown => "Extend selection down",
            Action::ExtendUp => "Extend selection up",
            Action::PageDown => "Move down a page",
            Action::PageUp => "Move up a page",
            Action::ExtendPageDown => "Extend selection down a page",
            Action::ExtendPageUp => "Extend selection up a page",
            Action::First => "Go to first item",
            Action::Last => "Go to last item",
            Action::SelectAll => "Select all",
            Action::Open => "Open",
            Action::Parent => "Go up",
            Action::Back => "Go back",
            Action::Forward => "Go forward",
            Action::NewFolder => "New folder",
            Action::Rename => "Rename",
            Action::Delete => "Delete",
            Action::Copy => "Copy",
            Action::Cut => "Cut",
            Action::Paste => "Paste",
            Action::CopyPath => "Copy path",
            Action::Pin => "Pin folder",
            Action::ToggleHidden => "Show hidden files",
            Action::ToggleSidebar => "Toggle sidebar",
            Action::Refresh => "Refresh",
            Action::Search => "Filter folder",
            Action::CycleSort => "Next sort",
            Action::FlipSort => "Flip sort",
            Action::FoldersFirst => "Folders first",
            Action::Address => "Go to address",
            Action::Settings => "Settings",
            Action::Help => "Keyboard shortcuts",
        }
    }

    /// The chords the app ships with. Pin has none: it is a menu and sidebar action.
    pub(crate) fn defaults(self) -> &'static [&'static str] {
        match self {
            Action::MoveDown => &["down"],
            Action::MoveUp => &["up"],
            Action::ExtendDown => &["shift+down"],
            Action::ExtendUp => &["shift+up"],
            Action::PageDown => &["pagedown"],
            Action::PageUp => &["pageup"],
            Action::ExtendPageDown => &["shift+pagedown"],
            Action::ExtendPageUp => &["shift+pageup"],
            Action::First => &["home"],
            Action::Last => &["end"],
            Action::SelectAll => &["mod+a"],
            Action::Open => &["enter"],
            Action::Parent => &["backspace", "alt+up"],
            Action::Back => &["alt+left"],
            Action::Forward => &["alt+right"],
            Action::NewFolder => &["mod+shift+n"],
            Action::Rename => &["f2"],
            Action::Delete => &["delete"],
            Action::Copy => &["mod+c"],
            Action::Cut => &["mod+x"],
            Action::Paste => &["mod+v"],
            Action::CopyPath => &["mod+shift+c"],
            Action::Pin => &[],
            Action::ToggleHidden => &["mod+h"],
            Action::ToggleSidebar => &["alt+b"],
            Action::Refresh => &["mod+r"],
            Action::Search => &["mod+f", "/"],
            Action::CycleSort => &["mod+s"],
            Action::FlipSort => &["mod+shift+s"],
            Action::FoldersFirst => &["mod+g"],
            Action::Address => &["mod+l"],
            Action::Settings => &["mod+comma"],
            Action::Help => &["?"],
        }
    }
}

/// The live key map: one binding list per action, plus the overrides the user made, in the
/// order they made them. Only the overrides reach the settings file.
pub(crate) struct Keymap {
    bindings: Vec<(Action, Vec<Chord>)>,
    overrides: Vec<(Action, Vec<Chord>)>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap::from_overrides(Vec::new())
    }
}

impl Keymap {
    pub(crate) fn from_overrides(overrides: Vec<(Action, Vec<Chord>)>) -> Self {
        let bindings = Action::ALL
            .iter()
            .map(|&action| {
                let chords = overrides
                    .iter()
                    .find(|(changed, _)| *changed == action)
                    .map(|(_, chords)| chords.clone())
                    .unwrap_or_else(|| defaults(action));
                (action, chords)
            })
            .collect();
        Keymap {
            bindings,
            overrides,
        }
    }

    /// Reads the settings file's `[keys]` map: unknown actions and unreadable chords become
    /// warnings, and a fully unreadable entry keeps the default chords.
    pub(crate) fn from_map(map: &KeyOverrides) -> (Keymap, Vec<String>) {
        let mut warnings = Vec::new();
        let mut overrides = Vec::new();
        for (id, specs) in map {
            let Some(action) = Action::from_id(id) else {
                warnings.push(format!("settings.toml: {id} is not an action."));
                continue;
            };
            let mut chords = Vec::new();
            for spec in specs {
                match spec.parse::<Chord>() {
                    Ok(chord) => chords.push(chord),
                    Err(_) => {
                        warnings.push(format!("settings.toml: {spec} is not a shortcut for {id}."))
                    }
                }
            }
            if chords.is_empty() && !specs.is_empty() {
                continue;
            }
            overrides.push((action, chords));
        }
        (Keymap::from_overrides(overrides), warnings)
    }

    pub(crate) fn chords(&self, action: Action) -> &[Chord] {
        self.bindings
            .iter()
            .find(|(bound, _)| *bound == action)
            .map(|(_, chords)| chords.as_slice())
            .unwrap_or_default()
    }

    /// The first chord's label, as the menus show it; empty when the action is unbound.
    pub(crate) fn label(&self, action: Action) -> String {
        self.chords(action)
            .first()
            .map(|chord| chord.label())
            .unwrap_or_default()
    }

    pub(crate) fn is_modified(&self, action: Action) -> bool {
        self.overrides.iter().any(|(changed, _)| *changed == action)
    }

    /// The other actions that answer to one of this action's chords.
    pub(crate) fn conflicts(&self, action: Action) -> Vec<Action> {
        let platform = KeyPlatform::current();
        let mine = self.chords(action);
        self.bindings
            .iter()
            .filter(|(other, chords)| {
                *other != action
                    && chords
                        .iter()
                        .any(|theirs| mine.iter().any(|ours| ours.same_keys(theirs, platform)))
            })
            .map(|(other, _)| *other)
            .collect()
    }

    pub(crate) fn set(&mut self, action: Action, chords: Vec<Chord>) {
        self.overrides.retain(|(changed, _)| *changed != action);
        self.overrides.push((action, chords));
        self.rebuild();
    }

    /// Leaves the action bound to nothing, as an emptied entry does.
    pub(crate) fn unbind(&mut self, action: Action) {
        self.set(action, Vec::new());
    }

    pub(crate) fn reset(&mut self, action: Action) {
        self.overrides.retain(|(changed, _)| *changed != action);
        self.rebuild();
    }

    pub(crate) fn reset_all(&mut self) {
        self.overrides.clear();
        self.rebuild();
    }

    /// The overrides as the settings file's `[keys]` map, canonical chords.
    pub(crate) fn to_map(&self) -> KeyOverrides {
        self.overrides
            .iter()
            .map(|(action, chords)| {
                let specs = chords.iter().map(Chord::to_string).collect();
                (action.id().to_owned(), specs)
            })
            .collect()
    }

    pub(crate) fn matches_settings_keys(&self, keys: &KeyOverrides) -> bool {
        self.overrides.len() == keys.len()
            && self.overrides.iter().all(|(action, chords)| {
                keys.get(action.id()).is_some_and(|specs| {
                    specs.len() == chords.len()
                        && specs
                            .iter()
                            .zip(chords)
                            .all(|(spec, chord)| chord.to_string() == *spec)
                })
            })
    }

    pub(crate) fn action_for(&self, ev: &KeyEvent, tx: &Tx) -> Option<Action> {
        self.bindings
            .iter()
            .find(|(_, chords)| chords.iter().any(|chord| chord.matches_tx(ev, tx)))
            .map(|(action, _)| *action)
    }

    fn rebuild(&mut self) {
        *self = Keymap::from_overrides(self.overrides.clone());
    }
}

fn defaults(action: Action) -> Vec<Chord> {
    action
        .defaults()
        .iter()
        .map(|spec| Chord::parse(spec).expect("default chords parse"))
        .collect()
}

/// The chord a key event names, for capture in the keybinding editor: modifiers as the
/// platform reports them, the primary one folded so the file always reads `mod+...` on the
/// platform's own shortcut key.
pub(crate) fn chord_of(ev: &KeyEvent) -> Result<Chord, String> {
    let key = match &ev.key {
        Key::Text(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => ChordKey::Char(c),
                _ => return Err("That input isn't a single key.".into()),
            }
        }
        Key::Command(c) => ChordKey::Char(*c),
        Key::Enter => ChordKey::Enter,
        Key::Tab => ChordKey::Tab,
        Key::Escape => ChordKey::Escape,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Insert => ChordKey::Insert,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        Key::Left => ChordKey::Left,
        Key::Right => ChordKey::Right,
        Key::Up => ChordKey::Up,
        Key::Down => ChordKey::Down,
        Key::Function(n) => ChordKey::Function(*n),
        Key::ContextMenu => ChordKey::ContextMenu,
        Key::PrintScreen => ChordKey::PrintScreen,
        Key::ScrollLock => ChordKey::ScrollLock,
        Key::Pause => ChordKey::Pause,
        Key::Modifier { .. } => {
            return Err("A modifier alone isn't a shortcut. Add another key.".into());
        }
        _ => return Err("That key can't be a shortcut.".into()),
    };
    let mut chord = Chord::new(key);
    if ev.mods.cmd {
        chord = chord.with(ChordMod::Primary);
    }
    if ev.mods.ctrl {
        // Off macOS Ctrl is the primary modifier; on it they are two different keys.
        chord = chord.with(if cfg!(target_os = "macos") {
            ChordMod::Ctrl
        } else {
            ChordMod::Primary
        });
    }
    if ev.mods.alt {
        chord = chord.with(ChordMod::Alt);
    }
    if ev.mods.shift {
        chord = chord.with(ChordMod::Shift);
    }
    if ev.mods.logo && !ev.mods.cmd {
        chord = chord.with(ChordMod::Super);
    }
    Ok(chord)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn chord(spec: &str) -> Chord {
        Chord::parse(spec).unwrap()
    }

    fn event(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn the_defaults_cover_the_shipped_shortcuts() {
        let map = Keymap::default();
        assert_eq!(map.chords(Action::Copy), [chord("mod+c")]);
        assert_eq!(map.chords(Action::Search), [chord("mod+f"), chord("/")]);
        assert!(map.chords(Action::Pin).is_empty());
        assert!(!map.is_modified(Action::Copy));
    }

    #[test]
    fn the_sidebar_toggle_is_bound_to_alt_b() {
        let map = Keymap::default();
        assert_eq!(map.chords(Action::ToggleSidebar), [chord("alt+b")]);
    }

    #[test]
    fn every_default_chord_parses_back_from_its_own_text() {
        for action in Action::ALL {
            for spec in action.defaults() {
                assert_eq!(chord(spec).to_string(), *spec, "{}", action.id());
            }
        }
    }

    #[test]
    fn an_override_replaces_every_default_chord() {
        let mut map = Keymap::default();
        map.set(Action::Search, vec![chord("mod+k")]);
        assert_eq!(map.chords(Action::Search), [chord("mod+k")]);
        assert!(map.is_modified(Action::Search));
    }

    #[test]
    fn an_unbind_leaves_no_chords_and_keeps_the_override() {
        let mut map = Keymap::default();
        map.unbind(Action::Copy);
        assert!(map.chords(Action::Copy).is_empty());
        assert!(map.is_modified(Action::Copy));
    }

    #[test]
    fn a_reset_restores_the_defaults() {
        let mut map = Keymap::default();
        map.set(Action::Copy, vec![chord("mod+k")]);
        map.reset(Action::Copy);
        assert_eq!(map.chords(Action::Copy), [chord("mod+c")]);
        assert!(!map.is_modified(Action::Copy));
    }

    #[test]
    fn a_shared_chord_is_a_conflict_named_on_both_rows() {
        let mut map = Keymap::default();
        map.set(Action::Pin, vec![chord("mod+shift+c")]);
        assert_eq!(map.conflicts(Action::Pin), [Action::CopyPath]);
        assert_eq!(map.conflicts(Action::CopyPath), [Action::Pin]);
    }

    #[test]
    fn overrides_round_trip_through_the_file_map() {
        let mut map = Keymap::default();
        map.set(Action::Copy, vec![chord("mod+k")]);
        map.unbind(Action::Paste);
        let (read, warnings) = Keymap::from_map(&map.to_map());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(read.chords(Action::Copy), [chord("mod+k")]);
        assert!(read.chords(Action::Paste).is_empty());
    }

    #[test]
    fn an_unknown_action_or_chord_in_the_file_is_a_warning() {
        let map = KeyOverrides::from([
            ("nonsense".to_owned(), vec!["mod+k".to_owned()]),
            ("copy".to_owned(), vec!["not a chord".to_owned()]),
        ]);
        let (keymap, warnings) = Keymap::from_map(&map);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        // The unreadable entry keeps its defaults.
        assert_eq!(keymap.chords(Action::Copy), [chord("mod+c")]);
    }

    #[test]
    fn capture_reads_a_key_event_as_a_chord() {
        let ev = event(
            Key::Command('c'),
            Mods {
                cmd: true,
                ctrl: true,
                shift: true,
                ..Mods::default()
            },
        );
        let chord = chord_of(&ev).unwrap();
        // The captured chord matches the event on this platform, whichever keys it names.
        assert!(chord.matches_on(&ev, KeyPlatform::current()));
        assert!(!chord.to_string().contains("ctrl+mod"), "{chord}");
    }

    #[test]
    fn capture_refuses_a_modifier_alone() {
        let ev = event(
            Key::Modifier {
                modifier: rune::Modifier::ShiftLeft,
                pressed: true,
            },
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
        assert!(chord_of(&ev).is_err());
    }

    #[test]
    fn a_plain_slash_is_a_capturable_chord() {
        let ev = event(Key::Text("/".into()), Mods::default());
        assert_eq!(chord_of(&ev).unwrap(), chord("/"));
    }

    #[test]
    fn question_mark_is_the_help_chord_and_matches_a_shifted_question_mark() {
        let map = Keymap::default();
        assert_eq!(map.chords(Action::Help), [chord("?")]);
        let ev = event(
            Key::Text("?".into()),
            Mods {
                shift: true,
                ..Mods::default()
            },
        );
        assert!(map.chords(Action::Help)[0].matches(&ev));
    }
}
