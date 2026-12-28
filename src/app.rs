//! Application state and the frame lifecycle: the open folder, its listing, and the workers
//! that scan it and count folder sizes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{Chord, Latest, Mods, TextEdit, Tx, Waker};

use crate::actions::OpenFailure;
use crate::files::{
    self, AddressCandidate, AddressCompletion, DirStats, Entry, FolderActivity, LinkKind, Listing,
    OpDone, SortSize,
};
use crate::history::{FolderHistory, History};
use crate::keymap::{Action, Keymap};
use crate::settings::{self, Settings};

/// How many folders are counted at once: one slow walk can't starve the others.
const STATS_SLOTS: usize = 2;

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

/// The main surface: the open folder, or one of the two history pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Folder,
    Recent,
    Frequent,
}

/// A place in the back/forward history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Location {
    Folder(PathBuf),
    Recent,
    Frequent,
}

/// A finished activity scan for the displayed recent folders.
#[derive(Clone, Debug)]
pub(crate) struct ActivityBatch {
    pub(crate) revision: u64,
    pub(crate) items: Vec<FolderActivity>,
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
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
    pub(crate) back: Vec<Location>,
    pub(crate) forward: Vec<Location>,
    /// The main surface: `dir` remains the last real folder.
    pub(crate) page: Page,
    pub(crate) pinned: Vec<PathBuf>,
    /// Visit history, persisted under `[history]`.
    pub(crate) history: History,
    /// Bumped when a visit or a clear changes the history; activity batches carry it.
    pub(crate) history_revision: u64,
    /// The activity worker for the recent page's displayed folders.
    pub(crate) activity: Latest<ActivityBatch>,
    /// Landed folder activity by path, replaced as batches land.
    pub(crate) activity_items: HashMap<PathBuf, FolderActivity>,
    /// The rising-folder suggestion was dismissed for this session.
    pub(crate) suggestion_dismissed: bool,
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
        activity: Latest::default().debounce(Duration::from_millis(120)),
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
    let initial = state.dir.clone();
    record_visit(&mut state, &initial);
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
    s.sidebar_prefers_full = loaded.sidebar_expanded;
    s.pinned = loaded.pinned.clone();
    s.history = loaded.history.clone();
    s.history_revision = s.history_revision.wrapping_add(1);
    s.restore_session = loaded.restore_session;
    s.single_click = loaded.single_click;
    s.ui_percent = loaded.ui_percent.clamp(80, 200);
    s.window = loaded.window;
    let (keymap, warnings) = Keymap::from_map(&loaded.keys);
    s.keymap = keymap;
    s.saved = loaded.clone();
    warnings
}

struct SettingsSnapshot<'a> {
    show_hidden: bool,
    single_click: bool,
    ui_percent: u32,
    restore_session: bool,
    sort_by: &'static str,
    sort_descending: bool,
    folders_first: bool,
    sidebar_expanded: bool,
    pinned: &'a [PathBuf],
    history: &'a History,
    last_dir: Option<&'a Path>,
    window: Option<settings::Window>,
    keymap: &'a Keymap,
}

