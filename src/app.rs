//! Application state and the frame lifecycle: the open folder, its listing, and the workers
//! that scan it and count folder sizes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use rune::{Chord, Latest, Mods, TextEdit, Tx, Waker};

use crate::actions::OpenFailure;
use crate::files::{
    self, AddressCandidate, AddressCompletion, DirStats, Entry, LinkKind, Listing, OpDone, SortSize,
};
use crate::keymap::{Action, Keymap};
use crate::settings::{self, Settings};

/// How many folders are counted at once: one slow walk can't starve the others.
const STATS_SLOTS: usize = 2;
const SAVED_VISITS: usize = 25;

/// The app's own copy/cut clipboard; the OS clipboard holds text, not files.
#[derive(Clone)]
pub(crate) struct Clip {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) cut: bool,
}

/// The selected rows: a path set, the anchor a Shift range extends from, and the lead row
/// that one-item actions (open, rename) use.
#[derive(Default)]
pub(crate) struct Selection {
    paths: Vec<PathBuf>,
    anchor: Option<PathBuf>,
    lead: Option<PathBuf>,
}

impl Selection {
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.paths.len()
    }

    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.paths.iter().any(|selected| selected == path)
    }

    /// The primary path: the last one pressed, while it is still selected.
    pub(crate) fn lead(&self) -> Option<&Path> {
        self.lead.as_deref()
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Selects one path, dropping the rest: a plain press starts a new range.
    pub(crate) fn select(&mut self, path: PathBuf) {
        self.replace(vec![path]);
    }

    /// Adds or removes one path: a toggling press starts a new range there.
    pub(crate) fn toggle(&mut self, path: &Path) {
        match self.paths.iter().position(|selected| selected == path) {
            Some(index) => {
                self.paths.remove(index);
            }
            None => self.paths.push(path.to_path_buf()),
        }
        self.anchor = Some(path.to_path_buf());
        self.lead = if self.contains(path) {
            Some(path.to_path_buf())
        } else {
            self.paths.last().cloned()
        };
    }

    /// Selects every row between the anchor and `path`, in row order.
    pub(crate) fn range(&mut self, path: &Path, rows: &[Entry]) {
        let anchor = self.anchor.as_deref().unwrap_or(path);
        let find = |target: &Path| rows.iter().position(|entry| entry.path == target);
        let (Some(a), Some(b)) = (find(anchor), find(path)) else {
            return self.select(path.to_path_buf());
        };
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        self.paths = rows[lo..=hi]
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        self.lead = Some(path.to_path_buf());
    }

    /// Replaces the set with `paths` (an operation's results), keeping only valid entries.
    pub(crate) fn replace(&mut self, paths: Vec<PathBuf>) {
        self.paths = paths;
        self.anchor = self.paths.first().cloned();
        self.lead = self.paths.last().cloned();
    }

    /// Moves the lead to an already selected row, as a secondary press does.
    pub(crate) fn focus(&mut self, path: &Path) {
        if self.contains(path) {
            self.lead = Some(path.to_path_buf());
            self.anchor = self.lead.clone();
        } else {
            self.select(path.to_path_buf());
        }
    }

    /// Drops paths the rows no longer show.
    pub(crate) fn retain(&mut self, rows: &[Entry]) {
        self.paths
            .retain(|path| rows.iter().any(|entry| &entry.path == path));
        let keep = |path: &PathBuf| self.paths.contains(path);
        self.lead = self
            .lead
            .take()
            .filter(keep)
            .or_else(|| self.paths.last().cloned());
        self.anchor = self
            .anchor
            .take()
            .filter(keep)
            .or_else(|| self.lead.clone());
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum MenuSubmenu {
    #[default]
    None,
    Links,
    Sort,
}

/// An open context menu: a row's actions, the empty-space actions, or a pinned sidebar row's,
/// at a window point.
pub(crate) struct Menu {
    pub(crate) target: Option<PathBuf>,
    /// The menu belongs to a pinned sidebar row rather than a listed entry.
    pub(crate) pinned: bool,
    pub(crate) submenu: MenuSubmenu,
    pub(crate) x: f32,
    pub(crate) y: f32,
}

/// Which page the settings dialog shows.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum SettingsTab {
    #[default]
    General,
    Keybindings,
}

/// The settings dialog's own state: the page, the expanded sort choices, and a key capture.
#[derive(Default)]
pub(crate) struct SettingsView {
    pub(crate) tab: SettingsTab,
    pub(crate) sort_open: bool,
    /// The action waiting for a key, while capture mode is on.
    pub(crate) capture: Option<Action>,
    /// Why the last captured key can't be a shortcut.
    pub(crate) capture_error: Option<String>,
}

pub(crate) enum Prompt {
    NewFolder(TextEdit),
    Rename(TextEdit),
    Link {
        kind: LinkKind,
        source: PathBuf,
        edit: TextEdit,
    },
    Delete(Vec<PathBuf>),
    Conflict(Vec<PathBuf>),
    ResetSettings,
}

/// Which list the sidebar shows under the Recent/Frequent tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum SidebarTab {
    #[default]
    Recent,
    Frequent,
}

