//! Application state and the frame lifecycle: the open folder, its listing, and the workers
//! that scan it and count folder sizes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rune::{Latest, Mods, TextEdit, Tx, Waker};

use crate::actions::{OpenEvent, OpenLookup};
use crate::activity::{ActivityBatch, apply_activity, request_activity};
use crate::files::{
    self, AddressCandidate, AddressCompletion, DirContents, DirProgress, DirStats, Entry,
    EntryKind, FileProperties, FolderActivity, LinkKind, Listing, OpDone, OpIssue, OpProgress,
    Sort, SortDir, SortKey,
};
use crate::history::History;
use crate::keymap::{Action, Keymap};
use crate::navigation::{Location, Page, record_visit};
use crate::opener::{self, DesktopApp, OpenChoice, OpenKey, OpenTargets};
use crate::settings::{self, Settings};

/// How many folders are counted at once: one slow walk can't starve the others.
const STATS_SLOTS: usize = 2;

pub(crate) const OP_LOG_LIMIT: usize = 20;
pub(crate) const ALT_TOGGLE_DELAY: Duration = Duration::from_millis(350);

pub(crate) struct PropertiesPanel {
    pub(crate) path: PathBuf,
    pub(crate) properties: Result<FileProperties, String>,
    pub(crate) contents: Option<FolderContents>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FolderContents {
    pub(crate) progress: DirProgress,
    pub(crate) done: bool,
    pub(crate) error: Option<std::io::ErrorKind>,
}

/// The app's own copy/cut clipboard; the OS clipboard holds text, not files.
#[derive(Clone)]
pub(crate) struct Clip {
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) cut: bool,
}