impl<'a> SettingsSnapshot<'a> {
    fn of(s: &'a Fnav) -> Self {
        Self {
            show_hidden: s.show_hidden,
            single_click: s.single_click,
            ui_percent: s.ui_percent,
            restore_session: s.restore_session,
            sort_by: s.sort.key.label(),
            sort_descending: s.sort.dir == SortDir::Desc,
            folders_first: s.sort.folders_first,
            sidebar_expanded: s.sidebar_prefers_full,
            pinned: &s.pinned,
            history: &s.history,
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
            sidebar_expanded: self.sidebar_expanded,
            pinned: self.pinned.to_vec(),
            history: self.history.clone(),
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
            && self.sidebar_expanded == saved.sidebar_expanded
            && self.pinned == saved.pinned.as_slice()
            && self.history == &saved.history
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
/// changed under us. An open search asks again for the same query. On a history page it only
/// refreshes the page's activity.
pub(crate) fn refresh(s: &mut Fnav) {
    if s.page != Page::Folder {
        s.revision = s.revision.wrapping_add(1);
        if s.page == Page::Recent {
            request_activity(s);
        }
        return;
    }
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
    if s.page != Page::Folder {
        s.find.cancel();
        s.hits.clear();
        if s.page == Page::Recent {
            request_activity(s);
        }
        return;
    }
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
    s.page = Page::Folder;
    s.address.text = s.dir.display().to_string();
    s.address_menu = None;
    s.address_complete.cancel();
    s.entries.clear();
    s.selected.clear();
    s.rows_revision = s.rows_revision.wrapping_add(1);
    s.menu = None;
    s.size_queue.clear();
    cancel_activity(s);
    end_search(s);
    reload(s);
}

fn current_location(s: &Fnav) -> Location {
    match s.page {
        Page::Folder => Location::Folder(s.dir.clone()),
        Page::Recent => Location::Recent,
        Page::Frequent => Location::Frequent,
    }
}

/// Notes a visit to a folder; the recent and frequent pages rank from this history.
pub(crate) fn record_visit(s: &mut Fnav, dir: &Path) {
    s.history.record(dir, now_secs());
    s.history_revision = s.history_revision.wrapping_add(1);
    if s.page == Page::Recent {
        s.activity_items.clear();
        request_activity(s);
    }
    s.revision = s.revision.wrapping_add(1);
}

/// Opens a folder, so Back can return to where the app was.
pub(crate) fn navigate(s: &mut Fnav, dir: PathBuf) {
    if s.page == Page::Folder && dir == s.dir {
        return;
    }
    let current = current_location(s);
    s.back.push(current);
    s.forward.clear();
    set_dir(s, dir.clone());
    record_visit(s, &dir);
}

/// Opens a history page, pushing the previous folder or page for Back.
pub(crate) fn open_page(s: &mut Fnav, page: Page) {
    if page == Page::Folder {
        leave_page(s);
        return;
    }
    if s.page == page {
        return;
    }
    let current = current_location(s);
    s.back.push(current);
    s.forward.clear();
    enter_page(s, page);
}

fn enter_page(s: &mut Fnav, page: Page) {
    let leaving_recent = s.page == Page::Recent;
    s.page = page;
    s.address.focused = false;
    s.address_menu = None;
    s.address_complete.cancel();
    s.address.text = s.dir.display().to_string();
    s.menu = None;
    s.typeahead = None;
    s.search.focused = false;
    end_search(s);
    if leaving_recent || page != Page::Recent {
        cancel_activity(s);
    }
    if page == Page::Recent {
        request_activity(s);
    }
    s.revision = s.revision.wrapping_add(1);
}

/// Leaves a history page for the last real folder without touching the folder itself.
pub(crate) fn leave_page(s: &mut Fnav) {
    if s.page == Page::Folder {
        return;
    }
    s.page = Page::Folder;
    s.search.focused = false;
    end_search(s);
    cancel_activity(s);
    s.menu = None;
    s.typeahead = None;
    s.revision = s.revision.wrapping_add(1);
}

fn restore_location(s: &mut Fnav, location: Location) {
    match location {
        Location::Folder(path) => {
            set_dir(s, path.clone());
            record_visit(s, &path);
        }
        Location::Recent => enter_page(s, Page::Recent),
        Location::Frequent => enter_page(s, Page::Frequent),
    }
}

pub(crate) fn back(s: &mut Fnav) {
    let Some(previous) = s.back.pop() else { return };
    let current = current_location(s);
    s.forward.push(current);
    restore_location(s, previous);
}

pub(crate) fn forward(s: &mut Fnav) {
    let Some(next) = s.forward.pop() else { return };
    let current = current_location(s);
    s.back.push(current);
    restore_location(s, next);
}

/// The recent page's visible entries: at most the hero plus five rows, filtered by the query.
pub(crate) fn recent_entries(s: &Fnav) -> Vec<&FolderHistory> {
    let query = s.search.text.trim().to_lowercase();
    s.history
        .recent()
        .into_iter()
        .filter(|folder| folder_matches(folder, &query))
        .take(6)
        .collect()
}

/// The frequent page's visible cards, at most six, filtered by the query.
pub(crate) fn frequent_entries(s: &Fnav) -> Vec<&FolderHistory> {
    let query = s.search.text.trim().to_lowercase();
    s.history
        .frequent()
        .into_iter()
        .filter(|folder| folder_matches(folder, &query))
        .take(6)
        .collect()
}

fn folder_matches(folder: &FolderHistory, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let name = folder
        .path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.contains(query) || folder.path.to_string_lossy().to_lowercase().contains(query)
}

/// Digit shortcuts on a history page open the numbered row or card.
pub(crate) fn jump_page(s: &mut Fnav, digit: usize) {
    if digit == 0 {
        return;
    }
    let target = match s.page {
        Page::Folder => return,
        Page::Recent => recent_entries(s)
            .get(digit)
            .map(|folder| folder.path.clone()),
        Page::Frequent => frequent_entries(s)
            .get(digit - 1)
            .map(|folder| folder.path.clone()),
    };
    if let Some(path) = target {
        navigate(s, path);
    }
}

fn cancel_activity(s: &mut Fnav) {
    s.activity.cancel();
    s.activity_items.clear();
}

/// The recent folders the page displays, newest first, with their last visit times.
pub(crate) fn activity_requests(s: &Fnav) -> Vec<(PathBuf, u64)> {
    recent_entries(s)
        .into_iter()
        .map(|folder| (folder.path.clone(), folder.last_visit))
        .collect()
}

/// Scans the displayed recent folders off the UI thread.
pub(crate) fn request_activity(s: &mut Fnav) {
    if s.page != Page::Recent {
        cancel_activity(s);
        return;
    }
    let requests = activity_requests(s);
    if requests.is_empty() {
        s.activity.cancel();
        s.activity_items.clear();
        s.revision = s.revision.wrapping_add(1);
        return;
    }
    let revision = s.history_revision;
    let show_hidden = s.show_hidden;
    s.activity.request(
        (revision, requests, show_hidden),
        |(revision, requests, hidden)| ActivityBatch {
            revision,
            items: files::folder_activities(requests, hidden),
        },
    );
}

/// Lands a finished activity batch; stale history revisions and other pages are dropped.
pub(crate) fn apply_activity(s: &mut Fnav, batch: ActivityBatch) -> bool {
    if s.page != Page::Recent || batch.revision != s.history_revision {
        return false;
    }
    s.activity_items = batch
        .items
        .into_iter()
        .map(|item| (item.path.clone(), item))
        .collect();
    s.revision = s.revision.wrapping_add(1);
    true
}

/// Clears only the visit history; pins and settings stay.
pub(crate) fn clear_history(s: &mut Fnav) {
    s.history.clear();
    s.history_revision = s.history_revision.wrapping_add(1);
    s.suggestion_dismissed = false;
    cancel_activity(s);
    if s.page == Page::Recent {
        request_activity(s);
    }
    s.revision = s.revision.wrapping_add(1);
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
    s.activity.set_waker(waker.clone());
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

    if let Some(batch) = s.activity.take() {
        changed |= apply_activity(s, batch);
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

const DEMO_DAY: u64 = 86_400;

fn demo_events(now: u64, bars: &[u32; 14]) -> Vec<u64> {
    let mut events = Vec::new();
    for (index, count) in bars.iter().enumerate() {
        let days_ago = (13 - index) as u64;
        for step in 0..*count {
            let offset = if days_ago == 0 {
                60 + step as u64 * 90
            } else {
                600 + step as u64 * 600
            };
            events.push(now.saturating_sub(days_ago * DEMO_DAY + offset));
        }
    }
    events.sort_unstable();
    if events.len() > crate::history::MAX_EVENTS {
        events.drain(..events.len() - crate::history::MAX_EVENTS);
    }
    events
}

fn demo_folder(
    now: u64,
    path: PathBuf,
    visits: u32,
    age_secs: u64,
    bars: &[u32; 14],
) -> FolderHistory {
    FolderHistory {
        path,
        visits,
        last_visit: now.saturating_sub(age_secs),
        events: demo_events(now, bars),
    }
}

fn seed_demo_history(s: &mut Fnav) {
    let now = now_secs();
    let home = home();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let downloads = home.join("Downloads");
    let dev = home.join("Dev");
    let documents = home.join("Documents");
    let desktop = home.join("Desktop");
    let nested = repo.join("src");

    let folders = vec![
        demo_folder(
            now,
            repo.clone(),
            48,
            180,
            &[1, 1, 2, 2, 2, 3, 2, 1, 2, 3, 4, 5, 6, 7],
        ),
        demo_folder(
            now,
            downloads.clone(),
            31,
            3_600,
            &[1, 2, 2, 3, 2, 3, 1, 1, 2, 2, 3, 2, 3, 1],
        ),
        demo_folder(
            now,
            dev.clone(),
            22,
            7_200,
            &[1, 2, 2, 3, 2, 2, 2, 1, 1, 1, 2, 1, 1, 1],
        ),
        demo_folder(
            now,
            documents.clone(),
            17,
            26 * 3_600,
            &[1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 2, 1, 2, 2],
        ),
        demo_folder(
            now,
            desktop.clone(),
            9,
            30 * 3_600,
            &[1, 1, 0, 0, 1, 0, 1, 1, 1, 0, 0, 1, 0, 1],
        ),
        demo_folder(
            now,
            nested.clone(),
            7,
            4 * DEMO_DAY,
            &[0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1],
        ),
    ];
    s.history = History { folders };
    s.history_revision = s.history_revision.wrapping_add(1);
    s.pinned = vec![repo.clone(), dev.clone()];
    s.suggestion_dismissed = false;

    let activity = |path: PathBuf, changed: &[&str], new: &[&str]| {
        (
            path.clone(),
            FolderActivity {
                path,
                changed: changed.iter().map(|name| (*name).to_owned()).collect(),
                new: new.iter().map(|name| (*name).to_owned()).collect(),
                error: None,
            },
        )
    };
    s.activity_items = HashMap::from([
        activity(repo, &["src/main.rs", "src/ui/theme.rs", "AGENTS.md"], &[]),
        activity(downloads, &["report.md", "model.py"], &[]),
        activity(dev, &[], &[]),
        activity(
            documents,
            &[],
            &["syllabus.pdf", "shot.png", "notes.txt", "budget.csv"],
        ),
        activity(desktop, &[], &[]),
        activity(nested, &["README.md"], &[]),
    ]);
}

fn scene_workspace(s: &mut Fnav) {
    s.dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    s.page = Page::Folder;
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
    seed_demo_history(s);
}

pub(crate) fn scene_files(s: &mut Fnav) {
    scene_workspace(s);
}

pub(crate) fn scene_recent(s: &mut Fnav) {
    scene_workspace(s);
    s.page = Page::Recent;
    s.search.clear();
}

pub(crate) fn scene_frequent(s: &mut Fnav) {
    scene_workspace(s);
    s.page = Page::Frequent;
    s.search.clear();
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