impl SidebarTab {
    pub(crate) fn name(self) -> &'static str {
        match self {
            SidebarTab::Recent => "recent",
            SidebarTab::Frequent => "frequent",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<SidebarTab> {
        Some(match name {
            "recent" => SidebarTab::Recent,
            "frequent" => SidebarTab::Frequent,
            _ => return None,
        })
    }
}

pub(crate) use crate::files::{Sort, SortDir, SortKey};

/// A folder's cached count: its answer, when it landed, and whether the folder was unreadable.
#[derive(Clone, Copy)]
pub(crate) struct SizeState {
    pub(crate) items: u64,
    pub(crate) bytes: u64,
    /// The folder couldn't be read; the row shows a dash until the next refresh.
    pub(crate) failed: bool,
}

/// One counting worker and the folder it is walking, if any. A request is made only on an idle
/// slot, so Latest's newest-answer-wins rule never drops an answer.
pub(crate) struct StatsSlot {
    pub(crate) latest: Latest<DirStats>,
    pub(crate) path: Option<PathBuf>,
}

pub(crate) struct TypeAhead {
    pub(crate) prefix: String,
    pub(crate) at: std::time::Instant,
}

#[derive(PartialEq)]
pub(crate) struct AddressMenu {
    pub(crate) replace_from: usize,
    pub(crate) candidates: Vec<AddressCandidate>,
    pub(crate) selected: usize,
}

#[derive(Default)]
pub(crate) struct Fnav {
    pub(crate) dir: PathBuf,
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: Selection,
    pub(crate) typeahead: Option<TypeAhead>,
    pub(crate) selection_revision: Option<u64>,
    pub(crate) rows_revision: u64,
    /// The modifiers held, from the key events: a press reads them for Shift and Cmd clicks.
    pub(crate) held: Mods,
    /// The sidebar's shortcuts, resolved once at startup.
    pub(crate) places: Vec<(String, PathBuf)>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) show_hidden: bool,
    /// The list order, kept for the session; search hits follow it too.
    pub(crate) sort: Sort,
    /// The search field: its text finds files below the folder, its focus routes typing to it.
    pub(crate) search: TextEdit,
    /// The finder's hits for the query, best first: the list shows these while it has text.
    pub(crate) hits: Vec<Entry>,
    /// The finder worker: a walk per query, newest answer only.
    pub(crate) find: Latest<Vec<Entry>>,
    pub(crate) open: Latest<OpenFailure>,
    /// The editable address bar, focused and prefilled by `focus_address`.
    pub(crate) address: TextEdit,
    pub(crate) address_menu: Option<AddressMenu>,
    pub(crate) address_complete: Latest<AddressCompletion>,
    pub(crate) clip: Option<Clip>,
    pub(crate) menu: Option<Menu>,
    pub(crate) prompt: Option<Prompt>,
    pub(crate) op: Latest<OpDone>,
    pub(crate) op_pending: bool,
    /// Paths an operation created: selected once the next listing shows them.
    pub(crate) select_after: Vec<PathBuf>,
    pub(crate) scan: Latest<Listing>,
    /// The watch on the open folder, restarted only when the folder changes.
    pub(crate) watch: Option<files::Watch>,
    /// The UI waker, kept so a folder watch can wake the app after a change.
    pub(crate) waker: Option<Waker>,
    /// Bumped whenever the rows' keys or text can change: a landed listing, a cleared size
    /// cache or a landed folder count.
    pub(crate) revision: u64,
    /// Where the back and forward chevrons lead, most recent last/first.
    pub(crate) back: Vec<PathBuf>,
    pub(crate) forward: Vec<PathBuf>,
    pub(crate) pinned: Vec<PathBuf>,
    /// Folders the app left, most recent first.
    pub(crate) recent: Vec<PathBuf>,
    /// How often each folder was opened.
    pub(crate) visits: Vec<(PathBuf, u32)>,
    pub(crate) sidebar_tab: SidebarTab,
    pub(crate) sidebar_prefers_full: bool,
    /// Folder counts by path, kept across navigation and cleared on an explicit refresh.
    pub(crate) sizes: HashMap<PathBuf, SizeState>,
    /// Folders waiting for a free counting slot.
    pub(crate) size_queue: VecDeque<PathBuf>,
    pub(crate) stats: Vec<StatsSlot>,
    /// The index range of rows the list last reported visible.
    pub(crate) visible: Range<usize>,
    /// The settings dialog, while it is open.
    pub(crate) settings: Option<SettingsView>,
    pub(crate) help_open: bool,
    /// The command table and the user's shortcut overrides.
    pub(crate) keymap: Keymap,
    /// A plain press on a row opens it instead of only selecting it.
    pub(crate) single_click: bool,
    /// The UI zoom as a percentage; the view divides by 100.
    pub(crate) ui_percent: u32,
    /// Whether a launch with no folder argument reopens the last folder.
    pub(crate) restore_session: bool,
    /// The window's last frame: main.rs restores it at launch and saves it on close.
    pub(crate) window: Option<settings::Window>,
    /// The settings as last read or written, so only real changes are saved.
    pub(crate) saved: Settings,
    /// The settings file couldn't be read; it is left alone until it is fixed.
    pub(crate) config_warning: Option<String>,
    /// The last save failed; changes live in memory only.
    pub(crate) write_warning: Option<String>,
}

