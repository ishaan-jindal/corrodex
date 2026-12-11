//! Application state and the frame lifecycle: the open folder, its listing, and the two
//! latest-wins workers.

use std::path::{Path, PathBuf};

use rune::{Latest, TextEdit, Tx, Waker};

use crate::files::{self, DirStats, Entry, Listing, OpDone};

/// The app's own copy/cut clipboard; the OS clipboard holds text, not files.
#[derive(Clone)]
pub(crate) struct Clip {
    pub(crate) path: PathBuf,
    pub(crate) cut: bool,
}

/// An open context menu: a row's actions, or the empty-space actions, at a window point.
pub(crate) struct Menu {
    pub(crate) target: Option<PathBuf>,
    pub(crate) x: f32,
    pub(crate) y: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PromptKind {
    NewFolder,
    Rename,
    Delete,
}

/// One modal: a name to type, or a permanent delete to confirm.
pub(crate) struct Prompt {
    pub(crate) kind: PromptKind,
    pub(crate) edit: TextEdit,
    pub(crate) target: Option<PathBuf>,
    pub(crate) name: String,
    /// The number of items the target holds, when it is a folder already counted.
    pub(crate) items: Option<u64>,
}

/// Which list the sidebar shows under the Recent/Frequent tabs.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SidebarTab {
    Recent,
    Frequent,
}

pub(crate) struct Fnav {
    pub(crate) dir: PathBuf,
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: Option<PathBuf>,
    /// The sidebar's shortcuts, resolved once at startup.
    pub(crate) places: Vec<(String, PathBuf)>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) show_hidden: bool,
    /// The filter field: its text narrows the listing, its focus routes typing to it.
    pub(crate) search: TextEdit,
    /// The editable address bar, focused and prefilled by `focus_address`.
    pub(crate) address: TextEdit,
    pub(crate) clip: Option<Clip>,
    pub(crate) menu: Option<Menu>,
    pub(crate) prompt: Option<Prompt>,
    pub(crate) op: Latest<OpDone>,
    pub(crate) op_pending: bool,
    pub(crate) select_after: Option<PathBuf>,
    pub(crate) scan: Latest<Listing>,
    /// Bumped per landed listing so the virtual list re-reads same-folder refreshes.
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
    pub(crate) stats: Latest<DirStats>,
    /// The folder the stats worker was last asked about.
    pub(crate) stats_for: Option<PathBuf>,
    pub(crate) dir_stats: Option<DirStats>,
}

impl Fnav {
    /// The indices of the entries the filter text matches, in listing order.
    pub(crate) fn visible_indices(&self) -> Vec<usize> {
        let query = self.search.text.to_lowercase();
        (0..self.entries.len())
            .filter(|&i| self.entries[i].name.to_lowercase().contains(&query))
            .collect()
    }

    /// The selected entry, when it is a folder.
    pub(crate) fn selected_dir(&self) -> Option<&Path> {
        let path = self.selected.as_deref()?;
        self.entries
            .iter()
            .find(|e| e.path == path && e.dir)
            .map(|e| e.path.as_path())
    }
}

/// A folder argument as an absolute path, so going up always has a real parent: `.` and
/// relative names resolve against the current folder.
pub(crate) fn absolute(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(&path).unwrap_or(path)
}

/// A typed address as a path: `~` and `~/…` (or `~\…`) expand against `home`, and a relative
/// path resolves against `base`, the folder it was typed in.
pub(crate) fn resolve_path(raw: &str, base: &Path, home: &Path) -> PathBuf {
    let raw = raw.trim();
    let path = match raw.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with('/') || rest.starts_with('\\') => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(raw),
    };
    if path.is_absolute() {
        path
    } else {
        base.join(path)
    }
}