impl Clip {
    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.paths.iter().any(|clipped| clipped == path)
    }

    pub(crate) fn row_label(&self) -> &'static str {
        if self.cut { "Cut" } else { "Copied" }
    }

    pub(crate) fn status_summary(&self) -> String {
        let count = self.paths.len();
        let item = if count == 1 { "item" } else { "items" };
        let action = if self.cut { "cut" } else { "copied" };
        format!("{count} {item} {action}")
    }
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
    BatchRename {
        edit: TextEdit,
        targets: Vec<Entry>,
    },
    Link {
        kind: LinkKind,
        source: PathBuf,
        edit: TextEdit,
    },
    Delete(Vec<PathBuf>),
    Conflict(Vec<PathBuf>),
    OpLog,
    ResetSettings,
    OpenWith {
        path: PathBuf,
        targets: OpenTargets,
        edit: TextEdit,
        remember: bool,
    },
}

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
    pub(crate) open_infos: HashMap<OpenKey, OpenTargets>,
    pub(crate) open_overrides: HashMap<String, OpenChoice>,
    pub(crate) open_lookup: Latest<OpenLookup>,
    pub(crate) open_action: Latest<OpenEvent>,
    /// The editable address bar, focused and prefilled by `focus_address`.
    pub(crate) address: TextEdit,
    pub(crate) address_menu: Option<AddressMenu>,
    pub(crate) address_complete: Latest<AddressCompletion>,
    pub(crate) clip: Option<Clip>,
    pub(crate) menu: Option<Menu>,
    pub(crate) prompt: Option<Prompt>,
    pub(crate) properties: Option<PropertiesPanel>,
    pub(crate) alt_held: bool,
    pub(crate) alt_toggle_due: Option<f64>,
    pub(crate) contents: Latest<DirContents>,
    pub(crate) contents_rx: Option<Receiver<DirProgress>>,
    pub(crate) contents_cancel: Option<Arc<AtomicBool>>,
    pub(crate) op: Latest<OpDone>,
    pub(crate) op_pending: bool,
    pub(crate) op_progress: Option<OpProgress>,
    pub(crate) op_rx: Option<Receiver<OpProgress>>,
    pub(crate) op_cancel: Option<Arc<AtomicBool>>,
    pub(crate) op_cancelling: bool,
    pub(crate) op_log: Vec<OpIssue>,
    /// Paths an operation created: selected once the next listing shows them.
    pub(crate) select_after: Vec<PathBuf>,
    pub(crate) scan: Latest<Listing>,
    pub(crate) scan_error: Option<String>,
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
    pub(crate) fn active_error(&self) -> Option<&str> {
        self.error.as_deref().or(self.scan_error.as_deref())
    }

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
pub(crate) fn reload(s: &mut Fnav) {
    s.loading = true;
    s.scan_error = None;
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

fn row_sort_size(entry: &Entry, sizes: &HashMap<PathBuf, SizeState>) -> u64 {
    if entry.dir {
        sizes
            .get(&entry.path)
            .map_or(entry.size, |state| state.bytes)
    } else {
        entry.size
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
pub(crate) fn end_search(s: &mut Fnav) {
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
    s.open_lookup.set_waker(waker.clone());
    s.open_action.set_waker(waker.clone());
    s.activity.set_waker(waker.clone());
    s.contents.set_waker(waker.clone());
    s.op.set_waker(waker.clone());
    for slot in &mut s.stats {
        slot.latest.set_waker(waker.clone());
    }
    s.waker = Some(waker);
    refresh(s);
}

// ── Properties ──────────────────────────────────────────────────────────────────────────────

pub(crate) fn on_modifiers(s: &mut Fnav, mods: Mods, tx: &mut Tx) {
    if mods.alt && !s.alt_held {
        s.alt_held = true;
        let modal = s.prompt.is_some() || s.settings.is_some() || s.help_open;
        if !modal && s.page == Page::Folder && s.selected_entry().is_some() {
            s.alt_toggle_due = Some(tx.clock() + ALT_TOGGLE_DELAY.as_secs_f64());
            tx.wake_after(ALT_TOGGLE_DELAY);
        }
    } else if !mods.alt && s.alt_held {
        s.alt_held = false;
        s.alt_toggle_due = None;
    }
}

pub(crate) fn show_properties(s: &mut Fnav, path: &Path) {
    if s.page != Page::Folder {
        return;
    }
    if s.properties
        .as_ref()
        .is_some_and(|panel| panel.path == path)
    {
        return;
    }
    close_properties(s);
    let properties = files::file_properties(path);
    let is_folder = matches!(&properties, Ok(props) if props.kind == EntryKind::Folder);
    s.properties = Some(PropertiesPanel {
        path: path.to_path_buf(),
        properties,
        contents: is_folder.then(FolderContents::default),
    });
    if is_folder {
        start_contents(s, path.to_path_buf());
    }
}

pub(crate) fn close_properties(s: &mut Fnav) {
    s.properties = None;
    s.contents.cancel();
    if let Some(cancel) = s.contents_cancel.take() {
        cancel.store(true, Ordering::Relaxed);
    }
    s.contents_rx = None;
}

pub(crate) fn toggle_properties(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    let Some(path) = s.selected_entry().map(|entry| entry.path.clone()) else {
        return;
    };
    if s.properties
        .as_ref()
        .is_some_and(|panel| panel.path == path)
    {
        close_properties(s);
    } else {
        show_properties(s, &path);
    }
}

fn start_contents(s: &mut Fnav, path: PathBuf) {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let waker = s.waker.clone();
    s.contents_rx = Some(rx);
    s.contents_cancel = Some(Arc::clone(&cancel));
    s.contents
        .request((path, cancel, tx, waker), |(path, cancel, tx, waker)| {
            files::dir_contents(
                path,
                |progress| {
                    if tx.send(progress).is_ok()
                        && let Some(waker) = &waker
                    {
                        waker();
                    }
                },
                &cancel,
            )
        });
}

fn poll_properties(s: &mut Fnav, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let selected = (s.page == Page::Folder)
        .then(|| s.selected_entry().map(|entry| entry.path.clone()))
        .flatten();
    if let Some(due) = s.alt_toggle_due {
        if selected.is_none() {
            s.alt_toggle_due = None;
        } else if now >= due {
            s.alt_toggle_due = None;
            if s.prompt.is_none()
                && s.settings.is_none()
                && !s.help_open
                && let Some(path) = selected.clone()
            {
                if s.properties.is_some() {
                    close_properties(s);
                } else {
                    show_properties(s, &path);
                }
                changed = true;
            }
        } else {
            tx.wake_at(due);
        }
    }
    if s.properties.is_some() {
        match selected {
            Some(path) => {
                let panel = s.properties.as_ref().expect("a properties panel");
                if panel.path != path {
                    show_properties(s, &path);
                    changed = true;
                }
            }
            None => {
                close_properties(s);
                changed = true;
            }
        }
    }
    if let (Some(panel), Some(rx)) = (s.properties.as_mut(), s.contents_rx.as_ref())
        && let Some(contents) = panel.contents.as_mut()
    {
        for progress in rx.try_iter() {
            if contents.progress != progress {
                contents.progress = progress;
                changed = true;
            }
        }
    }
    let mut landed = false;
    if let Some(result) = s.contents.take()
        && let Some(panel) = s.properties.as_mut()
        && panel.path == result.path
        && let Some(contents) = panel.contents.as_mut()
    {
        let progress = DirProgress {
            items: result.items,
            bytes: result.bytes,
        };
        if contents.progress != progress {
            contents.progress = progress;
            changed = true;
        }
        if !contents.done {
            contents.done = true;
            changed = true;
        }
        if contents.error != result.error {
            contents.error = result.error;
            changed = true;
        }
        landed = true;
    }
    if landed {
        s.contents_rx = None;
        s.contents_cancel = None;
    }
    changed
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
    s.scan_error = listing.error;
    s.loading = false;
    if !s.select_after.is_empty() {
        let paths = std::mem::take(&mut s.select_after);
        let present = {
            let rows = s.rows();
            paths
                .into_iter()
                .filter(|path| rows.iter().any(|entry| &entry.path == path))
                .collect()
        };
        s.selected.replace(present);
    }
    true
}

pub(crate) fn apply_op_progress(s: &mut Fnav, progress: OpProgress) -> bool {
    s.op_progress = Some(progress);
    true
}

pub(crate) fn cancel_op(s: &mut Fnav) {
    if !s.op_pending || s.op_cancelling {
        return;
    }
    if let Some(cancel) = &s.op_cancel {
        cancel.store(true, Ordering::Relaxed);
    }
    s.op_cancelling = true;
}

fn drain_op_progress(s: &mut Fnav) -> bool {
    let mut changed = false;
    while let Some(message) = s.op_rx.as_ref().map(Receiver::try_recv) {
        match message {
            Ok(progress) => changed |= apply_op_progress(s, progress),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
        }
    }
    changed
}

pub(crate) fn apply_op_done(s: &mut Fnav, done: OpDone) {
    let OpDone {
        select,
        error,
        cut,
        conflicts,
        cancelled,
        issues,
    } = done;
    s.op_pending = false;
    s.op_cancelling = false;
    s.op_progress = None;
    s.op_rx = None;
    s.op_cancel = None;
    s.op_log.extend(issues);
    if s.op_log.len() > OP_LOG_LIMIT {
        let excess = s.op_log.len() - OP_LOG_LIMIT;
        s.op_log.drain(..excess);
    }
    s.select_after = select;
    if let Some(error) = error {
        s.error = Some(error);
    } else if cancelled {
        s.error = Some("Operation cancelled".into());
    } else if !conflicts.is_empty() {
        s.prompt = Some(Prompt::Conflict(conflicts));
    } else if cut {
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

pub(crate) fn apply_open_lookup(s: &mut Fnav, lookup: OpenLookup) -> bool {
    s.open_infos.insert(lookup.key, lookup.targets);
    true
}

pub(crate) fn open_chooser(s: &mut Fnav, path: PathBuf, targets: OpenTargets) {
    let remember =
        opener::extension_key(&path).is_some_and(|ext| s.open_overrides.contains_key(&ext));
    let mut edit = TextEdit::new("");
    edit.focused = true;
    s.prompt = Some(Prompt::OpenWith {
        path,
        targets,
        edit,
        remember,
    });
}

pub(crate) fn promote_default(s: &mut Fnav, mime: &str, app: &DesktopApp) -> bool {
    let mut changed = false;
    for targets in s.open_infos.values_mut() {
        if targets.mime.as_deref() == Some(mime) {
            opener::promote_default(targets, app);
            changed = true;
        }
    }
    if let Some(Prompt::OpenWith { targets, .. }) = s.prompt.as_mut()
        && targets.mime.as_deref() == Some(mime)
    {
        opener::promote_default(targets, app);
        changed = true;
    }
    changed
}

pub(crate) fn apply_open_event(s: &mut Fnav, event: OpenEvent) -> bool {
    match event {
        OpenEvent::Failure(failure) => {
            s.error = Some(failure.to_string());
        }
        OpenEvent::Choose { path, targets } => {
            s.open_infos
                .insert(opener::open_info_key(&path), targets.clone());
            open_chooser(s, path, targets);
        }
        OpenEvent::DefaultSet { mime, app } => {
            promote_default(s, &mime, &app);
        }
        OpenEvent::DefaultFailed(message) => {
            s.error = Some(message);
        }
    }
    true
}

pub(crate) fn poll(s: &mut Fnav, now: f64, tx: &mut Tx) -> bool {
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

    changed |= drain_op_progress(s);
    if let Some(done) = s.op.take() {
        drain_op_progress(s);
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

    if let Some(lookup) = s.open_lookup.take() {
        changed |= apply_open_lookup(s, lookup);
    }

    if let Some(event) = s.open_action.take() {
        changed |= apply_open_event(s, event);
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

    changed |= poll_properties(s, now, tx);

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