impl Fnav {
    /// The rows the list shows: the finder's hits while a query is typed, the folder otherwise.
    pub(crate) fn rows(&self) -> &[Entry] {
        if self.search.text.is_empty() {
            &self.entries
        } else {
            &self.hits
        }
    }

    /// The element key of a row: names are unique within a folder, paths across a search.
    pub(crate) fn key_of(&self, entry: &Entry) -> String {
        if self.search.text.is_empty() {
            row_key(&entry.name)
        } else {
            row_key(&entry.path.display().to_string())
        }
    }

    /// The lead selected entry, while it is still listed.
    pub(crate) fn selected_entry(&self) -> Option<&Entry> {
        let path = self.selected.lead()?;
        self.rows().iter().find(|entry| entry.path == path)
    }

    /// Every selected entry, in row order.
    pub(crate) fn selected_entries(&self) -> Vec<&Entry> {
        self.rows()
            .iter()
            .filter(|entry| self.selected.contains(&entry.path))
            .collect()
    }

    /// The selected entry, when it is a folder.
    pub(crate) fn selected_dir(&self) -> Option<&Path> {
        self.selected_entry()
            .filter(|entry| entry.dir)
            .map(|entry| entry.path.as_path())
    }

    /// The folder entries inside the last reported visible row range, in display order.
    pub(crate) fn visible_dirs(&self) -> Vec<PathBuf> {
        let rows = self.rows();
        let start = self.visible.start.min(rows.len());
        let end = self.visible.end.min(rows.len());
        rows[start..end]
            .iter()
            .filter(|entry| entry.dir)
            .map(|entry| entry.path.clone())
            .collect()
    }
}

/// A folder argument as an absolute path, so going up always has a real parent: `.` and
/// relative names resolve against the current folder.
pub(crate) fn absolute(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(&path).unwrap_or(path)
}