fn start_dir() -> PathBuf {
    if let Some(arg) = rune::extra_args().first() {
        let path = absolute(PathBuf::from(arg));
        if path.is_dir() {
            return path;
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
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub(crate) fn init() -> Fnav {
    let dir = start_dir();
    Fnav {
        address: TextEdit::new(dir.display().to_string()),
        dir,
        entries: Vec::new(),
        selected: None,
        places: places(),
        error: None,
        loading: true,
        show_hidden: false,
        search: TextEdit::default(),
        clip: None,
        menu: None,
        prompt: None,
        op: Latest::default(),
        op_pending: false,
        select_after: None,
        scan: Latest::default(),
        revision: 0,
        back: Vec::new(),
        forward: Vec::new(),
        pinned: Vec::new(),
        recent: Vec::new(),
        visits: Vec::new(),
        sidebar_tab: SidebarTab::Recent,
        stats: Latest::default(),
        stats_for: None,
        dir_stats: None,
    }
}

pub(crate) fn refresh(s: &mut Fnav) {
    s.loading = true;
    s.error = None;
    let request = (s.dir.clone(), s.show_hidden);
    s.scan
        .request(request, |(dir, hidden)| files::scan(dir, hidden));
}

/// Opens a folder without touching the history, as a history move or a landing scene does.
fn set_dir(s: &mut Fnav, dir: PathBuf) {
    s.dir = dir;
    s.address.text = s.dir.display().to_string();
    s.entries.clear();
    s.selected = None;
    s.menu = None;
    s.dir_stats = None;
    refresh(s);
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

// ── Lifecycle ────────────────────────────────────────────────────────────────────────────────

pub(crate) fn setup(s: &mut Fnav, waker: Waker) {
    s.scan.set_waker(waker.clone());
    s.stats.set_waker(waker);
    refresh(s);
}

/// Lands a finished scan; a listing for a folder the app already left is dropped untouched.
pub(crate) fn apply_listing(s: &mut Fnav, listing: Listing) -> bool {
    if listing.dir != s.dir {
        return false;
    }
    s.revision = s.revision.wrapping_add(1);
    s.entries = listing.entries;
    s.error = listing.error;
    s.loading = false;
    if let Some(path) = s.select_after.take() {
        s.selected = s.entries.iter().any(|e| e.path == path).then_some(path);
    } else if let Some(selected) = &s.selected {
        if !s.entries.iter().any(|e| &e.path == selected) {
            s.selected = None;
        }
    }
    true
}

/// Lands a finished operation; errors keep the clipboard and report, successes land the selection
/// and clear a used cut. True when the folder needs a refresh.
pub(crate) fn apply_op_done(s: &mut Fnav, done: OpDone) -> bool {
    s.op_pending = false;
    if let Some(error) = done.error {
        s.error = Some(error);
        return false;
    }
    if done.cut {
        s.clip = None;
    }
    s.select_after = done.select;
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

    if let Some(done) = s.op.take() {
        if apply_op_done(s, done) {
            refresh(s);
        }
        changed = true;
    }

    // A selection the filter hides is cleared, so it never acts on an invisible row.
    let visible = s.visible_indices();
    if s.selected
        .as_ref()
        .is_some_and(|selected| !visible.iter().any(|&i| &s.entries[i].path == selected))
    {
        s.selected = None;
        changed = true;
    }

    // The selected folder's size is counted off the UI thread, once per selection.
    if let Some(stats) = s.stats.take() {
        if s.selected.as_deref() == Some(stats.path.as_path()) {
            s.dir_stats = Some(stats);
            changed = true;
        }
    }
    let want = s.selected_dir().map(Path::to_path_buf);
    if want != s.stats_for {
        s.stats_for = want.clone();
        s.dir_stats = None;
        if let Some(path) = want {
            s.stats.request(path, files::dir_stats);
        }
    }

    if changed {
        tx.instant();
    }
    changed
}

pub(crate) fn scene_files(s: &mut Fnav) {
    s.dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    s.address.text = s.dir.display().to_string();
    apply_listing(s, files::scan(s.dir.clone(), s.show_hidden));
    s.selected = s.entries.first().map(|e| e.path.clone());
    if let Some(path) = s.selected_dir().map(Path::to_path_buf) {
        s.stats_for = Some(path.clone());
        s.dir_stats = Some(files::dir_stats(path));
    }

    // Demo data for the headless scene: real folders, so every click in it still works.
    s.pinned = vec![s.dir.clone()];
    s.recent = [home().join("Downloads"), home().join("Dev")]
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    s.visits = s.recent.iter().map(|path| (path.clone(), 3)).collect();
}
