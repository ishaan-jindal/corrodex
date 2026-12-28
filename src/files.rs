//! The filesystem side: scanning a folder, searching below it, and the file operations.

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::Watcher;

use crate::fuzzy;

/// One folder item, as the scanner found it.
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
}

/// One entry for `path`, with its metadata read once.
fn entry(path: PathBuf, name: String, meta: Option<fs::Metadata>) -> Entry {
    Entry {
        name,
        path,
        dir: meta.as_ref().is_some_and(|m| m.is_dir()),
        size: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta.as_ref().and_then(|m| m.modified().ok()),
        created: meta.as_ref().and_then(|m| m.created().ok()),
    }
}

/// Natural, case-insensitive name order: `file2` before `file10`, `alpha` before `Beta`.
/// Digit runs compare as numbers, everything else lowercased.
pub fn name_cmp(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return ascii_name_cmp(a.as_bytes(), b.as_bytes());
    }
    let a: Vec<char> = a.chars().flat_map(char::to_lowercase).collect();
    let b: Vec<char> = b.chars().flat_map(char::to_lowercase).collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (start_i, start_j) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            // Leading zeros don't change the number: `file02` equals `file2`.
            let x = &a[start_i..i];
            let y = &b[start_j..j];
            let x = &x[x.iter().position(|c| *c != '0').unwrap_or(x.len())..];
            let y = &y[y.iter().position(|c| *c != '0').unwrap_or(y.len())..];
            let ord = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if ord != Ordering::Equal {
                return ord;
            }
        } else if a[i] != b[j] {
            return a[i].cmp(&b[j]);
        } else {
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

fn ascii_name_cmp(a: &[u8], b: &[u8]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (start_i, start_j) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let x = &a[start_i..i];
            let y = &b[start_j..j];
            let x = &x[x.iter().position(|c| *c != b'0').unwrap_or(x.len())..];
            let y = &y[y.iter().position(|c| *c != b'0').unwrap_or(y.len())..];
            let ord = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let x = a[i].to_ascii_lowercase();
            let y = b[j].to_ascii_lowercase();
            if x != y {
                return x.cmp(&y);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// What the list is ordered by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum SortKey {
    #[default]
    Name,
    Modified,
    Size,
    Created,
}

impl SortKey {
    /// The next key in the cycle the keybinding walks.
    pub(crate) fn next(self) -> SortKey {
        match self {
            SortKey::Name => SortKey::Modified,
            SortKey::Modified => SortKey::Size,
            SortKey::Size => SortKey::Created,
            SortKey::Created => SortKey::Name,
        }
    }

    /// Ascending for names; the useful end first for time and size: newest and biggest.
    pub(crate) fn default_dir(self) -> SortDir {
        match self {
            SortKey::Name => SortDir::Asc,
            _ => SortDir::Desc,
        }
    }

    /// The key as the status bar names it.
    pub(crate) fn label(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Modified => "modified",
            SortKey::Size => "size",
            SortKey::Created => "created",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<SortKey> {
        Some(match name {
            "name" => SortKey::Name,
            "modified" => SortKey::Modified,
            "size" => SortKey::Size,
            "created" => SortKey::Created,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum SortDir {
    #[default]
    Asc,
    Desc,
}

impl SortDir {
    pub(crate) fn flip(self) -> SortDir {
        match self {
            SortDir::Asc => SortDir::Desc,
            SortDir::Desc => SortDir::Asc,
        }
    }
}

/// The list order: the key, its direction, and whether folders stay grouped on top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sort {
    pub(crate) key: SortKey,
    pub(crate) dir: SortDir,
    pub(crate) folders_first: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort {
            key: SortKey::Name,
            dir: SortDir::Asc,
            folders_first: true,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SortSize {
    Known(u64),
    Pending(u64),
}

impl SortSize {
    fn bytes(self) -> u64 {
        match self {
            SortSize::Known(bytes) | SortSize::Pending(bytes) => bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SizeResolution {
    Metadata,
    Counted,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SortOrder {
    pub(crate) sort: Sort,
    pub(crate) sizes: SizeResolution,
}

impl SortOrder {
    pub(crate) fn from_worker(sort: Sort) -> Self {
        Self::new(sort, false)
    }

    fn new(sort: Sort, counted: bool) -> Self {
        Self {
            sort,
            sizes: if counted {
                SizeResolution::Counted
            } else {
                SizeResolution::Metadata
            },
        }
    }

    pub(crate) fn is_current_for(self, sort: Sort) -> bool {
        self.sort == sort && (sort.key != SortKey::Size || self.sizes == SizeResolution::Counted)
    }
}

impl Sort {
    /// Orders entries in place; the name breaks every tie so equal keys never shuffle.
    pub(crate) fn apply(&self, entries: &mut [Entry]) {
        self.apply_with(entries, |entry| SortSize::Known(entry.size));
    }

    pub(crate) fn apply_with(&self, entries: &mut [Entry], size: impl Fn(&Entry) -> SortSize) {
        entries.sort_by(|a, b| self.cmp(a, b, &size));
    }

    fn cmp(&self, a: &Entry, b: &Entry, size: &impl Fn(&Entry) -> SortSize) -> Ordering {
        let group = if self.folders_first {
            b.dir.cmp(&a.dir)
        } else {
            Ordering::Equal
        };
        let key = match self.key {
            SortKey::Name => name_cmp(&a.name, &b.name),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Size => size(a).bytes().cmp(&size(b).bytes()),
            SortKey::Created => a.created.cmp(&b.created),
        };
        let key = match self.dir {
            SortDir::Asc => key,
            SortDir::Desc => key.reverse(),
        };
        group.then(key).then_with(|| name_cmp(&a.name, &b.name))
    }
}

/// What a scan of one folder answers.
pub struct Listing {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub error: Option<String>,
    pub order: SortOrder,
}

pub fn scan_sorted(dir: PathBuf, show_hidden: bool, sort: &Sort) -> Listing {
    let mut entries = Vec::new();
    let mut error = None;
    match fs::read_dir(&dir) {
        Ok(items) => {
            for item in items.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                if !show_hidden && name.starts_with('.') {
                    continue;
                }
                let path = item.path();
                let meta = match item.file_type() {
                    Ok(kind) if kind.is_symlink() => fs::metadata(&path).ok(),
                    Ok(_) => item.metadata().ok(),
                    Err(_) => fs::metadata(&path).ok(),
                };
                entries.push(entry(path, name, meta));
            }
        }
        Err(e) => error = Some(format!("Can't read {}: {e}", dir.display())),
    }
    sort.apply(&mut entries);
    Listing {
        dir,
        entries,
        error,
        order: SortOrder::from_worker(*sort),
    }
}

/// What a folder holds: the entries directly inside it, and the bytes of every file below.
pub struct DirStats {
    pub path: PathBuf,
    /// Entries directly inside the folder, not the folders' own contents.
    pub items: u64,
    /// Every file byte below the folder, counted recursively.
    pub bytes: u64,
    /// Why the folder itself couldn't be read, when it couldn't; the counts are then zero.
    pub error: Option<io::ErrorKind>,
}

/// Counts a folder's contents off the UI thread. Symlinks are counted but never followed, so a
/// link cycle can't spin the walk forever.
pub fn dir_stats(path: PathBuf) -> DirStats {
    let mut items = 0;
    let mut bytes = 0;
    let error = match fs::read_dir(&path) {
        Ok(read) => {
            for item in read.flatten() {
                items += 1;
                let Ok(kind) = item.file_type() else { continue };
                if kind.is_dir() {
                    walk(&item.path(), &mut bytes);
                } else if kind.is_file() {
                    bytes += item.metadata().map_or(0, |m| m.len());
                }
            }
            None
        }
        Err(e) => Some(e.kind()),
    };
    DirStats {
        path,
        items,
        bytes,
        error,
    }
}

/// Adds the bytes of every file below `dir`; folders are entered but not counted.
fn walk(dir: &Path, bytes: &mut u64) {
    let Ok(read) = fs::read_dir(dir) else { return };
    for item in read.flatten() {
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_dir() {
            walk(&item.path(), bytes);
        } else if kind.is_file() {
            *bytes += item.metadata().map_or(0, |m| m.len());
        }
    }
}

/// The most hits one search returns: enough for the list, and a bound on a walk of a huge tree.
const FIND_LIMIT: usize = 200;

/// Searches below `root` for names fuzzy-matching `query`, best matches first. Hidden entries
/// are skipped unless `show_hidden`, symlinked folders are matched but never entered (so a link
/// cycle can't loop the walk), and the walk stops once it has `FIND_LIMIT` hits.
pub fn find(root: PathBuf, query: &str, show_hidden: bool) -> Vec<Entry> {
    let mut hits: Vec<(i32, Entry)> = Vec::new();
    let mut stack = vec![root];
    'walk: while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            let raw_name = item.file_name();
            let name = raw_name.to_string_lossy();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(kind) = item.file_type() else { continue };
            let score = fuzzy::score(query, &name);
            let Some(score) = score else {
                if kind.is_dir() {
                    stack.push(item.path());
                }
                continue;
            };
            let path = item.path();
            if kind.is_dir() {
                stack.push(path.clone());
            }
            let meta = fs::metadata(&path).ok();
            hits.push((score, entry(path, name.into_owned(), meta)));
            if hits.len() == FIND_LIMIT {
                break 'walk;
            }
        }
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| name_cmp(&a.1.name, &b.1.name))
            .then_with(|| a.1.path.cmp(&b.1.path))
    });
    hits.into_iter().map(|(_, entry)| entry).collect()
}

/// What changed in a folder since the user last left it, bounded so a huge tree stays cheap.
/// Paths are relative to the folder, joined with `/`, and sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderActivity {
    pub path: PathBuf,
    pub changed: Vec<String>,
    pub new: Vec<String>,
    pub error: Option<String>,
}

const ACTIVITY_FILE_LIMIT: usize = 500;
const ACTIVITY_DEPTH: usize = 4;

/// Compares file times below `root` with the last visit. Hidden entries are skipped unless
/// enabled, symlinked folders are never followed, and the walk stops at a fixed file budget and
/// depth.
pub fn folder_activity(root: PathBuf, last_visit_secs: u64, show_hidden: bool) -> FolderActivity {
    let mut activity = FolderActivity {
        path: root.clone(),
        changed: Vec::new(),
        new: Vec::new(),
        error: None,
    };
    if last_visit_secs == 0 {
        return activity;
    }
    let threshold = UNIX_EPOCH + Duration::from_secs(last_visit_secs);
    let mut scanned = 0usize;
    let mut stack = vec![(root, String::new(), 0usize)];
    let mut root_read = true;
    'walk: while let Some((dir, prefix, depth)) = stack.pop() {
        let read = match fs::read_dir(&dir) {
            Ok(read) => read,
            Err(error) => {
                if root_read && activity.error.is_none() && dir == activity.path {
                    activity.error = Some(error.to_string());
                }
                continue;
            }
        };
        root_read = false;
        for item in read.flatten() {
            if scanned >= ACTIVITY_FILE_LIMIT {
                break 'walk;
            }
            let name = item.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(kind) = item.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if kind.is_dir() {
                if depth + 1 < ACTIVITY_DEPTH {
                    stack.push((item.path(), relative, depth + 1));
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            scanned += 1;
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let modified = meta.modified().ok();
            let created = meta.created().ok().or(modified);
            if created.is_some_and(|time| time > threshold) {
                activity.new.push(relative);
            } else if modified.is_some_and(|time| time > threshold) {
                activity.changed.push(relative);
            }
            if scanned >= ACTIVITY_FILE_LIMIT {
                break 'walk;
            }
        }
    }
    activity.changed.sort();
    activity.new.sort();
    activity
}

/// Reads activity for a batch of folders in request order.
pub fn folder_activities(requests: Vec<(PathBuf, u64)>, show_hidden: bool) -> Vec<FolderActivity> {
    requests
        .into_iter()
        .map(|(path, last_visit)| folder_activity(path, last_visit, show_hidden))
        .collect()
}

/// A typed address as a path: `~` and `~/…` (or `~\…`) expand against `home`, and a relative
/// path resolves against `base`, the folder it was typed in.
pub fn resolve_path(raw: &str, base: &Path, home: &Path) -> PathBuf {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressCandidate {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressCompletion {
    pub typed: String,
    pub replace_from: usize,
    pub candidates: Vec<AddressCandidate>,
}

const ADDRESS_LIMIT: usize = 50;

fn is_separator(c: char) -> bool {
    c == std::path::MAIN_SEPARATOR || (cfg!(windows) && c == '/')
}

/// Lists the matching children of the deepest existing directory named by `typed`, keeping the
/// typed style (`~/…`, relative, absolute) through `replace_from`.
pub fn complete_address(typed: &str, base: &Path, home: &Path) -> AddressCompletion {
    let mut root = base.to_path_buf();
    let mut body_start = 0usize;
    if let Some(rest) = typed.strip_prefix('~') {
        if rest.is_empty() || rest.chars().next().is_some_and(is_separator) {
            root = home.to_path_buf();
            body_start = 1;
        }
    } else if typed.starts_with(is_separator) {
        root = PathBuf::from(std::path::MAIN_SEPARATOR.to_string());
    }

    let mut segments: Vec<(usize, &str)> = Vec::new();
    let mut trailing_sep = false;
    let mut i = body_start;
    while i < typed.len() {
        let c = typed[i..].chars().next().expect("char boundary");
        if is_separator(c) {
            i += c.len_utf8();
            trailing_sep = true;
            continue;
        }
        trailing_sep = false;
        let start = i;
        while i < typed.len() {
            let c = typed[i..].chars().next().expect("char boundary");
            if is_separator(c) {
                break;
            }
            i += c.len_utf8();
        }
        segments.push((start, &typed[start..i]));
    }

    let (directory, partial, replace_from) = if typed.is_empty() {
        (root, "", 0)
    } else if typed == "~" {
        (root, "", 1)
    } else if trailing_sep {
        let mut dir = root;
        let mut missing = None;
        for &(start, segment) in &segments {
            let next = dir.join(segment);
            if next.is_dir() {
                dir = next;
            } else {
                missing = Some((segment, start));
                break;
            }
        }
        match missing {
            Some((segment, start)) => (dir, segment, start),
            None => (dir, "", typed.len()),
        }
    } else if let Some(&(last_start, last)) = segments.last() {
        let mut dir = root;
        let mut missing = None;
        for &(start, segment) in &segments[..segments.len() - 1] {
            let next = dir.join(segment);
            if next.is_dir() {
                dir = next;
            } else {
                missing = Some((segment, start));
                break;
            }
        }
        match missing {
            Some((segment, start)) => (dir, segment, start),
            None => (dir, last, last_start),
        }
    } else {
        (root, "", typed.len())
    };

    let mut scored: Vec<(i32, AddressCandidate)> = Vec::new();
    if let Ok(read) = fs::read_dir(&directory) {
        for item in read.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && !partial.starts_with('.') {
                continue;
            }
            let Some(score) = fuzzy::score(partial, &name) else {
                continue;
            };
            let path = item.path();
            let meta = match item.file_type() {
                Ok(kind) if kind.is_symlink() => fs::metadata(&path).ok(),
                Ok(_) => item.metadata().ok(),
                Err(_) => fs::metadata(&path).ok(),
            };
            scored.push((
                score,
                AddressCandidate {
                    name,
                    path,
                    dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                },
            ));
        }
    }
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| name_cmp(&a.1.name, &b.1.name))
            .then_with(|| a.1.path.cmp(&b.1.path))
    });
    scored.truncate(ADDRESS_LIMIT);
    AddressCompletion {
        typed: typed.to_owned(),
        replace_from,
        candidates: scored.into_iter().map(|(_, candidate)| candidate).collect(),
    }
}

/// A name typed for a new or renamed item, or `None` when it can't be a file name.
pub fn clean_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let bad =
        name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\');
    (!bad).then(|| name.to_owned())
}

/// What a paste does when a destination already exists.
#[derive(Clone, Copy, PartialEq)]
pub enum Conflict {
    /// Paste nothing and report every clashing destination, so the user can choose.
    Ask,
    /// Replace the existing item, file or folder, without merging.
    Overwrite,
    /// Leave the existing item and paste the rest.
    Skip,
    /// Land under the next free name, `name (1).ext`, `name (2).ext`, and so on.
    KeepBoth,
}

/// How long a burst of folder events settles before one change is reported.
const SETTLE: Duration = Duration::from_millis(200);

/// A watched folder: dropping it stops the watch.
pub struct Watch {
    /// The folder watched, so navigation restarts the watch only when it has to.
    pub dir: PathBuf,
    changed: Receiver<()>,
    /// Stopping the watcher closes the event channel, which ends the settling thread.
    _watcher: notify::RecommendedWatcher,
}

impl Watch {
    /// Whether the folder changed since the last check, draining every pending signal.
    pub fn changed(&mut self) -> bool {
        let mut changed = false;
        while self.changed.try_recv().is_ok() {
            changed = true;
        }
        changed
    }
}

/// Watches `dir`'s direct entries. `wake` runs once per settled burst of changes, to wake the
/// UI thread for the next poll.
pub fn watch(dir: PathBuf, wake: impl Fn() + Send + 'static) -> notify::Result<Watch> {
    let (raw_tx, raw_rx) = mpsc::channel();
    let mut watcher = notify::RecommendedWatcher::new(
        move |event: notify::Result<notify::Event>| {
            // An error event means the folder may be gone; the next scan reports it properly.
            if event.is_ok() {
                let _ = raw_tx.send(());
            }
        },
        notify::Config::default().with_event_kinds(notify::EventKindMask::CORE),
    )?;
    watcher.watch(&dir, notify::RecursiveMode::NonRecursive)?;

    let (tx, changed) = mpsc::channel();
    std::thread::spawn(move || {
        while raw_rx.recv().is_ok() {
            // Hold the signal until the burst is quiet, so a build or a bulk copy scans once.
            while raw_rx.recv_timeout(SETTLE).is_ok() {}
            if tx.send(()).is_err() {
                break;
            }
            wake();
        }
    });

    Ok(Watch {
        dir,
        changed,
        _watcher: watcher,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Symbolic,
    Hard,
}

/// One file operation, run off the UI thread.
pub enum Op {
    NewFolder {
        dir: PathBuf,
        name: String,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    Link {
        from: PathBuf,
        to: PathBuf,
        kind: LinkKind,
    },
    Delete {
        paths: Vec<PathBuf>,
    },
    Paste {
        from: Vec<PathBuf>,
        dir: PathBuf,
        cut: bool,
        on_conflict: Conflict,
    },
}

/// What an operation left behind: what to select, or why it failed.
pub struct OpDone {
    pub select: Vec<PathBuf>,
    pub error: Option<String>,
    /// A cut's move succeeded, so the app's clipboard should be cleared.
    pub cut: bool,
    /// Destinations an asking paste found already taken; it pasted nothing.
    pub conflicts: Vec<PathBuf>,
}

pub fn run_op(op: Op) -> OpDone {
    let cut = matches!(&op, Op::Paste { cut: true, .. });
    let done = |select, error| OpDone {
        select,
        error,
        cut,
        conflicts: Vec::new(),
    };
    match op {
        Op::NewFolder { dir, name } => {
            let path = dir.join(&name);
            match fs::create_dir(&path) {
                Ok(()) => done(vec![path], None),
                Err(e) => done(
                    Vec::new(),
                    Some(format!("Can't create {}: {e}", path.display())),
                ),
            }
        }
        Op::Rename { from, to } => {
            if exists(&to) {
                done(Vec::new(), Some(format!("{} already exists", to.display())))
            } else {
                match fs::rename(&from, &to) {
                    Ok(()) => done(vec![to], None),
                    Err(e) => done(
                        Vec::new(),
                        Some(format!("Can't rename {}: {e}", from.display())),
                    ),
                }
            }
        }
        Op::Link { from, to, kind } => {
            if exists(&to) {
                done(Vec::new(), Some(format!("{} already exists", to.display())))
            } else if let Err(e) = fs::symlink_metadata(&from) {
                done(
                    Vec::new(),
                    Some(format!("Can't create link {}: {e}", from.display())),
                )
            } else {
                let result = match kind {
                    LinkKind::Symbolic => symbolic_link(&from, &to),
                    LinkKind::Hard => fs::hard_link(&from, &to),
                };
                match result {
                    Ok(()) => done(vec![to], None),
                    Err(e) => done(
                        Vec::new(),
                        Some(format!("Can't create link {}: {e}", to.display())),
                    ),
                }
            }
        }
        Op::Delete { paths } => {
            let mut error = None;
            for path in paths {
                if let Err(e) = remove(&path) {
                    error = Some(format!("Can't delete {}: {e}", path.display()));
                    break;
                }
            }
            done(Vec::new(), error)
        }
        Op::Paste {
            from,
            dir,
            cut,
            on_conflict,
        } => {
            // Ask checks every destination first: one clash holds the whole paste back, so
            // nothing lands until the user has chosen.
            if on_conflict == Conflict::Ask {
                let conflicts = taken_destinations(&from, &dir);
                if !conflicts.is_empty() {
                    return OpDone {
                        select: Vec::new(),
                        error: None,
                        cut,
                        conflicts,
                    };
                }
            }
            // Stops at the first failure; what already landed is still selected and refreshed.
            let mut select = Vec::new();
            let mut error = None;
            for path in from {
                match paste_one(&path, &dir, cut, on_conflict) {
                    Ok(Some(to)) => select.push(to),
                    Ok(None) => {}
                    Err(e) => {
                        error = Some(e);
                        break;
                    }
                }
            }
            done(select, error)
        }
    }
}

fn taken_destinations(from: &[PathBuf], dir: &Path) -> Vec<PathBuf> {
    let mut planned: Vec<PathBuf> = Vec::new();
    let mut taken: Vec<PathBuf> = Vec::new();
    for path in from {
        let Some(to) = paste_target(path, dir).filter(|to| !to.starts_with(path)) else {
            continue;
        };
        if (exists(&to) || planned.contains(&to)) && !taken.contains(&to) {
            taken.push(to.clone());
        }
        planned.push(to);
    }
    taken
}

fn paste_target(from: &Path, dir: &Path) -> Option<PathBuf> {
    Some(dir.join(from.file_name()?))
}

fn paste_one(
    from: &Path,
    dir: &Path,
    cut: bool,
    on_conflict: Conflict,
) -> Result<Option<PathBuf>, String> {
    let Some(to) = paste_target(from, dir) else {
        return Err("This item can't be pasted here".into());
    };
    if to == from {
        Err("Already in this folder".into())
    } else if to.starts_with(from) {
        Err("Can't paste a folder into itself".into())
    } else if exists(&to) {
        match on_conflict {
            Conflict::Ask => Err(format!("{} already exists", to.display())),
            Conflict::Skip => Ok(None),
            Conflict::Overwrite => {
                // Hold the old item aside until its replacement lands: a failed paste must not
                // lose it. The aside name is a free sibling, so the rename can't clobber anything.
                let aside = free_name(&to, from.is_dir());
                fs::rename(&to, &aside)
                    .map_err(|e| format!("Can't replace {}: {e}", to.display()))?;
                match paste(from, &to, cut) {
                    Ok(pasted) => {
                        let _ = remove(&aside);
                        Ok(Some(pasted))
                    }
                    Err(e) => {
                        if fs::rename(&aside, &to).is_err() {
                            return Err(format!("{e}; the old item is at {}", aside.display()));
                        }
                        Err(e)
                    }
                }
            }
            Conflict::KeepBoth => {
                let to = free_name(&to, from.is_dir());
                paste(from, &to, cut).map(Some)
            }
        }
    } else {
        paste(from, &to, cut).map(Some)
    }
}

fn paste(from: &Path, to: &Path, cut: bool) -> Result<PathBuf, String> {
    if cut {
        move_path(from, to)
            .map(|_| to.to_path_buf())
            .map_err(|e| format!("Can't move {}: {e}", from.display()))
    } else {
        copy_path(from, to)
            .map(|_| to.to_path_buf())
            .map_err(|e| format!("Can't copy {}: {e}", from.display()))
    }
}

fn free_name(path: &Path, folder: bool) -> PathBuf {
    let Some(name) = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
    else {
        return path.to_path_buf();
    };
    let dir = path.parent().unwrap_or(Path::new(""));
    let split = match name.rfind('.') {
        Some(dot) if !folder && dot > 0 => Some(dot),
        _ => None,
    };
    let (stem, ext) = match split {
        Some(dot) => (&name[..dot], &name[dot..]),
        None => (name.as_str(), ""),
    };
    let mut candidate = path.to_path_buf();
    let mut n = 0;
    while exists(&candidate) {
        n += 1;
        candidate = dir.join(format!("{stem} ({n}){ext}"));
    }
    candidate
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

#[cfg(unix)]
fn symbolic_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(from, to)
}

#[cfg(windows)]
fn symbolic_link(from: &Path, to: &Path) -> io::Result<()> {
    if fs::metadata(from).is_ok_and(|meta| meta.is_dir()) {
        std::os::windows::fs::symlink_dir(from, to)
    } else {
        std::os::windows::fs::symlink_file(from, to)
    }
}

fn remove(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Rename, falling back to a copy and delete when the two paths are on different filesystems.
fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            copy_path(from, to)?;
            remove(from)
        }
        Err(e) => Err(e),
    }
}

/// Recursive copy. Symlinks are followed, as `fs::copy` does; a failed copy removes its partial
/// destination.
fn copy_path(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::metadata(from)?;
    if meta.is_dir() {
        let result = (|| {
            fs::create_dir(to)?;
            for item in fs::read_dir(from)? {
                let item = item?;
                copy_path(&item.path(), &to.join(item.file_name()))?;
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(to);
        }
        result
    } else {
        let result = fs::copy(from, to).map(|_| ());
        if result.is_err() {
            let _ = fs::remove_file(to);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(dir: PathBuf, show_hidden: bool) -> Listing {
        scan_sorted(dir, show_hidden, &Sort::default())
    }

    /// alpha/ (folder), Beta/ (folder), b.txt (5 bytes), .hidden.
    fn temp_tree(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("corrodex-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("alpha")).unwrap();
        fs::create_dir_all(dir.join("Beta")).unwrap();
        fs::write(dir.join("b.txt"), b"hello").unwrap();
        fs::write(dir.join(".hidden"), b"x").unwrap();
        dir
    }

    #[test]
    fn scan_puts_folders_first_and_hides_dotfiles() {
        let dir = temp_tree("scan");
        let listing = scan(dir.clone(), false);
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Beta", "b.txt"]);
        assert!(listing.entries[0].dir && listing.entries[1].dir && !listing.entries[2].dir);
        assert_eq!(listing.entries[2].size, 5);
        assert!(listing.error.is_none());
        assert!(
            scan(dir.clone(), true)
                .entries
                .iter()
                .any(|e| e.name == ".hidden")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn scan_keeps_a_symlinked_folder_flagged_as_a_folder() {
        let dir = temp_tree("scan-link");
        std::os::unix::fs::symlink(dir.join("alpha"), dir.join("link")).unwrap();

        let listing = scan(dir.clone(), false);
        let link = listing
            .entries
            .iter()
            .find(|entry| entry.name == "link")
            .expect("the link is listed");
        assert!(link.dir);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scan_sorted_orders_once_for_the_requested_sort() {
        let dir = std::env::temp_dir().join(format!("corrodex-scan-sorted-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("small.txt"), b"1").unwrap();
        fs::write(dir.join("big.txt"), b"12345").unwrap();
        let sort = Sort {
            key: SortKey::Size,
            dir: SortDir::Desc,
            folders_first: true,
        };

        let listing = scan_sorted(dir.clone(), false, &sort);
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["big.txt", "small.txt"]);
        assert_eq!(listing.order, SortOrder::from_worker(sort));

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn worker_size_order_needs_folder_counts_while_counted_order_is_current() {
        let sort = Sort {
            key: SortKey::Size,
            dir: SortDir::Desc,
            folders_first: true,
        };
        let worker = SortOrder::from_worker(sort);
        assert!(!worker.is_current_for(sort));
        let name_sort = Sort {
            key: SortKey::Name,
            ..sort
        };
        assert!(SortOrder::from_worker(name_sort).is_current_for(name_sort));
        assert!(SortOrder::new(sort, true).is_current_for(sort));
    }

    #[test]
    fn names_collate_case_insensitively_and_naturally() {
        assert_eq!(name_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(name_cmp("File2", "file10"), Ordering::Less);
        assert_eq!(name_cmp("alpha", "Beta"), Ordering::Less);
        assert_eq!(name_cmp("file02", "file2"), Ordering::Equal);
        assert_eq!(name_cmp("a", "a.txt"), Ordering::Less);
    }

    #[test]
    fn natural_order_handles_unicode_zeros_and_suffixes() {
        assert_eq!(name_cmp("Ärger2", "ärger10"), Ordering::Less);
        assert_eq!(name_cmp("file0002", "file02"), Ordering::Equal);
        assert_eq!(name_cmp("file2a", "file2b"), Ordering::Less);
        assert_eq!(name_cmp("file2", "file2.txt"), Ordering::Less);
        assert_eq!(name_cmp("file2a", "file2"), Ordering::Greater);
    }

    #[test]
    fn find_matches_names_below_the_root() {
        let dir = temp_tree("find");
        fs::create_dir_all(dir.join("alpha/inner")).unwrap();
        fs::write(dir.join("alpha/inner/note.txt"), b"hello").unwrap();

        let hits = find(dir.clone(), "note", false);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, dir.join("alpha/inner/note.txt"));
        assert!(!hits[0].dir);
        assert_eq!(hits[0].size, 5);

        // A folder hit carries its folder flag, ready to open.
        let hits = find(dir.clone(), "alpha", false);
        assert_eq!(hits[0].path, dir.join("alpha"));
        assert!(hits[0].dir);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn find_skips_hidden_entries_and_never_enters_a_symlinked_folder() {
        let dir = temp_tree("find-walk");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("loop")).unwrap();

        assert!(find(dir.clone(), "hidden", false).is_empty());
        assert_eq!(find(dir.clone(), "hidden", true).len(), 1);
        #[cfg(unix)]
        {
            let hits = find(dir.clone(), "loop", false);
            assert_eq!(hits.len(), 1);
            assert!(hits[0].dir, "the link opens like the folder it points at");
            // Anything found through the link would carry its path; nothing does.
            assert!(
                find(dir.clone(), "txt", false)
                    .iter()
                    .all(|hit| !hit.path.starts_with(dir.join("loop")))
            );
        }

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_activity_is_empty_for_an_unknown_last_visit() {
        let dir = temp_tree("activity-zero");
        let activity = folder_activity(dir.clone(), 0, false);
        assert_eq!(activity.path, dir);
        assert!(activity.changed.is_empty());
        assert!(activity.new.is_empty());
        assert!(activity.error.is_none());
        fs::remove_dir_all(activity.path).unwrap();
    }

    #[test]
    fn folder_activity_lists_new_files_relative_to_the_root() {
        let dir = temp_tree("activity-new");
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/main.rs"), b"x").unwrap();
        fs::write(dir.join("top.txt"), b"x").unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let activity = folder_activity(dir.clone(), now.saturating_sub(60), false);
        assert_eq!(
            activity.new,
            vec![
                "b.txt".to_owned(),
                "src/main.rs".to_owned(),
                "top.txt".to_owned()
            ]
        );
        assert!(activity.changed.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_activity_marks_files_modified_after_creation_as_changed() {
        let dir = temp_tree("activity-changed");
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let file = dir.join("edited.txt");
        fs::write(&file, b"x").unwrap();
        let future = SystemTime::now() + Duration::from_secs(3_600);
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(future))
            .unwrap();
        let activity = folder_activity(dir.clone(), now + 10, false);
        assert_eq!(activity.changed, vec!["edited.txt".to_owned()]);
        assert!(activity.new.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_activity_skips_hidden_files_unless_asked() {
        let dir = temp_tree("activity-hidden");
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/config"), b"x").unwrap();
        fs::write(dir.join(".secret"), b"x").unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let hidden = folder_activity(dir.clone(), now.saturating_sub(60), false);
        assert!(
            hidden
                .new
                .iter()
                .all(|path| !path.starts_with('.') && !path.starts_with(".git/")),
            "{:?}",
            hidden.new
        );
        let shown = folder_activity(dir.clone(), now.saturating_sub(60), true);
        assert!(shown.new.contains(&".secret".to_owned()));
        assert!(shown.new.contains(&".git/config".to_owned()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn folder_activity_never_follows_a_symlinked_folder() {
        let dir = temp_tree("activity-link");
        std::os::unix::fs::symlink(&dir, dir.join("loop")).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let activity = folder_activity(dir.clone(), now.saturating_sub(60), false);
        assert!(activity.new.iter().all(|path| !path.starts_with("loop/")));
        assert!(activity.new.contains(&"b.txt".to_owned()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_activity_caps_depth_and_file_count() {
        let dir = temp_tree("activity-bounds");
        fs::create_dir_all(dir.join("a/b/c/d/e")).unwrap();
        fs::write(dir.join("a/b/c/shallow.txt"), b"x").unwrap();
        fs::write(dir.join("a/b/c/d/deep.txt"), b"x").unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let activity = folder_activity(dir.clone(), now.saturating_sub(60), false);
        assert!(activity.new.contains(&"a/b/c/shallow.txt".to_owned()));
        assert!(!activity.new.iter().any(|path| path.contains("deep.txt")));
        fs::remove_dir_all(dir).unwrap();

        let many = temp_tree("activity-cap");
        for index in 0..(ACTIVITY_FILE_LIMIT + 20) {
            fs::write(many.join(format!("f{index:03}.txt")), b"x").unwrap();
        }
        let activity = folder_activity(many.clone(), now.saturating_sub(60), false);
        assert!(activity.new.len() + activity.changed.len() <= ACTIVITY_FILE_LIMIT);
        assert_eq!(
            activity.new.len() + activity.changed.len(),
            ACTIVITY_FILE_LIMIT
        );
        fs::remove_dir_all(many).unwrap();
    }

    #[test]
    fn folder_activity_reports_an_unreadable_root() {
        let missing =
            std::env::temp_dir().join(format!("corrodex-activity-missing-{}", std::process::id()));
        let activity = folder_activity(missing.clone(), 100, false);
        assert_eq!(activity.path, missing);
        assert!(activity.error.is_some());
        assert!(activity.changed.is_empty() && activity.new.is_empty());
    }

    #[test]
    fn folder_activities_returns_results_in_request_order() {
        let first = temp_tree("activity-batch-a");
        let second = temp_tree("activity-batch-b");
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let results = folder_activities(
            vec![
                (second.clone(), now.saturating_sub(60)),
                (first.clone(), now.saturating_sub(60)),
            ],
            false,
        );
        assert_eq!(results[0].path, second);
        assert_eq!(results[1].path, first);
        fs::remove_dir_all(&results[0].path).unwrap();
        fs::remove_dir_all(&results[1].path).unwrap();
    }

    #[test]
    fn dir_stats_counts_top_level_items_and_nested_file_bytes() {
        let dir = temp_tree("stats");
        fs::create_dir_all(dir.join("alpha/inner")).unwrap();
        fs::write(dir.join("alpha/inner/note.txt"), b"hello").unwrap();

        let stats = dir_stats(dir.clone());
        // alpha, Beta, b.txt, .hidden - the nested inner/note.txt only add bytes.
        assert_eq!(stats.items, 4);
        assert_eq!(stats.bytes, 11);
        assert_eq!(stats.path, dir);
        assert!(stats.error.is_none());

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dir_stats_reports_a_folder_it_cannot_read() {
        let missing = std::env::temp_dir().join(format!("corrodex-gone-{}", std::process::id()));

        let stats = dir_stats(missing.clone());
        assert_eq!(stats.path, missing);
        assert_eq!(stats.items, 0);
        assert_eq!(stats.bytes, 0);
        assert_eq!(stats.error, Some(io::ErrorKind::NotFound));
    }

    #[test]
    fn names_reject_separators_and_dots() {
        assert_eq!(clean_name("  notes.txt "), Some("notes.txt".into()));
        for bad in ["", " ", ".", "..", "a/b", "a\\b"] {
            assert_eq!(clean_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ops_create_rename_copy_cut_and_delete() {
        let dir = temp_tree("ops");
        let made = dir.join("made");
        let done = run_op(Op::NewFolder {
            dir: dir.clone(),
            name: "made".into(),
        });
        assert!(done.error.is_none());
        assert_eq!(done.select, vec![made.clone()]);
        assert!(made.is_dir());

        let renamed = dir.join("renamed");
        let done = run_op(Op::Rename {
            from: made.clone(),
            to: renamed.clone(),
        });
        assert!(done.error.is_none());
        assert_eq!(done.select, vec![renamed.clone()]);
        assert!(!made.exists() && renamed.is_dir());

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: renamed.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none());
        assert!(renamed.join("b.txt").is_file());

        fs::write(dir.join("cut.txt"), b"x").unwrap();
        let done = run_op(Op::Paste {
            from: vec![dir.join("cut.txt")],
            dir: renamed.clone(),
            cut: true,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none() && done.cut);
        assert_eq!(done.select, vec![renamed.join("cut.txt")]);
        assert!(!dir.join("cut.txt").exists() && renamed.join("cut.txt").is_file());

        let done = run_op(Op::Paste {
            from: vec![dir.join("alpha")],
            dir: renamed.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none());
        assert!(renamed.join("alpha").is_dir());

        let done = run_op(Op::Delete {
            paths: vec![renamed.clone()],
        });
        assert!(done.error.is_none());
        assert!(!renamed.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rename_refuses_an_existing_target() {
        let dir = temp_tree("rename-exists");
        fs::write(dir.join("a.txt"), b"a").unwrap();
        let done = run_op(Op::Rename {
            from: dir.join("a.txt"),
            to: dir.join("b.txt"),
        });
        assert!(
            done.error
                .as_deref()
                .is_some_and(|error| error.contains("already exists"))
        );
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"a");
        assert_eq!(fs::read(dir.join("b.txt")).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_folder_refuses_an_existing_name() {
        let dir = temp_tree("mkdir-exists");
        let done = run_op(Op::NewFolder {
            dir: dir.clone(),
            name: "alpha".into(),
        });
        assert!(done.error.is_some());
        assert!(dir.join("alpha").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_link_points_at_the_source_and_leaves_it_intact() {
        let dir = temp_tree("link-symbolic");
        let source = dir.join("b.txt");
        let link = dir.join("b-link");

        let done = run_op(Op::Link {
            from: source.clone(),
            to: link.clone(),
            kind: LinkKind::Symbolic,
        });

        assert!(done.error.is_none(), "{:?}", done.error);
        assert_eq!(done.select, vec![link.clone()]);
        assert_eq!(fs::read_link(&link).unwrap(), source);
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&link).unwrap(), b"hello");
        assert_eq!(fs::read(&source).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hard_link_shares_the_source_file_contents() {
        let dir = temp_tree("link-hard");
        let source = dir.join("b.txt");
        let link = dir.join("b-hard");

        let done = run_op(Op::Link {
            from: source.clone(),
            to: link.clone(),
            kind: LinkKind::Hard,
        });

        assert!(done.error.is_none(), "{:?}", done.error);
        assert_eq!(done.select, vec![link.clone()]);
        assert_eq!(fs::read(&link).unwrap(), b"hello");
        fs::write(&link, b"changed").unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"changed");
        assert!(
            !fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn link_refuses_an_existing_target_for_both_kinds() {
        let dir = temp_tree("link-exists");
        let source = dir.join("b.txt");
        for (kind, name) in [(LinkKind::Symbolic, "symbolic"), (LinkKind::Hard, "hard")] {
            let target = dir.join(format!("taken-{name}.txt"));
            let content = format!("keep-{name}");
            fs::write(&target, &content).unwrap();

            let done = run_op(Op::Link {
                from: source.clone(),
                to: target.clone(),
                kind,
            });

            assert!(
                done.error
                    .as_deref()
                    .is_some_and(|error| error.contains("already exists")),
                "{kind:?}: {:?}",
                done.error
            );
            assert!(done.select.is_empty());
            assert_eq!(fs::read(&target).unwrap(), content.as_bytes());
            assert_eq!(fs::read(&source).unwrap(), b"hello");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn link_reports_a_missing_source_and_creates_nothing() {
        let dir = temp_tree("link-missing");
        let source = dir.join("gone.txt");
        for (kind, name) in [(LinkKind::Symbolic, "symbolic"), (LinkKind::Hard, "hard")] {
            let target = dir.join(format!("{name}-link"));

            let done = run_op(Op::Link {
                from: source.clone(),
                to: target.clone(),
                kind,
            });

            assert!(done.error.is_some(), "{kind:?}");
            assert!(done.select.is_empty());
            assert!(fs::symlink_metadata(&target).is_err(), "{kind:?}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn hard_link_to_a_folder_reports_an_error_and_creates_nothing() {
        let dir = temp_tree("link-hard-folder");
        let target = dir.join("alpha-hard");

        let done = run_op(Op::Link {
            from: dir.join("alpha"),
            to: target.clone(),
            kind: LinkKind::Hard,
        });

        assert!(done.error.is_some());
        assert!(done.select.is_empty());
        assert!(fs::symlink_metadata(&target).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_asks_before_overwriting_and_touches_nothing() {
        let dir = temp_tree("paste-ask");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });

        assert!(done.error.is_none());
        assert_eq!(done.conflicts, vec![dest.join("b.txt")]);
        assert!(done.select.is_empty());
        assert_eq!(fs::read(dest.join("b.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(dir.join("b.txt")).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ask_lists_every_conflict_in_clipboard_order() {
        let dir = temp_tree("paste-ask-many");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();
        fs::create_dir(dest.join("alpha")).unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("alpha"), dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });

        assert!(done.error.is_none());
        assert_eq!(done.conflicts, vec![dest.join("alpha"), dest.join("b.txt")]);
        assert!(done.select.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ask_treats_two_items_with_one_destination_as_a_conflict() {
        let dir = temp_tree("paste-ask-dup");
        let other = dir.join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("b.txt"), b"second").unwrap();
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt"), other.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });

        assert!(done.error.is_none());
        assert_eq!(done.conflicts, vec![dest.join("b.txt")]);
        assert!(done.select.is_empty());
        assert!(!dest.join("b.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_with_no_conflict_needs_no_choice() {
        let dir = temp_tree("paste-free");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });

        assert!(done.error.is_none());
        assert!(done.conflicts.is_empty());
        assert_eq!(done.select, vec![dest.join("b.txt")]);
        assert!(dest.join("b.txt").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn overwrite_replaces_the_file_that_was_there() {
        let dir = temp_tree("paste-overwrite");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Overwrite,
        });

        assert!(done.error.is_none());
        assert!(done.conflicts.is_empty());
        assert_eq!(done.select, vec![dest.join("b.txt")]);
        assert_eq!(fs::read(dest.join("b.txt")).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn overwrite_replaces_a_folder_instead_of_merging_into_it() {
        let dir = temp_tree("paste-overwrite-folder");
        let dest = dir.join("dest");
        fs::create_dir_all(dest.join("alpha")).unwrap();
        fs::write(dest.join("alpha").join("old.txt"), b"old").unwrap();
        fs::write(dir.join("alpha").join("new.txt"), b"new").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("alpha")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Overwrite,
        });

        assert!(done.error.is_none());
        assert!(dest.join("alpha").join("new.txt").is_file());
        assert!(!dest.join("alpha").join("old.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_overwrite_keeps_the_file_that_was_there() {
        let dir = temp_tree("paste-overwrite-fails");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();
        fs::remove_file(dir.join("b.txt")).unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Overwrite,
        });

        assert!(done.error.is_some());
        assert_eq!(fs::read(dest.join("b.txt")).unwrap(), b"keep");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn skip_keeps_the_file_that_was_there_and_pastes_the_rest() {
        let dir = temp_tree("paste-skip");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt"), dir.join("alpha")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Skip,
        });

        assert!(done.error.is_none());
        assert!(done.conflicts.is_empty());
        assert_eq!(done.select, vec![dest.join("alpha")]);
        assert_eq!(fs::read(dest.join("b.txt")).unwrap(), b"keep");
        assert!(dest.join("alpha").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keep_both_lands_the_copy_under_the_next_free_name() {
        let dir = temp_tree("paste-both");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::KeepBoth,
        });

        assert!(done.error.is_none());
        assert_eq!(done.select, vec![dest.join("b (1).txt")]);
        assert_eq!(fs::read(dest.join("b.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(dest.join("b (1).txt")).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keep_both_counts_past_taken_suffixes() {
        let dir = temp_tree("paste-both-count");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();
        fs::write(dest.join("b (1).txt"), b"taken").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::KeepBoth,
        });

        assert_eq!(done.select, vec![dest.join("b (2).txt")]);
        assert_eq!(fs::read(dest.join("b (2).txt")).unwrap(), b"hello");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keep_both_treats_a_folder_name_as_one_piece() {
        let dir = temp_tree("paste-both-folder");
        let dest = dir.join("dest");
        fs::create_dir_all(dest.join("v1.2")).unwrap();
        fs::create_dir(dir.join("v1.2")).unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("v1.2")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::KeepBoth,
        });

        assert_eq!(done.select, vec![dest.join("v1.2 (1)")]);
        assert!(dest.join("v1.2 (1)").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keep_both_does_not_split_a_hidden_name() {
        let dir = temp_tree("paste-both-hidden");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join(".bashrc"), b"keep").unwrap();
        fs::write(dir.join(".bashrc"), b"new").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join(".bashrc")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::KeepBoth,
        });

        assert_eq!(done.select, vec![dest.join(".bashrc (1)")]);
        assert_eq!(fs::read(dest.join(".bashrc")).unwrap(), b"keep");
        assert_eq!(fs::read(dest.join(".bashrc (1)")).unwrap(), b"new");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cut_overwrite_moves_over_the_target() {
        let dir = temp_tree("paste-cut-over");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("cut.txt"), b"keep").unwrap();
        fs::write(dir.join("cut.txt"), b"new").unwrap();

        let done = run_op(Op::Paste {
            from: vec![dir.join("cut.txt")],
            dir: dest.clone(),
            cut: true,
            on_conflict: Conflict::Overwrite,
        });

        assert!(done.error.is_none() && done.cut);
        assert!(!dir.join("cut.txt").exists());
        assert_eq!(fs::read(dest.join("cut.txt")).unwrap(), b"new");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_refuses_a_folder_into_itself() {
        let dir = temp_tree("paste-self");
        let inside = dir.join("alpha").join("inside");
        fs::create_dir(&inside).unwrap();
        let done = run_op(Op::Paste {
            from: vec![dir.join("alpha")],
            dir: inside.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(
            done.error
                .as_deref()
                .is_some_and(|error| error.contains("itself"))
        );
        assert!(!inside.join("alpha").exists());
        assert!(dir.join("alpha").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_refuses_the_same_folder() {
        let dir = temp_tree("paste-same");
        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt")],
            dir: dir.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(
            done.error
                .as_deref()
                .is_some_and(|error| error.contains("Already in this folder"))
        );
        assert!(dir.join("b.txt").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn copy_copies_nested_folders_and_files() {
        let dir = temp_tree("copy-tree");
        let nested = dir.join("alpha").join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("note.txt"), b"hi").unwrap();
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        let done = run_op(Op::Paste {
            from: vec![dir.join("alpha")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none());
        assert_eq!(
            fs::read_to_string(dest.join("alpha").join("nested").join("note.txt")).unwrap(),
            "hi"
        );
        assert!(dir.join("alpha").join("nested").join("note.txt").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_copies_every_clipboard_item() {
        let dir = temp_tree("paste-many");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt"), dir.join("alpha")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none());
        assert_eq!(done.select, vec![dest.join("b.txt"), dest.join("alpha")]);
        assert!(dest.join("b.txt").is_file() && dest.join("alpha").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_stops_at_the_first_failure_and_keeps_what_landed() {
        let dir = temp_tree("paste-partial");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        let done = run_op(Op::Paste {
            from: vec![dir.join("b.txt"), dir.join("missing.txt")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_some());
        assert_eq!(done.select, vec![dest.join("b.txt")]);
        assert!(dest.join("b.txt").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cut_paste_moves_a_folder() {
        let dir = temp_tree("cut-folder");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        let done = run_op(Op::Paste {
            from: vec![dir.join("alpha")],
            dir: dest.clone(),
            cut: true,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none() && done.cut);
        assert_eq!(done.select, vec![dest.join("alpha")]);
        assert!(!dir.join("alpha").exists() && dest.join("alpha").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn delete_removes_a_symlink_without_following_it() {
        use std::os::unix::fs::symlink;
        let dir = temp_tree("delete-link");
        fs::write(dir.join("target.txt"), b"keep").unwrap();
        let link = dir.join("link.txt");
        symlink(dir.join("target.txt"), &link).unwrap();
        let done = run_op(Op::Delete {
            paths: vec![link.clone()],
        });
        assert!(done.error.is_none());
        assert!(fs::symlink_metadata(&link).is_err());
        assert_eq!(fs::read(dir.join("target.txt")).unwrap(), b"keep");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn complete_address_matches_names_fuzzily_with_folder_and_file_flags() {
        let dir = temp_tree("complete-match");
        let home = PathBuf::from("/home/none");

        let done = complete_address("al", &dir, &home);
        assert_eq!(done.typed, "al");
        assert_eq!(done.replace_from, 0);
        assert_eq!(done.candidates.len(), 1);
        assert_eq!(done.candidates[0].name, "alpha");
        assert!(done.candidates[0].dir);
        assert_eq!(done.candidates[0].path, dir.join("alpha"));

        let done = complete_address("txt", &dir, &home);
        assert_eq!(done.candidates.len(), 1);
        assert_eq!(done.candidates[0].name, "b.txt");
        assert!(!done.candidates[0].dir);
        assert_eq!(done.candidates[0].path, dir.join("b.txt"));

        let done = complete_address("lph", &dir, &home);
        assert_eq!(done.candidates[0].name, "alpha");

        let done = complete_address("a", &dir, &home);
        let names: Vec<&str> = done.candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Beta"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn complete_address_preserves_relative_and_absolute_typed_styles() {
        let base = temp_tree("complete-style");
        fs::create_dir(base.join("alpha/apple")).unwrap();
        fs::write(base.join("alpha/apple.txt"), b"x").unwrap();
        let home = PathBuf::from("/home/none");

        let typed = "alpha/ap";
        let done = complete_address(typed, &base, &home);
        assert_eq!(done.typed, typed);
        assert_eq!(done.replace_from, "alpha/".len());
        let names: Vec<&str> = done.candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["apple", "apple.txt"]);
        assert_eq!(
            format!("{}{}", &typed[..done.replace_from], done.candidates[0].name),
            "alpha/apple"
        );

        let typed = format!("{}/alpha/ap", base.display());
        let done = complete_address(&typed, &base, &home);
        assert_eq!(done.typed, typed);
        assert_eq!(
            &typed[..done.replace_from],
            format!("{}/alpha/", base.display())
        );
        assert_eq!(done.candidates[0].path, base.join("alpha/apple"));
        assert_eq!(
            format!("{}{}", &typed[..done.replace_from], done.candidates[0].name),
            format!("{}/alpha/apple", base.display())
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn complete_address_walks_to_the_deepest_existing_directory() {
        let base = temp_tree("complete-walk");
        let existing = base.join("existing");
        fs::create_dir_all(existing.join("alpine/inner")).unwrap();
        let home = PathBuf::from("/home/none");

        let typed = format!("{}/existing/alpine", base.display());
        let done = complete_address(&typed, &base, &home);
        assert_eq!(&typed[done.replace_from..], "alpine");
        assert_eq!(done.candidates[0].name, "alpine");
        assert_eq!(done.candidates[0].path, existing.join("alpine"));

        let typed = format!("{}/existing/alpine/", base.display());
        let done = complete_address(&typed, &base, &home);
        assert_eq!(done.replace_from, typed.len());
        assert_eq!(done.candidates[0].name, "inner");

        let typed = format!("{}/existing/al/foo", base.display());
        let done = complete_address(&typed, &base, &home);
        let start = typed.find("al/foo").unwrap();
        assert_eq!(done.replace_from, start);
        assert_eq!(&typed[done.replace_from..], "al/foo");
        assert_eq!(done.candidates.len(), 1);
        assert_eq!(done.candidates[0].name, "alpine");
        assert_eq!(done.candidates[0].path, existing.join("alpine"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn complete_address_expands_tilde_against_home() {
        let home = temp_tree("complete-home");
        fs::create_dir_all(home.join("Dev")).unwrap();
        let base = PathBuf::from("/elsewhere");

        let done = complete_address("~/De", &base, &home);
        assert_eq!(done.typed, "~/De");
        assert_eq!(done.replace_from, 2);
        assert_eq!(&"~/De"[..done.replace_from], "~/");
        let candidate = done
            .candidates
            .iter()
            .find(|candidate| candidate.name == "Dev")
            .expect("Dev");
        assert!(candidate.dir);
        assert_eq!(candidate.path, home.join("Dev"));
        assert_eq!(
            format!("{}{}/", &"~/De"[..done.replace_from], candidate.name),
            "~/Dev/"
        );

        let done = complete_address("~", &base, &home);
        assert_eq!(done.replace_from, 1);
        assert!(
            done.candidates
                .iter()
                .any(|candidate| candidate.name == "Dev")
        );
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn complete_address_lists_the_base_and_a_trailing_separator_directory() {
        let base = temp_tree("complete-trail");
        fs::create_dir_all(base.join("alpha/inner")).unwrap();
        let home = PathBuf::from("/home/none");

        let done = complete_address("", &base, &home);
        assert_eq!(done.typed, "");
        assert_eq!(done.replace_from, 0);
        let names: Vec<&str> = done.candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["alpha", "b.txt", "Beta"]);

        let typed = format!("{}/alpha/", base.display());
        let done = complete_address(&typed, &base, &home);
        assert_eq!(done.replace_from, typed.len());
        assert_eq!(done.candidates.len(), 1);
        assert_eq!(done.candidates[0].name, "inner");
        assert!(done.candidates[0].dir);
        assert_eq!(done.candidates[0].path, base.join("alpha/inner"));

        let typed = "alpha/";
        let done = complete_address(typed, &base, &home);
        assert_eq!(done.replace_from, typed.len());
        assert_eq!(done.candidates[0].name, "inner");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn complete_address_hides_dotfiles_until_the_segment_starts_with_a_dot() {
        let dir = temp_tree("complete-hidden");
        let home = PathBuf::from("/home/none");

        assert!(
            !complete_address("", &dir, &home)
                .candidates
                .iter()
                .any(|candidate| candidate.name == ".hidden")
        );
        let done = complete_address(".", &dir, &home);
        assert!(
            done.candidates
                .iter()
                .any(|candidate| candidate.name == ".hidden")
        );
        let done = complete_address(".h", &dir, &home);
        assert_eq!(done.replace_from, 0);
        assert_eq!(done.candidates[0].name, ".hidden");
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn complete_address_flags_a_symlinked_folder_as_a_folder() {
        let dir = temp_tree("complete-link");
        std::os::unix::fs::symlink(dir.join("alpha"), dir.join("link")).unwrap();

        let done = complete_address("li", &dir, &PathBuf::from("/home/none"));
        let link = done
            .candidates
            .iter()
            .find(|candidate| candidate.name == "link")
            .expect("link");
        assert!(link.dir);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn complete_address_returns_no_candidates_when_nothing_matches_or_the_folder_is_unreadable() {
        let dir = temp_tree("complete-empty");
        let home = PathBuf::from("/home/none");
        assert!(complete_address("zzzzz", &dir, &home).candidates.is_empty());

        let missing =
            std::env::temp_dir().join(format!("corrodex-complete-missing-{}", std::process::id()));
        assert!(complete_address("", &missing, &home).candidates.is_empty());
        assert!(
            complete_address("", &dir.join("b.txt"), &home)
                .candidates
                .is_empty()
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