fn start_dir(settings: &Settings) -> PathBuf {
    if let Some(arg) = rune::extra_args().first() {
        let path = absolute(PathBuf::from(arg));
        if path.is_dir() {
            return path;
        }
    }
    // With no folder argument, reopen where the last session was.
    if settings.restore_session {
        if let Some(last) = &settings.last_dir {
            if last.is_dir() {
                return last.clone();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| home())
}

/// Home plus the usual subfolders that actually exist, in display order.
pub(crate) fn places_in(home: &Path) -> Vec<(String, PathBuf)> {
    let mut places = vec![("Home".to_owned(), home.to_path_buf())];
    for name in ["Downloads", "Documents", "Desktop"] {
        let path = home.join(name);
        if path.is_dir() {
            places.push((name.to_owned(), path));
        }
    }
    places
}

/// The sidebar's places: the home shortcuts plus the filesystem root.
pub(crate) fn places() -> Vec<(String, PathBuf)> {
    let mut places = places_in(&home());
    places.push(("Root".to_owned(), PathBuf::from("/")));
    places
}

pub(crate) fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

static STARTUP_SETTINGS: OnceLock<(Settings, Vec<String>)> = OnceLock::new();

pub(crate) fn startup_settings() -> &'static (Settings, Vec<String>) {
    STARTUP_SETTINGS.get_or_init(settings::load)
}

pub(crate) fn init() -> Fnav {
    let (loaded, warnings) = startup_settings();
    let dir = start_dir(loaded);
    let mut state = Fnav {
        address: TextEdit::new(dir.display().to_string()),
        dir,
        places: places(),
        loading: true,
        find: Latest::default().debounce(Duration::from_millis(60)),
        address_complete: Latest::default().debounce(Duration::from_millis(60)),
        stats: (0..STATS_SLOTS)
            .map(|_| StatsSlot {
                latest: Latest::default(),
                path: None,
            })
            .collect(),
        ..Fnav::default()
    };
    let mut warnings = warnings.clone();
    warnings.extend(apply_settings(&mut state, loaded));
    if !warnings.is_empty() {
        state.config_warning = Some(warnings.join(" "));
    }
    state
}

/// Fills the state from the settings file, and remembers them as saved so nothing is written
/// back before a real change. Returns what couldn't be read from the key overrides.
pub(crate) fn apply_settings(s: &mut Fnav, loaded: &Settings) -> Vec<String> {
    s.show_hidden = loaded.show_hidden;
    s.sort = Sort {
        key: SortKey::from_name(&loaded.sort_by).unwrap_or_default(),
        dir: if loaded.sort_descending {
            SortDir::Desc
        } else {
            SortDir::Asc
        },
        folders_first: loaded.folders_first,
    };
    s.sidebar_tab = SidebarTab::from_name(&loaded.sidebar_tab).unwrap_or_default();
    s.sidebar_prefers_full = loaded.sidebar_expanded;
    s.pinned = loaded.pinned.clone();
    s.recent = loaded.recent.clone();
    s.visits = loaded.visits.clone();
    sort_visits(&mut s.visits);
    s.restore_session = loaded.restore_session;
    s.single_click = loaded.single_click;
    s.ui_percent = loaded.ui_percent.clamp(80, 200);
    s.window = loaded.window;
    let (keymap, warnings) = Keymap::from_map(&loaded.keys);
    s.keymap = keymap;
    s.saved = loaded.clone();
    warnings
}

fn sort_visits(visits: &mut [(PathBuf, u32)]) {
    visits.sort_by(|a, b| b.1.cmp(&a.1));
}

struct SettingsSnapshot<'a> {
    show_hidden: bool,
    single_click: bool,
    ui_percent: u32,
    restore_session: bool,
    sort_by: &'static str,
    sort_descending: bool,
    folders_first: bool,
    sidebar_tab: &'static str,
    sidebar_expanded: bool,
    pinned: &'a [PathBuf],
    recent: &'a [PathBuf],
    visits: &'a [(PathBuf, u32)],
    last_dir: Option<&'a Path>,
    window: Option<settings::Window>,
    keymap: &'a Keymap,
}

impl<'a> SettingsSnapshot<'a> {
    fn of(s: &'a Fnav) -> Self {
        let kept = s.visits.len().min(SAVED_VISITS);
        Self {
            show_hidden: s.show_hidden,
            single_click: s.single_click,
            ui_percent: s.ui_percent,
            restore_session: s.restore_session,
            sort_by: s.sort.key.label(),
            sort_descending: s.sort.dir == SortDir::Desc,
            folders_first: s.sort.folders_first,
            sidebar_tab: s.sidebar_tab.name(),
            sidebar_expanded: s.sidebar_prefers_full,
            pinned: &s.pinned,
            recent: &s.recent,
            visits: &s.visits[..kept],
            last_dir: Some(s.dir.as_path()),
            window: s.window,
            keymap: &s.keymap,
        }
    }

    fn into_settings(self) -> Settings {
        Settings {
            show_hidden: self.show_hidden,
            single_click: self.single_click,
            ui_percent: self.ui_percent,
            restore_session: self.restore_session,
            sort_by: self.sort_by.to_owned(),
            sort_descending: self.sort_descending,
            folders_first: self.folders_first,
            sidebar_tab: self.sidebar_tab.to_owned(),
            sidebar_expanded: self.sidebar_expanded,
            pinned: self.pinned.to_vec(),
            recent: self.recent.to_vec(),
            visits: self.visits.to_vec(),
            last_dir: self.last_dir.map(Path::to_path_buf),
            window: self.window,
            keys: self.keymap.to_map(),
        }
    }
}

impl PartialEq<Settings> for SettingsSnapshot<'_> {
    fn eq(&self, saved: &Settings) -> bool {
        self.show_hidden == saved.show_hidden
            && self.single_click == saved.single_click
            && self.ui_percent == saved.ui_percent
            && self.restore_session == saved.restore_session
            && self.sort_by == saved.sort_by.as_str()
            && self.sort_descending == saved.sort_descending
            && self.folders_first == saved.folders_first
            && self.sidebar_tab == saved.sidebar_tab.as_str()
            && self.sidebar_expanded == saved.sidebar_expanded
            && self.pinned == saved.pinned.as_slice()
            && self.recent == saved.recent.as_slice()
            && self.visits == saved.visits.as_slice()
            && self.last_dir == saved.last_dir.as_deref()
            && self.window == saved.window
            && self.keymap.matches_settings_keys(&saved.keys)
    }
}

/// The current state as the file holds it.
pub(crate) fn persist_state(s: &Fnav) -> Settings {
    SettingsSnapshot::of(s).into_settings()
}

pub(crate) fn settings_dirty(s: &Fnav) -> bool {
    SettingsSnapshot::of(s) != s.saved
}

/// Writes the state when it differs from the file's last read or written version. A file that
/// failed to read is left alone so it can be fixed, not overwritten.
pub(crate) fn persist_now(s: &mut Fnav) {
    if !settings::persistent() || s.config_warning.is_some() || !settings_dirty(s) {
        return;
    }
    let current = persist_state(s);
    match settings::save(&current) {
        Ok(()) => {
            s.saved = current;
            s.write_warning = None;
        }
        Err(error) => {
            // Don't retry every frame: the next change tries again, and the warning says why.
            s.saved = current;
            s.write_warning = Some(format!(
                "Couldn't save settings: {error}. Changes last until you quit."
            ));
        }
    }
}

/// Re-scans the current folder and drops every cached size: the folder contents may have
/// changed under us. An open search asks again for the same query.
pub(crate) fn refresh(s: &mut Fnav) {
    clear_sizes(s);
    reload(s);
    request_find(s);
}

/// Re-scans the current folder, keeping the size cache for folders seen before.
fn reload(s: &mut Fnav) {
    s.loading = true;
    s.error = None;
    rewatch(s);
    let request = (s.dir.clone(), s.show_hidden, s.sort);
    s.scan.request(request, |(dir, hidden, sort)| {
        files::scan_sorted(dir, hidden, &sort)
    });
}

/// Restarts the folder watch when the open folder changed.
fn rewatch(s: &mut Fnav) {
    if s.watch.as_ref().is_some_and(|watch| watch.dir == s.dir) {
        return;
    }
    s.watch = None;
    let Some(waker) = s.waker.clone() else { return };
    s.watch = files::watch(s.dir.clone(), move || waker()).ok();
}

// ── Sorting ─────────────────────────────────────────────────────────────────────────────────

fn row_sort_size(entry: &Entry, sizes: &HashMap<PathBuf, SizeState>) -> SortSize {
    if entry.dir {
        match sizes.get(&entry.path) {
            Some(state) => SortSize::Known(state.bytes),
            None => SortSize::Pending(entry.size),
        }
    } else {
        SortSize::Known(entry.size)
    }
}

fn all_dirs(rows: &[Entry]) -> Vec<PathBuf> {
    rows.iter()
        .filter(|entry| entry.dir)
        .map(|entry| entry.path.clone())
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum SortTarget {
    Entries,
    Hits,
    Both,
}

fn reorder(s: &mut Fnav, target: SortTarget) {
    let sort = s.sort;
    let sizes = &s.sizes;
    if matches!(target, SortTarget::Entries | SortTarget::Both) {
        sort.apply_with(&mut s.entries, |entry| row_sort_size(entry, sizes));
    }
    if matches!(target, SortTarget::Hits | SortTarget::Both) {
        sort.apply_with(&mut s.hits, |entry| row_sort_size(entry, sizes));
    }
}

fn apply_sort(s: &mut Fnav, target: SortTarget) {
    reorder(s, target);
    if s.sort.key == SortKey::Size {
        let dirs = match target {
            SortTarget::Entries => all_dirs(&s.entries),
            SortTarget::Hits => all_dirs(&s.hits),
            SortTarget::Both => {
                let mut dirs = all_dirs(&s.entries);
                dirs.extend(all_dirs(&s.hits));
                dirs
            }
        };
        ensure_sizes(s, dirs);
    }
    s.revision = s.revision.wrapping_add(1);
}

/// Re-orders the listing and the search hits after a sort change.
pub(crate) fn resort(s: &mut Fnav) {
    reorder(s, SortTarget::Both);
    s.revision = s.revision.wrapping_add(1);
}

/// Sorts by `key`, flipping the direction when it is already the active key.
pub(crate) fn sort_by(s: &mut Fnav, key: SortKey) {
    let dir = if s.sort.key == key {
        s.sort.dir.flip()
    } else {
        key.default_dir()
    };
    s.sort = Sort { key, dir, ..s.sort };
    apply_sort(s, SortTarget::Both);
}

/// Walks the sort keys, including Created, which has no column of its own.
pub(crate) fn cycle_sort(s: &mut Fnav) {
    sort_by(s, s.sort.key.next());
}

pub(crate) fn flip_sort(s: &mut Fnav) {
    s.sort.dir = s.sort.dir.flip();
    resort(s);
}

/// Groups folders on top, or interleaves them when off.
pub(crate) fn toggle_folders_first(s: &mut Fnav) {
    s.sort.folders_first = !s.sort.folders_first;
    resort(s);
}

// ── Search ──────────────────────────────────────────────────────────────────────────────────

/// Asks the finder for the current query below the open folder, or stops it and drops the hits
/// when the field is empty. Answers land in `poll`; `Latest` drops those of older queries.
pub(crate) fn request_find(s: &mut Fnav) {
    s.revision = s.revision.wrapping_add(1);
    s.rows_revision = s.rows_revision.wrapping_add(1);
    if s.search.text.is_empty() {
        s.find.cancel();
        s.hits.clear();
        return;
    }
    let request = (s.dir.clone(), s.search.text.clone(), s.show_hidden);
    s.find.request(request, |(root, query, hidden)| {
        files::find(root, &query, hidden)
    });
}

/// Drops the search: the hits belong to the folder that was open when they were asked for.
fn end_search(s: &mut Fnav) {
    s.search.clear();
    s.find.cancel();
    s.hits.clear();
    s.revision = s.revision.wrapping_add(1);
    s.rows_revision = s.rows_revision.wrapping_add(1);
}

/// Lands a finished finder walk; the list shows the hits from here on.
pub(crate) fn land_find(s: &mut Fnav, hits: Vec<Entry>) -> bool {
    s.hits = hits;
    s.rows_revision = s.rows_revision.wrapping_add(1);
    apply_sort(s, SortTarget::Hits);
    true
}

/// Forgets every folder count and stops the counting workers.
fn clear_sizes(s: &mut Fnav) {
    s.sizes.clear();
    s.size_queue.clear();
    for slot in &mut s.stats {
        slot.latest.cancel();
        slot.path = None;
    }
    s.revision = s.revision.wrapping_add(1);
}

/// Opens a folder without touching the history, as a history move or a landing scene does.
fn set_dir(s: &mut Fnav, dir: PathBuf) {
    s.dir = dir;
    s.address.text = s.dir.display().to_string();
    s.address_menu = None;
    s.address_complete.cancel();
    s.entries.clear();
    s.selected.clear();
    s.rows_revision = s.rows_revision.wrapping_add(1);
    s.menu = None;
    s.size_queue.clear();
    end_search(s);
    reload(s);
}

/// Notes a folder the app leaves, so the sidebar's recent and frequent lists know it.
pub(crate) fn record_visit(s: &mut Fnav, dir: &Path) {
    s.recent.retain(|path| path != dir);
    s.recent.insert(0, dir.to_path_buf());
    s.recent.truncate(5);
    match s.visits.iter_mut().find(|(path, _)| path == dir) {
        Some((_, count)) => *count = count.saturating_add(1),
        None => s.visits.push((dir.to_path_buf(), 1)),
    }
    sort_visits(&mut s.visits);
}

/// Opens a folder, so Back can return to where the app was.
pub(crate) fn navigate(s: &mut Fnav, dir: PathBuf) {
    let current = s.dir.clone();
    if dir == current {
        return;
    }
    s.back.push(current.clone());
    s.forward.clear();
    record_visit(s, &current);
    set_dir(s, dir);
}

pub(crate) fn back(s: &mut Fnav) {
    let Some(previous) = s.back.pop() else { return };
    let current = s.dir.clone();
    s.forward.push(current.clone());
    record_visit(s, &current);
    set_dir(s, previous);
}

pub(crate) fn forward(s: &mut Fnav) {
    let Some(next) = s.forward.pop() else { return };
    let current = s.dir.clone();
    s.back.push(current.clone());
    record_visit(s, &current);
    set_dir(s, next);
}

/// Pins a folder to the sidebar, or unpins it when it already is. Callers only pass folders.
pub(crate) fn toggle_pin(s: &mut Fnav, path: &Path) {
    match s.pinned.iter().position(|pinned| pinned == path) {
        Some(index) => {
            s.pinned.remove(index);
        }
        None => s.pinned.push(path.to_path_buf()),
    }
}

/// The element key of a row: the name, prefixed so it can't collide with the list's own keys.
pub(crate) fn row_key(name: &str) -> String {
    format!("entry-{name}")
}

// ── Folder sizes ────────────────────────────────────────────────────────────────────────────

/// Whether a folder has no count yet; a landed count lasts until refresh clears it.
pub(crate) fn needs_size(s: &Fnav, path: &Path) -> bool {
    !s.sizes.contains_key(path)
}

/// Whether a folder is already queued or being counted.
pub(crate) fn is_counting(s: &Fnav, path: &Path) -> bool {
    s.size_queue.iter().any(|queued| queued == path)
        || s.stats
            .iter()
            .any(|slot| slot.path.as_deref() == Some(path))
}

/// Queues the folders that need a count, then starts them on free slots. True when something
/// was queued, so the rows can show their pending state.
pub(crate) fn ensure_sizes(s: &mut Fnav, dirs: Vec<PathBuf>) -> bool {
    let mut queued = false;
    let mut pending: HashSet<PathBuf> = s.size_queue.iter().cloned().collect();
    for slot in &s.stats {
        if let Some(path) = &slot.path {
            pending.insert(path.clone());
        }
    }
    for path in dirs {
        if !needs_size(s, &path) || !pending.insert(path.clone()) {
            continue;
        }
        s.size_queue.push_back(path);
        queued = true;
    }
    pump_stats(s);
    queued
}

/// Starts queued folders on idle slots.
fn pump_stats(s: &mut Fnav) {
    for slot in &mut s.stats {
        if slot.path.is_some() {
            continue;
        }
        let Some(path) = s.size_queue.pop_front() else {
            break;
        };
        slot.path = Some(path.clone());
        slot.latest.request(path, files::dir_stats);
    }
}

/// Stores a landed count, replacing any older value for the same folder.
pub(crate) fn land_size(s: &mut Fnav, stats: DirStats) {
    s.sizes.insert(
        stats.path,
        SizeState {
            items: stats.items,
            bytes: stats.bytes,
            failed: stats.error.is_some(),
        },
    );
    if s.sort.key == SortKey::Size {
        resort(s);
    } else {
        s.revision = s.revision.wrapping_add(1);
    }
}

// ── Lifecycle ────────────────────────────────────────────────────────────────────────────────

pub(crate) fn setup(s: &mut Fnav, waker: Waker) {
    s.scan.set_waker(waker.clone());
    s.find.set_waker(waker.clone());
    s.address_complete.set_waker(waker.clone());
    s.open.set_waker(waker.clone());
    for slot in &mut s.stats {
        slot.latest.set_waker(waker.clone());
    }
    s.waker = Some(waker);
    refresh(s);
}

/// Lands a finished scan; a listing for a folder the app already left is dropped untouched.
pub(crate) fn apply_listing(s: &mut Fnav, listing: Listing) -> bool {
    if listing.dir != s.dir {
        return false;
    }
    s.revision = s.revision.wrapping_add(1);
    s.rows_revision = s.rows_revision.wrapping_add(1);
    s.entries = listing.entries;
    if !listing.order.is_current_for(s.sort) {
        apply_sort(s, SortTarget::Entries);
    }
    s.error = listing.error;
    s.loading = false;
    if !s.select_after.is_empty() {
        let paths = std::mem::take(&mut s.select_after);
        let rows = if s.search.text.is_empty() {
            &s.entries
        } else {
            &s.hits
        };
        let present = paths
            .into_iter()
            .filter(|path| rows.iter().any(|entry| &entry.path == path))
            .collect();
        s.selected.replace(present);
    }
    true
}

pub(crate) fn apply_op_done(s: &mut Fnav, done: OpDone) {
    s.op_pending = false;
    s.select_after = done.select;
    if let Some(error) = done.error {
        s.error = Some(error);
    } else if !done.conflicts.is_empty() {
        s.prompt = Some(Prompt::Conflict(done.conflicts));
    } else if done.cut {
        s.clip = None;
    }
}

pub(crate) fn apply_address_completion(s: &mut Fnav, completion: AddressCompletion) -> bool {
    if !s.address.focused {
        return false;
    }
    if completion.typed != s.address.text {
        return s.address_menu.take().is_some();
    }
    let menu = (!completion.candidates.is_empty()).then_some(AddressMenu {
        replace_from: completion.replace_from,
        candidates: completion.candidates,
        selected: 0,
    });
    if menu == s.address_menu {
        return false;
    }
    s.address_menu = menu;
    true
}

pub(crate) fn poll(s: &mut Fnav, _now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if let Some(listing) = s.scan.take() {
        if apply_listing(s, listing) {
            tx.set_title(format!("corrodex — {}", s.dir.display()));
            changed = true;
        }
    }

    // Another app changed the open folder: rescan, keeping the size cache and the selection.
    if s.watch.as_mut().is_some_and(|watch| watch.changed()) {
        reload(s);
        request_find(s);
        changed = true;
    }

    if let Some(done) = s.op.take() {
        apply_op_done(s, done);
        refresh(s);
        changed = true;
    }

    if let Some(hits) = s.find.take() {
        land_find(s, hits);
        changed = true;
    }

    if !s.address.focused {
        if s.address_menu.take().is_some() {
            changed = true;
        }
        if s.address_complete.is_pending() {
            s.address_complete.cancel();
        } else {
            let _ = s.address_complete.take();
        }
    } else if let Some(completion) = s.address_complete.take() {
        changed |= apply_address_completion(s, completion);
    }

    if let Some(error) = s.open.take() {
        s.error = Some(error.to_string());
        changed = true;
    }

    // Selected paths the list no longer shows are dropped, so actions never hit invisible rows.
    if s.selection_revision != Some(s.rows_revision) {
        s.selection_revision = Some(s.rows_revision);
        if !s.selected.is_empty() {
            let before = s.selected.len();
            let rows = if s.search.text.is_empty() {
                &s.entries
            } else {
                &s.hits
            };
            s.selected.retain(rows);
            changed |= s.selected.len() != before;
        }
    }

    // Folder counts land per slot, then the rows in view are kept counted.
    for i in 0..s.stats.len() {
        if let Some(stats) = s.stats[i].latest.take() {
            s.stats[i].path = None;
            land_size(s, stats);
            changed = true;
        }
    }
    let dirs = s.visible_dirs();
    changed |= ensure_sizes(s, dirs);

    // Preferences, session and key overrides save themselves once per change, wherever it came from.
    persist_now(s);

    if changed {
        tx.instant();
    }
    changed
}

pub(crate) fn scene_files(s: &mut Fnav) {
    s.dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    s.address.text = s.dir.display().to_string();
    apply_listing(s, files::scan_sorted(s.dir.clone(), s.show_hidden, &s.sort));
    if let Some(first) = s.entries.first() {
        s.selected.select(first.path.clone());
    }

    // The snapshot's size column: one demo count, no walking; the rows still click through.
    if let Some(entry) = s.entries.iter().find(|entry| entry.dir) {
        s.sizes.insert(
            entry.path.clone(),
            SizeState {
                items: 12,
                bytes: 148 * 1024,
                failed: false,
            },
        );
    }

    // Demo data for the headless scene: real folders, so every click in it still works.
    s.pinned = vec![s.dir.clone()];
    s.recent = [home().join("Downloads"), home().join("Dev")]
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    s.visits = s.recent.iter().map(|path| (path.clone(), 3)).collect();
}

pub(crate) fn scene_help(s: &mut Fnav) {
    scene_files(s);
    s.help_open = true;
}

pub(crate) fn scene_settings(s: &mut Fnav) {
    scene_files(s);
    s.show_hidden = true;
    s.settings = Some(SettingsView::default());
}

pub(crate) fn scene_keybindings(s: &mut Fnav) {
    scene_files(s);
    // The mockup's conflict: two actions on the same chord, each row naming the other.
    s.keymap.set(
        Action::Pin,
        vec![Chord::parse("mod+shift+c").expect("chord")],
    );
    s.settings = Some(SettingsView {
        tab: SettingsTab::Keybindings,
        ..SettingsView::default()
    });
}
