//! The filesystem side: scanning a folder, searching below it, and the file operations.

use std::cmp::Ordering;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use notify::Watcher;

use crate::fuzzy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    Other,
}

impl EntryKind {
    pub fn label(self) -> &'static str {
        match self {
            EntryKind::File => "File",
            EntryKind::Folder => "Folder",
            EntryKind::Other => "Other",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileProperties {
    pub path: PathBuf,
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    pub mode: Option<u32>,
    pub permissions: Option<String>,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
}

pub fn file_properties(path: &Path) -> Result<FileProperties, String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Can't read properties for {}: {e}", path.display()))?;
    let kind = if meta.is_dir() {
        EntryKind::Folder
    } else if meta.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let mut properties = FileProperties {
        path: path.to_path_buf(),
        name,
        kind,
        size: meta.len(),
        mode: None,
        permissions: None,
        owner: None,
        group: None,
        created: meta.created().ok(),
        modified: meta.modified().ok(),
        accessed: meta.accessed().ok(),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mode = meta.mode() & 0o7777;
        properties.mode = Some(mode);
        properties.permissions = Some(permissions_label(mode));
        properties.owner = Some(account_name(meta.uid(), "/etc/passwd"));
        properties.group = Some(account_name(meta.gid(), "/etc/group"));
    }
    #[cfg(not(unix))]
    {
        properties.permissions = Some(if meta.permissions().readonly() {
            "Read-only".to_owned()
        } else {
            "Read-write".to_owned()
        });
    }
    Ok(properties)
}

#[cfg(unix)]
fn permissions_label(mode: u32) -> String {
    let special = |set: bool, exec: bool, with_x: char, without_x: char| match (set, exec) {
        (true, true) => with_x,
        (true, false) => without_x,
        (false, true) => 'x',
        (false, false) => '-',
    };
    let mut symbolic = String::with_capacity(9);
    symbolic.push(if mode & 0o400 != 0 { 'r' } else { '-' });
    symbolic.push(if mode & 0o200 != 0 { 'w' } else { '-' });
    symbolic.push(special(mode & 0o4000 != 0, mode & 0o100 != 0, 's', 'S'));
    symbolic.push(if mode & 0o040 != 0 { 'r' } else { '-' });
    symbolic.push(if mode & 0o020 != 0 { 'w' } else { '-' });
    symbolic.push(special(mode & 0o2000 != 0, mode & 0o010 != 0, 's', 'S'));
    symbolic.push(if mode & 0o004 != 0 { 'r' } else { '-' });
    symbolic.push(if mode & 0o002 != 0 { 'w' } else { '-' });
    symbolic.push(special(mode & 0o1000 != 0, mode & 0o001 != 0, 't', 'T'));
    format!("{symbolic} ({:04o})", mode & 0o7777)
}

#[cfg(unix)]
fn account_name(id: u32, file: &str) -> String {
    fs::read_to_string(file)
        .ok()
        .and_then(|contents| {
            contents.lines().find_map(|line| {
                let mut fields = line.split(':');
                let name = fields.next()?;
                let value = fields.nth(1)?;
                (value.parse::<u32>().ok() == Some(id)).then(|| name.to_owned())
            })
        })
        .unwrap_or_else(|| id.to_string())
}

/// One folder item, as the scanner found it.
#[derive(Clone)]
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

fn metadata_following_symlinks(item: &fs::DirEntry, path: &Path) -> Option<fs::Metadata> {
    match item.file_type() {
        Ok(kind) if kind.is_symlink() => fs::metadata(path).ok(),
        Ok(_) => item.metadata().ok(),
        Err(_) => fs::metadata(path).ok(),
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
        self.apply_with(entries, |entry| entry.size);
    }

    pub(crate) fn apply_with(&self, entries: &mut [Entry], size: impl Fn(&Entry) -> u64) {
        entries.sort_by(|a, b| self.cmp(a, b, &size));
    }

    fn cmp(&self, a: &Entry, b: &Entry, size: &impl Fn(&Entry) -> u64) -> Ordering {
        let group = if self.folders_first {
            b.dir.cmp(&a.dir)
        } else {
            Ordering::Equal
        };
        let key = match self.key {
            SortKey::Name => name_cmp(&a.name, &b.name),
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Size => size(a).cmp(&size(b)),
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
                let meta = metadata_following_symlinks(&item, &path);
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirProgress {
    pub items: u64,
    pub bytes: u64,
}

pub struct DirContents {
    pub path: PathBuf,
    pub items: u64,
    pub bytes: u64,
    pub error: Option<io::ErrorKind>,
    pub cancelled: bool,
}

const DIR_CONTENTS_ITEM_BATCH: u64 = 32;
const DIR_CONTENTS_BYTE_BATCH: u64 = 4 * 1024 * 1024;

/// Walks a folder recursively without following symlinked directories, counting every
/// descendant entry in `items` and file bytes in `bytes`. Progress lands in batches and at the
/// end; `cancel` stops the walk before the next entry.
pub fn dir_contents(
    path: PathBuf,
    mut progress: impl FnMut(DirProgress),
    cancel: &AtomicBool,
) -> DirContents {
    let mut contents = DirContents {
        path: path.clone(),
        items: 0,
        bytes: 0,
        error: None,
        cancelled: false,
    };
    if cancel.load(AtomicOrdering::Relaxed) {
        contents.cancelled = true;
        return contents;
    }

    let mut items = 0;
    let mut bytes = 0;
    let mut last = None;
    let mut last_items = 0;
    let mut last_bytes = 0;
    let mut stack = vec![path];
    let mut root_read = true;
    'walk: while let Some(dir) = stack.pop() {
        if cancel.load(AtomicOrdering::Relaxed) {
            contents.cancelled = true;
            break;
        }
        let read = match fs::read_dir(&dir) {
            Ok(read) => read,
            Err(error) => {
                if root_read {
                    contents.error = Some(error.kind());
                    break;
                }
                continue;
            }
        };
        root_read = false;
        for item in read.flatten() {
            if cancel.load(AtomicOrdering::Relaxed) {
                contents.cancelled = true;
                break 'walk;
            }
            let Ok(kind) = item.file_type() else { continue };
            items += 1;
            if kind.is_file() {
                bytes += item.metadata().map_or(0, |meta| meta.len());
            }
            if kind.is_dir() {
                stack.push(item.path());
            }
            if items - last_items >= DIR_CONTENTS_ITEM_BATCH
                || bytes - last_bytes >= DIR_CONTENTS_BYTE_BATCH
            {
                let snapshot = DirProgress { items, bytes };
                if last != Some(snapshot) {
                    progress(snapshot);
                    last = Some(snapshot);
                }
                last_items = items;
                last_bytes = bytes;
            }
        }
    }
    let final_progress = DirProgress { items, bytes };
    if last != Some(final_progress) {
        progress(final_progress);
    }
    contents.items = items;
    contents.bytes = bytes;
    contents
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

    let (walk, mut partial) = if trailing_sep {
        (&segments[..], ("", typed.len()))
    } else if let Some(&(start, last)) = segments.last() {
        (&segments[..segments.len() - 1], (last, start))
    } else {
        (&segments[..], ("", typed.len()))
    };
    let mut directory = root;
    for &(start, segment) in walk {
        let next = directory.join(segment);
        if next.is_dir() {
            directory = next;
        } else {
            partial = (segment, start);
            break;
        }
    }
    let (directory, partial, replace_from) = (directory, partial.0, partial.1);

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
            let meta = metadata_following_symlinks(&item, &path);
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

pub const BAD_NAME: &str = "Names can't be empty or contain / or \\";

/// A name typed for a new or renamed item, or `None` when it can't be a file name.
pub fn clean_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let bad =
        name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\');
    (!bad).then(|| name.to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchRenameRow {
    pub from: PathBuf,
    pub old_name: String,
    pub new_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchRenamePlan {
    pub rows: Vec<BatchRenameRow>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamePair {
    pub from: PathBuf,
    pub to: PathBuf,
}

fn expand_pattern(pattern: &str, index: usize, name: &str, ext: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let at = &rest[open..];
        let replacement = if at.starts_with("{n}") {
            Some((index.to_string(), "{n}".len()))
        } else if at.starts_with("{name}") {
            Some((name.to_owned(), "{name}".len()))
        } else if at.starts_with("{ext}") {
            Some((ext.to_owned(), "{ext}".len()))
        } else {
            None
        };
        match replacement {
            Some((value, len)) => {
                out.push_str(&value);
                rest = &at[len..];
            }
            None => {
                out.push('{');
                rest = &at[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn batch_rename_plan(dir: &Path, targets: &[Entry], pattern: &str) -> BatchRenamePlan {
    let mut rows = Vec::with_capacity(targets.len());
    for (index, entry) in targets.iter().enumerate() {
        let (name, ext) = if entry.dir {
            (entry.name.clone(), String::new())
        } else {
            let path = Path::new(&entry.name);
            (
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path.extension()
                    .map(|ext| ext.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        };
        let raw = expand_pattern(pattern, index + 1, &name, &ext);
        rows.push(BatchRenameRow {
            from: entry.path.clone(),
            old_name: entry.name.clone(),
            new_name: raw.trim().to_owned(),
        });
    }
    let mut error = None;
    if pattern.trim().is_empty() {
        error = Some("Enter a pattern".to_owned());
    } else if rows.iter().any(|row| clean_name(&row.new_name).is_none()) {
        error = Some(BAD_NAME.to_owned());
    } else {
        for (index, row) in rows.iter().enumerate() {
            if row.new_name == row.old_name {
                continue;
            }
            if exists(&dir.join(&row.new_name)) {
                error = Some(format!("{} already exists", row.new_name));
                break;
            }
            let duplicate = rows[..index].iter().any(|earlier| {
                earlier.new_name != earlier.old_name && earlier.new_name == row.new_name
            });
            if duplicate {
                error = Some(format!("{} would be used more than once", row.new_name));
                break;
            }
        }
    }
    BatchRenamePlan { rows, error }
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
    BatchRename {
        renames: Vec<RenamePair>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
    Copy,
    Move,
    Delete,
}

impl OpKind {
    pub fn label(self) -> &'static str {
        match self {
            OpKind::Copy => "Copying",
            OpKind::Move => "Moving",
            OpKind::Delete => "Deleting",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpProgress {
    pub kind: OpKind,
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub elapsed: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpIssue {
    pub path: PathBuf,
    pub reason: String,
}

/// What an operation left behind: what to select, or why it failed.
pub struct OpDone {
    pub select: Vec<PathBuf>,
    pub error: Option<String>,
    /// A cut's move succeeded, so the app's clipboard should be cleared.
    pub cut: bool,
    /// Destinations an asking paste found already taken; it pasted nothing.
    pub conflicts: Vec<PathBuf>,
    pub cancelled: bool,
    pub issues: Vec<OpIssue>,
}

#[cfg(test)]
fn run_op(op: Op) -> OpDone {
    static NEVER_CANCELLED: AtomicBool = AtomicBool::new(false);
    run_op_with(op, |_| {}, &NEVER_CANCELLED)
}

const PROGRESS_ITEM_BATCH: u64 = 8;
const PROGRESS_BYTE_BATCH: u64 = 1024 * 1024;
const COPY_CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default)]
struct Measure {
    items: u64,
    bytes: u64,
}

impl Measure {
    fn add(&mut self, other: Measure) {
        self.items += other.items;
        self.bytes += other.bytes;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Done,
    Cancelled,
}

struct OpError {
    issue: OpIssue,
    message: String,
}

impl OpError {
    fn simple(path: &Path, reason: &str) -> Self {
        OpError {
            issue: OpIssue {
                path: path.to_path_buf(),
                reason: reason.to_owned(),
            },
            message: reason.to_owned(),
        }
    }
}

fn io_failure(path: &Path, error: &io::Error) -> OpError {
    OpError {
        issue: OpIssue {
            path: path.to_path_buf(),
            reason: error.to_string(),
        },
        message: error.to_string(),
    }
}

fn delete_failure(top: &Path, path: &Path, error: &io::Error) -> OpError {
    OpError {
        issue: OpIssue {
            path: path.to_path_buf(),
            reason: error.to_string(),
        },
        message: format!("Can't delete {}: {error}", top.display()),
    }
}

struct Reporter<'a> {
    kind: OpKind,
    items_done: u64,
    items_total: u64,
    bytes_done: u64,
    bytes_total: u64,
    emitted_items: u64,
    emitted_bytes: u64,
    started: Instant,
    emit: &'a mut dyn FnMut(OpProgress),
}

impl<'a> Reporter<'a> {
    fn new(kind: OpKind, total: Measure, emit: &'a mut dyn FnMut(OpProgress)) -> Self {
        let mut reporter = Reporter {
            kind,
            items_done: 0,
            items_total: total.items,
            bytes_done: 0,
            bytes_total: total.bytes,
            emitted_items: 0,
            emitted_bytes: 0,
            started: Instant::now(),
            emit,
        };
        reporter.emit_snapshot(Duration::ZERO);
        reporter
    }

    fn snapshot(&self, elapsed: Duration) -> OpProgress {
        OpProgress {
            kind: self.kind,
            items_done: self.items_done,
            items_total: self.items_total,
            bytes_done: self.bytes_done,
            bytes_total: self.bytes_total,
            elapsed,
        }
    }

    fn emit_snapshot(&mut self, elapsed: Duration) {
        let snapshot = self.snapshot(elapsed);
        self.emitted_items = self.items_done;
        self.emitted_bytes = self.bytes_done;
        (self.emit)(snapshot);
    }

    fn maybe_emit(&mut self) {
        if self.items_done.saturating_sub(self.emitted_items) >= PROGRESS_ITEM_BATCH
            || self.bytes_done.saturating_sub(self.emitted_bytes) >= PROGRESS_BYTE_BATCH
        {
            self.emit_snapshot(self.started.elapsed());
        }
    }

    fn complete(&mut self, items: u64, bytes: u64) {
        self.items_done += items;
        self.bytes_done += bytes;
        self.maybe_emit();
    }

    fn add_bytes(&mut self, bytes: u64) {
        self.bytes_done += bytes;
        self.maybe_emit();
    }

    fn item_done(&mut self) {
        self.complete(1, 0);
    }

    fn finish(&mut self) {
        self.emit_snapshot(self.started.elapsed());
    }
}

fn op_done(cut: bool) -> OpDone {
    OpDone {
        select: Vec::new(),
        error: None,
        cut,
        conflicts: Vec::new(),
        cancelled: false,
        issues: Vec::new(),
    }
}

fn failed_op(cut: bool, path: PathBuf, reason: String, message: String) -> OpDone {
    OpDone {
        error: Some(message),
        issues: vec![OpIssue { path, reason }],
        ..op_done(cut)
    }
}

pub fn run_op_with(op: Op, mut progress: impl FnMut(OpProgress), cancel: &AtomicBool) -> OpDone {
    let cut = matches!(&op, Op::Paste { cut: true, .. });
    match op {
        Op::NewFolder { dir, name } => {
            let path = dir.join(&name);
            match fs::create_dir(&path) {
                Ok(()) => OpDone {
                    select: vec![path],
                    ..op_done(cut)
                },
                Err(e) => failed_op(
                    cut,
                    path.clone(),
                    e.to_string(),
                    format!("Can't create {}: {e}", path.display()),
                ),
            }
        }
        Op::Rename { from, to } => {
            if exists(&to) {
                failed_op(
                    cut,
                    to.clone(),
                    "already exists".into(),
                    format!("{} already exists", to.display()),
                )
            } else {
                match fs::rename(&from, &to) {
                    Ok(()) => OpDone {
                        select: vec![to],
                        ..op_done(cut)
                    },
                    Err(e) => failed_op(
                        cut,
                        from.clone(),
                        e.to_string(),
                        format!("Can't rename {}: {e}", from.display()),
                    ),
                }
            }
        }
        Op::BatchRename { renames } => run_batch_rename(renames),
        Op::Link { from, to, kind } => {
            if exists(&to) {
                failed_op(
                    cut,
                    to.clone(),
                    "already exists".into(),
                    format!("{} already exists", to.display()),
                )
            } else if let Err(e) = fs::symlink_metadata(&from) {
                failed_op(
                    cut,
                    from.clone(),
                    e.to_string(),
                    format!("Can't create link {}: {e}", from.display()),
                )
            } else {
                let result = match kind {
                    LinkKind::Symbolic => symbolic_link(&from, &to),
                    LinkKind::Hard => fs::hard_link(&from, &to),
                };
                match result {
                    Ok(()) => OpDone {
                        select: vec![to],
                        ..op_done(cut)
                    },
                    Err(e) => failed_op(
                        cut,
                        to.clone(),
                        e.to_string(),
                        format!("Can't create link {}: {e}", to.display()),
                    ),
                }
            }
        }
        Op::Delete { paths } => run_delete(paths, cut, &mut progress, cancel),
        Op::Paste {
            from,
            dir,
            cut,
            on_conflict,
        } => run_paste(from, dir, cut, on_conflict, &mut progress, cancel),
    }
}

fn run_batch_rename(renames: Vec<RenamePair>) -> OpDone {
    let mut destinations: Vec<PathBuf> = Vec::with_capacity(renames.len());
    for pair in &renames {
        if destinations.contains(&pair.to) {
            return failed_op(
                false,
                pair.to.clone(),
                "duplicate destination".into(),
                format!("{} would be used more than once", pair.to.display()),
            );
        }
        if exists(&pair.to) {
            return failed_op(
                false,
                pair.to.clone(),
                "already exists".into(),
                format!("{} already exists", pair.to.display()),
            );
        }
        destinations.push(pair.to.clone());
    }
    let mut select = Vec::with_capacity(renames.len());
    for pair in renames {
        match fs::rename(&pair.from, &pair.to) {
            Ok(()) => select.push(pair.to),
            Err(e) => {
                return OpDone {
                    select,
                    error: Some(format!("Can't rename {}: {e}", pair.from.display())),
                    issues: vec![OpIssue {
                        path: pair.from,
                        reason: e.to_string(),
                    }],
                    ..op_done(false)
                };
            }
        }
    }
    OpDone {
        select,
        ..op_done(false)
    }
}

fn run_delete(
    paths: Vec<PathBuf>,
    cut: bool,
    progress: &mut dyn FnMut(OpProgress),
    cancel: &AtomicBool,
) -> OpDone {
    if cancel.load(AtomicOrdering::Relaxed) {
        return OpDone {
            cancelled: true,
            ..op_done(cut)
        };
    }
    let mut measures = Vec::with_capacity(paths.len());
    for path in &paths {
        let Some(measure) = measure_delete(path, cancel) else {
            return OpDone {
                cancelled: true,
                ..op_done(cut)
            };
        };
        measures.push(measure);
    }
    let total = measures
        .iter()
        .fold(Measure::default(), |mut total, measure| {
            total.add(*measure);
            total
        });
    let mut reporter = Reporter::new(OpKind::Delete, total, progress);
    let mut error = None;
    let mut issues = Vec::new();
    let mut cancelled = false;
    for path in paths {
        if cancel.load(AtomicOrdering::Relaxed) {
            cancelled = true;
            break;
        }
        match remove_tracked(&path, &path, &mut reporter, cancel) {
            Ok(Flow::Done) => {}
            Ok(Flow::Cancelled) => {
                cancelled = true;
                break;
            }
            Err(err) => {
                issues.push(err.issue);
                error = Some(err.message);
                break;
            }
        }
    }
    reporter.finish();
    OpDone {
        error,
        cancelled,
        issues,
        ..op_done(cut)
    }
}

fn run_paste(
    from: Vec<PathBuf>,
    dir: PathBuf,
    cut: bool,
    on_conflict: Conflict,
    progress: &mut dyn FnMut(OpProgress),
    cancel: &AtomicBool,
) -> OpDone {
    if cancel.load(AtomicOrdering::Relaxed) {
        return OpDone {
            cancelled: true,
            ..op_done(cut)
        };
    }
    if on_conflict == Conflict::Ask {
        let conflicts = taken_destinations(&from, &dir);
        if !conflicts.is_empty() {
            return OpDone {
                conflicts,
                ..op_done(cut)
            };
        }
    }
    let mut measures = Vec::with_capacity(from.len());
    for path in &from {
        let Some(measure) = measure_copy(path, cancel) else {
            return OpDone {
                cancelled: true,
                ..op_done(cut)
            };
        };
        measures.push(measure);
    }
    let total = measures
        .iter()
        .fold(Measure::default(), |mut total, measure| {
            total.add(*measure);
            total
        });
    let kind = if cut { OpKind::Move } else { OpKind::Copy };
    let mut reporter = Reporter::new(kind, total, progress);
    let mut select = Vec::new();
    let mut error = None;
    let mut issues = Vec::new();
    let mut cancelled = false;
    for (path, measure) in from.into_iter().zip(measures) {
        if cancel.load(AtomicOrdering::Relaxed) {
            cancelled = true;
            break;
        }
        match paste_one(
            &path,
            &dir,
            cut,
            on_conflict,
            measure,
            &mut reporter,
            cancel,
        ) {
            Ok(Pasting::Pasted(to)) => select.push(to),
            Ok(Pasting::Skipped) => reporter.complete(measure.items, measure.bytes),
            Ok(Pasting::Cancelled) => {
                cancelled = true;
                break;
            }
            Err(err) => {
                issues.push(err.issue);
                error = Some(err.message);
                break;
            }
        }
    }
    reporter.finish();
    OpDone {
        select,
        error,
        cancelled,
        issues,
        ..op_done(cut)
    }
}

fn measure_copy(path: &Path, cancel: &AtomicBool) -> Option<Measure> {
    measure_tree(path, cancel, true)
}

fn measure_delete(path: &Path, cancel: &AtomicBool) -> Option<Measure> {
    measure_tree(path, cancel, false)
}

fn measure_tree(path: &Path, cancel: &AtomicBool, follow_links: bool) -> Option<Measure> {
    if cancel.load(AtomicOrdering::Relaxed) {
        return None;
    }
    let meta = if follow_links {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    };
    let Ok(meta) = meta else {
        return Some(Measure::default());
    };
    let bytes = if follow_links {
        if meta.is_dir() { 0 } else { meta.len() }
    } else if meta.file_type().is_file() {
        meta.len()
    } else {
        0
    };
    let mut measure = Measure { items: 1, bytes };
    if meta.is_dir() {
        let Ok(read) = fs::read_dir(path) else {
            return Some(measure);
        };
        for item in read {
            let Ok(item) = item else { continue };
            measure.add(measure_tree(&item.path(), cancel, follow_links)?);
        }
    }
    Some(measure)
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

enum Pasting {
    Pasted(PathBuf),
    Skipped,
    Cancelled,
}

fn paste_one(
    from: &Path,
    dir: &Path,
    cut: bool,
    on_conflict: Conflict,
    measure: Measure,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Pasting, OpError> {
    if cancel.load(AtomicOrdering::Relaxed) {
        return Ok(Pasting::Cancelled);
    }
    let Some(to) = paste_target(from, dir) else {
        return Err(OpError::simple(from, "This item can't be pasted here"));
    };
    if to == from {
        return Err(OpError::simple(from, "Already in this folder"));
    }
    if to.starts_with(from) {
        return Err(OpError::simple(from, "Can't paste a folder into itself"));
    }
    let to = if exists(&to) {
        match on_conflict {
            Conflict::Ask => {
                return Err(OpError {
                    issue: OpIssue {
                        path: to.clone(),
                        reason: "already exists".into(),
                    },
                    message: format!("{} already exists", to.display()),
                });
            }
            Conflict::Skip => return Ok(Pasting::Skipped),
            Conflict::Overwrite => {
                return replace_existing(from, &to, cut, measure, progress, cancel);
            }
            Conflict::KeepBoth => free_name(&to, from.is_dir()),
        }
    } else {
        to
    };
    match paste(from, &to, cut, measure, progress, cancel)? {
        Flow::Done => Ok(Pasting::Pasted(to)),
        Flow::Cancelled => Ok(Pasting::Cancelled),
    }
}

fn replace_existing(
    from: &Path,
    to: &Path,
    cut: bool,
    measure: Measure,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Pasting, OpError> {
    let aside = free_name(to, from.is_dir());
    fs::rename(to, &aside).map_err(|e| OpError {
        issue: OpIssue {
            path: to.to_path_buf(),
            reason: e.to_string(),
        },
        message: format!("Can't replace {}: {e}", to.display()),
    })?;
    match paste(from, to, cut, measure, progress, cancel) {
        Ok(Flow::Done) => {
            let _ = remove(&aside);
            Ok(Pasting::Pasted(to.to_path_buf()))
        }
        Ok(Flow::Cancelled) => {
            if fs::rename(&aside, to).is_err() {
                return Err(OpError {
                    issue: OpIssue {
                        path: aside.clone(),
                        reason: "couldn't restore the old item".into(),
                    },
                    message: format!(
                        "Operation cancelled; the old item is at {}",
                        aside.display()
                    ),
                });
            }
            Ok(Pasting::Cancelled)
        }
        Err(err) => {
            if fs::rename(&aside, to).is_err() {
                return Err(OpError {
                    message: format!("{}; the old item is at {}", err.message, aside.display()),
                    issue: err.issue,
                });
            }
            Err(err)
        }
    }
}

fn paste(
    from: &Path,
    to: &Path,
    cut: bool,
    measure: Measure,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Flow, OpError> {
    let result = if cut {
        move_path(from, to, measure, progress, cancel)
    } else {
        copy_path(from, to, progress, cancel)
    };
    result.map_err(|err| {
        let message = format!(
            "Can't {} {}: {}",
            if cut { "move" } else { "copy" },
            from.display(),
            err.issue.reason
        );
        OpError {
            issue: err.issue,
            message,
        }
    })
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
fn move_path(
    from: &Path,
    to: &Path,
    measure: Measure,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Flow, OpError> {
    match fs::rename(from, to) {
        Ok(()) => {
            progress.complete(measure.items, measure.bytes);
            Ok(Flow::Done)
        }
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            match copy_path(from, to, progress, cancel)? {
                Flow::Cancelled => Ok(Flow::Cancelled),
                Flow::Done => {
                    remove(from).map_err(|e| io_failure(from, &e))?;
                    Ok(Flow::Done)
                }
            }
        }
        Err(e) => Err(io_failure(from, &e)),
    }
}

fn remove_tracked(
    path: &Path,
    top: &Path,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Flow, OpError> {
    if cancel.load(AtomicOrdering::Relaxed) {
        return Ok(Flow::Cancelled);
    }
    let meta = fs::symlink_metadata(path).map_err(|e| delete_failure(top, path, &e))?;
    if meta.is_dir() {
        let read = fs::read_dir(path).map_err(|e| delete_failure(top, path, &e))?;
        for item in read {
            if cancel.load(AtomicOrdering::Relaxed) {
                return Ok(Flow::Cancelled);
            }
            let item = item.map_err(|e| delete_failure(top, path, &e))?;
            match remove_tracked(&item.path(), top, progress, cancel)? {
                Flow::Cancelled => return Ok(Flow::Cancelled),
                Flow::Done => {}
            }
        }
        if cancel.load(AtomicOrdering::Relaxed) {
            return Ok(Flow::Cancelled);
        }
        fs::remove_dir(path).map_err(|e| delete_failure(top, path, &e))?;
        progress.complete(1, 0);
    } else {
        let bytes = if meta.file_type().is_file() {
            meta.len()
        } else {
            0
        };
        fs::remove_file(path).map_err(|e| delete_failure(top, path, &e))?;
        progress.complete(1, bytes);
    }
    Ok(Flow::Done)
}

fn copy_path(
    from: &Path,
    to: &Path,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Flow, OpError> {
    if cancel.load(AtomicOrdering::Relaxed) {
        return Ok(Flow::Cancelled);
    }
    let meta = fs::metadata(from).map_err(|e| io_failure(from, &e))?;
    if meta.is_dir() {
        let result = (|| {
            fs::create_dir(to).map_err(|e| io_failure(to, &e))?;
            let read = fs::read_dir(from).map_err(|e| io_failure(from, &e))?;
            for item in read {
                if cancel.load(AtomicOrdering::Relaxed) {
                    return Ok(Flow::Cancelled);
                }
                let item = item.map_err(|e| io_failure(from, &e))?;
                match copy_path(&item.path(), &to.join(item.file_name()), progress, cancel)? {
                    Flow::Cancelled => return Ok(Flow::Cancelled),
                    Flow::Done => {}
                }
            }
            progress.complete(1, 0);
            Ok(Flow::Done)
        })();
        match result {
            Ok(Flow::Done) => Ok(Flow::Done),
            other => {
                let _ = fs::remove_dir_all(to);
                other
            }
        }
    } else {
        copy_file(from, to, progress, cancel)
    }
}

fn copy_file(
    from: &Path,
    to: &Path,
    progress: &mut Reporter<'_>,
    cancel: &AtomicBool,
) -> Result<Flow, OpError> {
    let meta = fs::metadata(from).map_err(|e| io_failure(from, &e))?;
    let mut reader = fs::File::open(from).map_err(|e| io_failure(from, &e))?;
    let mut writer = fs::File::create(to).map_err(|e| io_failure(to, &e))?;
    let mut buf = [0u8; COPY_CHUNK];
    let flow = loop {
        if cancel.load(AtomicOrdering::Relaxed) {
            break Flow::Cancelled;
        }
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                drop(writer);
                let _ = fs::remove_file(to);
                return Err(io_failure(from, &e));
            }
        };
        if n == 0 {
            break Flow::Done;
        }
        if let Err(e) = writer.write_all(&buf[..n]) {
            drop(writer);
            let _ = fs::remove_file(to);
            return Err(io_failure(to, &e));
        }
        progress.add_bytes(n as u64);
    };
    drop(writer);
    if flow == Flow::Cancelled {
        let _ = fs::remove_file(to);
        return Ok(Flow::Cancelled);
    }
    if let Err(e) = fs::set_permissions(to, meta.permissions()) {
        let _ = fs::remove_file(to);
        return Err(io_failure(to, &e));
    }
    progress.item_done();
    Ok(Flow::Done)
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

    fn fresh_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("corrodex-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn batch_entry(dir: &Path, name: &str, folder: bool) -> Entry {
        Entry {
            name: name.to_owned(),
            path: dir.join(name),
            dir: folder,
            size: 0,
            modified: None,
            created: None,
        }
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
        for (a, b, expected) in [
            ("file2", "file10", Ordering::Less),
            ("File2", "file10", Ordering::Less),
            ("alpha", "Beta", Ordering::Less),
            ("file02", "file2", Ordering::Equal),
            ("a", "a.txt", Ordering::Less),
            ("Ärger2", "ärger10", Ordering::Less),
            ("file0002", "file02", Ordering::Equal),
            ("file2a", "file2b", Ordering::Less),
            ("file2", "file2.txt", Ordering::Less),
            ("file2a", "file2", Ordering::Greater),
        ] {
            assert_eq!(name_cmp(a, b), expected, "{a:?} vs {b:?}");
        }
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
    fn dir_contents_counts_every_descendant_and_file_bytes_recursively() {
        let dir = fresh_dir("contents-count");
        fs::create_dir_all(dir.join("sub/deep")).unwrap();
        fs::write(dir.join("a.txt"), b"abc").unwrap();
        fs::write(dir.join("sub/b.txt"), b"hello").unwrap();
        fs::write(dir.join("sub/deep/c.txt"), b"xy").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("sub"), dir.join("link")).unwrap();

        let cancel = AtomicBool::new(false);
        let contents = dir_contents(dir.clone(), |_| {}, &cancel);
        assert_eq!(contents.path, dir);
        assert!(!contents.cancelled);
        assert!(contents.error.is_none());
        assert_eq!(contents.items, if cfg!(unix) { 6 } else { 5 });
        assert_eq!(contents.bytes, 10);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dir_contents_reports_final_counts_through_progress() {
        let dir = fresh_dir("contents-progress");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.txt"), b"abc").unwrap();
        fs::write(dir.join("sub/b.txt"), b"hello").unwrap();

        let cancel = AtomicBool::new(false);
        let mut progress = Vec::new();
        let contents = dir_contents(dir.clone(), |step| progress.push(step), &cancel);
        assert_eq!(
            progress.last().copied(),
            Some(DirProgress {
                items: contents.items,
                bytes: contents.bytes,
            })
        );
        assert_eq!(
            contents.items, 3,
            "a.txt, sub, and sub/b.txt are all descendants"
        );
        assert_eq!(contents.bytes, 8);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dir_contents_stops_when_cancelled_before_or_during_the_walk() {
        let dir = fresh_dir("contents-cancel");
        for index in 0..64 {
            fs::write(dir.join(format!("f{index:02}.txt")), b"x").unwrap();
        }

        let pre = AtomicBool::new(true);
        let mut calls = 0;
        let contents = dir_contents(dir.clone(), |_| calls += 1, &pre);
        assert!(contents.cancelled);
        assert_eq!(contents.items, 0);
        assert_eq!(contents.bytes, 0);
        assert_eq!(calls, 0);

        let mid = AtomicBool::new(false);
        let contents = dir_contents(
            dir.clone(),
            |step| {
                if step.items >= 32 {
                    mid.store(true, AtomicOrdering::Relaxed);
                }
            },
            &mid,
        );
        assert!(contents.cancelled);
        assert_eq!(contents.items, 32);
        assert_eq!(contents.bytes, 32);
        assert!(contents.error.is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    fn expected_account(id: u32, file: &str) -> String {
        let contents = fs::read_to_string(file).unwrap_or_default();
        for line in contents.lines() {
            let fields: Vec<&str> = line.split(':').collect();
            if fields.len() > 2 && fields[2] == id.to_string() {
                return fields[0].to_owned();
            }
        }
        id.to_string()
    }

    #[test]
    fn file_properties_reads_a_real_file() {
        let dir = temp_tree("props-file");
        let file = dir.join("b.txt");
        let props = file_properties(&file).expect("file properties");
        assert_eq!(props.path, file);
        assert_eq!(props.name, "b.txt");
        assert_eq!(props.kind, EntryKind::File);
        assert_eq!(props.kind.label(), "File");
        assert_eq!(props.size, 5);
        assert!(props.modified.is_some());
        assert!(props.accessed.is_some());

        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
            let props = file_properties(&file).expect("file properties");
            assert_eq!(props.permissions.as_deref(), Some("rw-r----- (0640)"));
            assert_eq!(props.mode, Some(0o640));
            let meta = fs::metadata(&file).unwrap();
            assert_eq!(
                props.owner,
                Some(expected_account(meta.uid(), "/etc/passwd"))
            );
            assert_eq!(
                props.group,
                Some(expected_account(meta.gid(), "/etc/group"))
            );
        }
        #[cfg(not(unix))]
        {
            assert!(props.permissions.is_some());
            assert!(props.mode.is_none());
            assert!(props.owner.is_none());
            assert!(props.group.is_none());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_properties_reads_a_real_folder() {
        let dir = fresh_dir("props-folder");
        let folder = dir.join("sub");
        fs::create_dir(&folder).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
        }
        let props = file_properties(&folder).expect("folder properties");
        assert_eq!(props.path, folder);
        assert_eq!(props.name, "sub");
        assert_eq!(props.kind, EntryKind::Folder);
        assert_eq!(props.kind.label(), "Folder");
        assert_eq!(props.size, fs::metadata(&folder).unwrap().len());
        #[cfg(unix)]
        {
            assert_eq!(props.permissions.as_deref(), Some("rwxr-x--- (0750)"));
            assert_eq!(props.mode, Some(0o750));
        }
        #[cfg(not(unix))]
        assert!(props.permissions.is_some());
        assert!(props.modified.is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn file_properties_formats_special_permission_bits() {
        use std::os::unix::fs::PermissionsExt;
        let dir = fresh_dir("props-bits");
        let file = dir.join("bits");
        fs::write(&file, b"x").unwrap();
        for (mode, expected) in [
            (0o4755, "rwsr-xr-x (4755)"),
            (0o2644, "rw-r-Sr-- (2644)"),
            (0o1777, "rwxrwxrwt (1777)"),
            (0o1666, "rw-rw-rwT (1666)"),
        ] {
            fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
            let props = file_properties(&file).expect("file properties");
            assert_eq!(props.permissions.as_deref(), Some(expected), "{mode:o}");
            assert_eq!(props.mode, Some(mode), "{mode:o}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_properties_reports_a_missing_path() {
        let missing =
            std::env::temp_dir().join(format!("corrodex-props-missing-{}", std::process::id()));
        let _ = fs::remove_file(&missing);
        let error = file_properties(&missing).expect_err("a missing path");
        let detail = fs::metadata(&missing).unwrap_err().to_string();
        assert_eq!(
            error,
            format!("Can't read properties for {}: {detail}", missing.display())
        );
    }

    #[test]
    fn entry_kind_labels_file_folder_and_other() {
        assert_eq!(EntryKind::File.label(), "File");
        assert_eq!(EntryKind::Folder.label(), "Folder");
        assert_eq!(EntryKind::Other.label(), "Other");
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

    #[test]
    fn batch_rename_plan_expands_the_three_placeholders_in_order() {
        let dir = fresh_dir("batch-plan");
        fs::write(dir.join("a.txt"), b"a").unwrap();
        fs::write(dir.join("b.md"), b"b").unwrap();
        fs::create_dir(dir.join("docs.v1")).unwrap();
        fs::write(dir.join("README"), b"r").unwrap();
        let targets = vec![
            batch_entry(&dir, "b.md", false),
            batch_entry(&dir, "a.txt", false),
            batch_entry(&dir, "docs.v1", true),
            batch_entry(&dir, "README", false),
        ];

        let plan = batch_rename_plan(&dir, &targets, "{n}-{name}.{ext}");

        assert!(plan.error.is_none(), "{:?}", plan.error);
        let rows: Vec<(&str, &str)> = plan
            .rows
            .iter()
            .map(|row| (row.old_name.as_str(), row.new_name.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("b.md", "1-b.md"),
                ("a.txt", "2-a.txt"),
                ("docs.v1", "3-docs.v1."),
                ("README", "4-README."),
            ]
        );
        assert_eq!(plan.rows[0].from, dir.join("b.md"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_plan_scans_once_and_keeps_unknown_placeholders() {
        let dir = fresh_dir("batch-scan");
        fs::write(dir.join("{n}.txt"), b"x").unwrap();
        let targets = vec![batch_entry(&dir, "{n}.txt", false)];

        let plan = batch_rename_plan(&dir, &targets, "{n}-{name}-{ext}-{other}");
        assert!(plan.error.is_none(), "{:?}", plan.error);
        assert_eq!(plan.rows[0].new_name, "1-{n}-txt-{other}");

        let plan = batch_rename_plan(&dir, &targets, "{unknown}-{name}");
        assert!(plan.error.is_none(), "{:?}", plan.error);
        assert_eq!(plan.rows[0].new_name, "{unknown}-{n}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_plan_allows_unchanged_rows() {
        let dir = fresh_dir("batch-unchanged");
        fs::create_dir(dir.join("docs")).unwrap();
        fs::write(dir.join("a.txt"), b"a").unwrap();
        let targets = vec![
            batch_entry(&dir, "docs", true),
            batch_entry(&dir, "a.txt", false),
        ];

        let plan = batch_rename_plan(&dir, &targets, "{name}");

        assert!(plan.error.is_none(), "{:?}", plan.error);
        let names: Vec<&str> = plan.rows.iter().map(|row| row.new_name.as_str()).collect();
        assert_eq!(names, ["docs", "a"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_plan_reports_empty_and_bad_patterns_while_keeping_rows() {
        let dir = fresh_dir("batch-empty");
        let targets = vec![
            batch_entry(&dir, "a.txt", false),
            batch_entry(&dir, "b.txt", false),
        ];

        let plan = batch_rename_plan(&dir, &targets, "   ");
        assert_eq!(plan.error.as_deref(), Some("Enter a pattern"));
        assert_eq!(plan.rows.len(), 2);
        assert_eq!(plan.rows[0].old_name, "a.txt");
        assert_eq!(plan.rows[1].old_name, "b.txt");
        assert_eq!(plan.rows[0].new_name, "");

        let plan = batch_rename_plan(&dir, &targets, "sub/{name}");
        assert_eq!(plan.error.as_deref(), Some(BAD_NAME));
        assert_eq!(plan.rows[0].new_name, "sub/a");
        assert_eq!(plan.rows[1].new_name, "sub/b");

        let plan = batch_rename_plan(&dir, &targets, " {name} ");
        assert!(plan.error.is_none(), "{:?}", plan.error);
        assert_eq!(plan.rows[0].new_name, "a");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_plan_refuses_an_existing_target() {
        let dir = fresh_dir("batch-exists");
        fs::write(dir.join("a.txt"), b"a").unwrap();
        fs::write(dir.join("b.txt"), b"existing").unwrap();
        let targets = vec![batch_entry(&dir, "a.txt", false)];

        let plan = batch_rename_plan(&dir, &targets, "b.txt");

        assert!(
            plan.error
                .as_deref()
                .is_some_and(|error| error.contains("already exists")),
            "{:?}",
            plan.error
        );
        assert_eq!(plan.rows[0].new_name, "b.txt");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_plan_refuses_duplicate_generated_names() {
        let dir = fresh_dir("batch-duplicate");
        let targets = vec![
            batch_entry(&dir, "a.txt", false),
            batch_entry(&dir, "b.txt", false),
        ];

        let plan = batch_rename_plan(&dir, &targets, "same.txt");

        assert!(
            plan.error
                .as_deref()
                .is_some_and(|error| error.contains("more than once")),
            "{:?}",
            plan.error
        );
        let names: Vec<&str> = plan.rows.iter().map(|row| row.new_name.as_str()).collect();
        assert_eq!(names, ["same.txt", "same.txt"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_op_renames_every_pair_and_selects_the_new_paths() {
        let dir = fresh_dir("batch-op");
        fs::write(dir.join("a.txt"), b"a").unwrap();
        fs::write(dir.join("b.txt"), b"b").unwrap();

        let done = run_op(Op::BatchRename {
            renames: vec![
                RenamePair {
                    from: dir.join("a.txt"),
                    to: dir.join("1-a.txt"),
                },
                RenamePair {
                    from: dir.join("b.txt"),
                    to: dir.join("2-b.txt"),
                },
            ],
        });

        assert!(done.error.is_none(), "{:?}", done.error);
        assert!(done.issues.is_empty());
        assert_eq!(done.select, vec![dir.join("1-a.txt"), dir.join("2-b.txt")]);
        assert!(!dir.join("a.txt").exists() && !dir.join("b.txt").exists());
        assert_eq!(fs::read(dir.join("1-a.txt")).unwrap(), b"a");
        assert_eq!(fs::read(dir.join("2-b.txt")).unwrap(), b"b");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_rename_op_refuses_conflicts_before_touching_any_file() {
        let dir = fresh_dir("batch-op-conflict");
        fs::write(dir.join("a.txt"), b"a").unwrap();
        fs::write(dir.join("b.txt"), b"b").unwrap();
        fs::write(dir.join("taken.txt"), b"keep").unwrap();

        let done = run_op(Op::BatchRename {
            renames: vec![
                RenamePair {
                    from: dir.join("a.txt"),
                    to: dir.join("fresh.txt"),
                },
                RenamePair {
                    from: dir.join("b.txt"),
                    to: dir.join("taken.txt"),
                },
            ],
        });
        assert!(
            done.error
                .as_deref()
                .is_some_and(|error| error.contains("already exists")),
            "{:?}",
            done.error
        );
        assert_eq!(done.select, Vec::<PathBuf>::new());
        assert_eq!(
            done.issues,
            vec![OpIssue {
                path: dir.join("taken.txt"),
                reason: "already exists".into(),
            }]
        );
        assert!(dir.join("a.txt").is_file() && !dir.join("fresh.txt").exists());
        assert_eq!(fs::read(dir.join("b.txt")).unwrap(), b"b");
        assert_eq!(fs::read(dir.join("taken.txt")).unwrap(), b"keep");

        let done = run_op(Op::BatchRename {
            renames: vec![
                RenamePair {
                    from: dir.join("a.txt"),
                    to: dir.join("same.txt"),
                },
                RenamePair {
                    from: dir.join("b.txt"),
                    to: dir.join("same.txt"),
                },
            ],
        });
        assert!(
            done.error
                .as_deref()
                .is_some_and(|error| error.contains("more than once")),
            "{:?}",
            done.error
        );
        assert_eq!(
            done.issues,
            vec![OpIssue {
                path: dir.join("same.txt"),
                reason: "duplicate destination".into(),
            }]
        );
        assert!(dir.join("a.txt").is_file() && dir.join("b.txt").is_file());
        assert!(!dir.join("same.txt").exists());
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
    fn link_errors_leave_existing_content_and_missing_targets_untouched() {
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

        let missing = dir.join("gone.txt");
        for (kind, name) in [(LinkKind::Symbolic, "symbolic"), (LinkKind::Hard, "hard")] {
            let target = dir.join(format!("{name}-missing-link"));
            let done = run_op(Op::Link {
                from: missing.clone(),
                to: target.clone(),
                kind,
            });
            assert!(done.error.is_some(), "{kind:?}");
            assert!(done.select.is_empty());
            assert!(fs::symlink_metadata(&target).is_err(), "{kind:?}");
        }

        #[cfg(unix)]
        {
            let target = dir.join("alpha-hard");
            let done = run_op(Op::Link {
                from: dir.join("alpha"),
                to: target.clone(),
                kind: LinkKind::Hard,
            });
            assert!(done.error.is_some());
            assert!(done.select.is_empty());
            assert!(fs::symlink_metadata(&target).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paste_asks_and_lists_every_conflict_without_touching_anything() {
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

        let many = temp_tree("paste-ask-many");
        let many_dest = many.join("dest");
        fs::create_dir(&many_dest).unwrap();
        fs::write(many_dest.join("b.txt"), b"keep").unwrap();
        fs::create_dir(many_dest.join("alpha")).unwrap();
        let done = run_op(Op::Paste {
            from: vec![many.join("alpha"), many.join("b.txt")],
            dir: many_dest.clone(),
            cut: false,
            on_conflict: Conflict::Ask,
        });
        assert!(done.error.is_none());
        assert_eq!(
            done.conflicts,
            vec![many_dest.join("alpha"), many_dest.join("b.txt")]
        );
        assert!(done.select.is_empty());
        assert_eq!(fs::read(many_dest.join("b.txt")).unwrap(), b"keep");
        assert!(many_dest.join("alpha").is_dir());
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(many).unwrap();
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
    fn keep_both_lands_under_the_next_free_name_and_counts_past_taken_suffixes() {
        let dir = temp_tree("paste-both");
        let dest = dir.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("b.txt"), b"keep").unwrap();

        for expected in ["b (1).txt", "b (2).txt"] {
            let done = run_op(Op::Paste {
                from: vec![dir.join("b.txt")],
                dir: dest.clone(),
                cut: false,
                on_conflict: Conflict::KeepBoth,
            });
            assert!(done.error.is_none());
            assert_eq!(done.select, vec![dest.join(expected)]);
            assert_eq!(fs::read(dest.join(expected)).unwrap(), b"hello");
        }
        assert_eq!(fs::read(dest.join("b.txt")).unwrap(), b"keep");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keep_both_treats_folders_and_hidden_names_as_one_piece() {
        let folder = temp_tree("paste-both-folder");
        let dest = folder.join("dest");
        fs::create_dir_all(dest.join("v1.2")).unwrap();
        fs::create_dir(folder.join("v1.2")).unwrap();
        let done = run_op(Op::Paste {
            from: vec![folder.join("v1.2")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::KeepBoth,
        });
        assert_eq!(done.select, vec![dest.join("v1.2 (1)")]);
        assert!(dest.join("v1.2 (1)").is_dir());

        let hidden = temp_tree("paste-both-hidden");
        let dest = hidden.join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join(".bashrc"), b"keep").unwrap();
        fs::write(hidden.join(".bashrc"), b"new").unwrap();
        let done = run_op(Op::Paste {
            from: vec![hidden.join(".bashrc")],
            dir: dest.clone(),
            cut: false,
            on_conflict: Conflict::KeepBoth,
        });
        assert_eq!(done.select, vec![dest.join(".bashrc (1)")]);
        assert_eq!(fs::read(dest.join(".bashrc")).unwrap(), b"keep");
        assert_eq!(fs::read(dest.join(".bashrc (1)")).unwrap(), b"new");
        fs::remove_dir_all(folder).unwrap();
        fs::remove_dir_all(hidden).unwrap();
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
        assert!(done.conflicts.is_empty());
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
    fn progress_reports_totals_in_batches_and_finishes() {
        let base = fresh_dir("op-progress");
        let source = base.join("many");
        fs::create_dir_all(&source).unwrap();
        for i in 0..20 {
            fs::write(source.join(format!("f{i}.txt")), b"0123456789").unwrap();
        }
        let dest = base.join("dest");
        fs::create_dir_all(&dest).unwrap();
        let mut snapshots = Vec::new();
        let cancel = AtomicBool::new(false);
        let done = run_op_with(
            Op::Paste {
                from: vec![source.clone()],
                dir: dest.clone(),
                cut: false,
                on_conflict: Conflict::Ask,
            },
            |progress| snapshots.push(progress),
            &cancel,
        );
        assert!(done.error.is_none(), "{:?}", done.error);
        assert!(!done.cancelled && done.issues.is_empty());
        assert_eq!(done.select, vec![dest.join("many")]);

        let first = snapshots.first().expect("initial progress");
        assert_eq!(first.kind, OpKind::Copy);
        assert_eq!((first.items_done, first.items_total), (0, 21));
        assert_eq!((first.bytes_done, first.bytes_total), (0, 200));
        assert_eq!(first.elapsed, Duration::ZERO);

        let last = snapshots.last().expect("final progress");
        assert_eq!(last.kind, OpKind::Copy);
        assert_eq!((last.items_done, last.items_total), (21, 21));
        assert_eq!((last.bytes_done, last.bytes_total), (200, 200));
        assert!(last.elapsed >= first.elapsed);

        assert!(
            snapshots.len() > 2 && snapshots.len() < 21,
            "{}",
            snapshots.len()
        );
        let intermediate: Vec<u64> = snapshots[1..snapshots.len() - 1]
            .iter()
            .map(|progress| progress.items_done)
            .collect();
        assert!(
            intermediate.iter().any(|&done| done > 0 && done < 21),
            "{intermediate:?}"
        );
        assert!(
            snapshots
                .windows(2)
                .all(|pair| pair[0].items_done <= pair[1].items_done)
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn cancelling_a_copy_cleans_the_partial_destination_and_keeps_the_source() {
        let base = fresh_dir("op-cancel-copy");
        let source = base.join("big.bin");
        let len = PROGRESS_BYTE_BATCH as usize + COPY_CHUNK * 2;
        let content = vec![7u8; len];
        fs::write(&source, &content).unwrap();
        let dest = base.join("dest");
        fs::create_dir_all(&dest).unwrap();
        let cancel = AtomicBool::new(false);
        let mut triggered = false;
        let done = run_op_with(
            Op::Paste {
                from: vec![source.clone()],
                dir: dest.clone(),
                cut: false,
                on_conflict: Conflict::Ask,
            },
            |progress| {
                if progress.bytes_done >= PROGRESS_BYTE_BATCH {
                    cancel.store(true, AtomicOrdering::Relaxed);
                    triggered = true;
                }
            },
            &cancel,
        );
        assert!(triggered, "progress should report before the copy finishes");
        assert!(done.cancelled);
        assert!(done.error.is_none(), "{:?}", done.error);
        assert!(done.select.is_empty());
        assert!(done.issues.is_empty());
        assert!(
            !dest.join("big.bin").exists(),
            "the partial destination is cleaned up"
        );
        assert_eq!(fs::read(&source).unwrap(), content);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn cancelling_a_delete_stops_partway_through_a_folder() {
        let base = fresh_dir("op-cancel-delete");
        let tree = base.join("tree");
        fs::create_dir(&tree).unwrap();
        for i in 0..10 {
            fs::write(tree.join(format!("f{i}.txt")), b"abc").unwrap();
        }
        let cancel = AtomicBool::new(false);
        let mut snapshots = Vec::new();
        let done = run_op_with(
            Op::Delete {
                paths: vec![tree.clone()],
            },
            |progress| {
                snapshots.push(progress.clone());
                if progress.items_done >= PROGRESS_ITEM_BATCH {
                    cancel.store(true, AtomicOrdering::Relaxed);
                }
            },
            &cancel,
        );
        assert!(done.cancelled);
        assert!(done.error.is_none(), "{:?}", done.error);
        assert!(
            tree.is_dir(),
            "the folder stays until its contents are gone"
        );
        assert_eq!(fs::read_dir(&tree).unwrap().count(), 2);
        let first = snapshots.first().expect("initial progress");
        assert_eq!(first.kind, OpKind::Delete);
        assert_eq!(first.kind.label(), "Deleting");
        assert_eq!((first.items_total, first.bytes_total), (11, 30));
        assert_eq!(snapshots.last().unwrap().items_done, 8);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_rename_move_completes_the_measured_progress_at_once() {
        let base = fresh_dir("op-move-progress");
        let source = base.join("moved.txt");
        fs::write(&source, b"hello").unwrap();
        let dest = base.join("dest");
        fs::create_dir_all(&dest).unwrap();
        let mut snapshots = Vec::new();
        let cancel = AtomicBool::new(false);
        let done = run_op_with(
            Op::Paste {
                from: vec![source.clone()],
                dir: dest.clone(),
                cut: true,
                on_conflict: Conflict::Ask,
            },
            |progress| snapshots.push(progress),
            &cancel,
        );
        assert!(done.error.is_none(), "{:?}", done.error);
        assert!(!done.cancelled && done.cut);
        let first = snapshots.first().expect("initial progress");
        assert_eq!(first.kind, OpKind::Move);
        assert_eq!((first.items_total, first.bytes_total), (1, 5));
        let last = snapshots.last().expect("final progress");
        assert_eq!((last.items_done, last.items_total), (1, 1));
        assert_eq!((last.bytes_done, last.bytes_total), (5, 5));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn operation_failures_keep_an_issue_with_path_and_concise_reason() {
        let dir = temp_tree("op-issues");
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
        assert_eq!(
            done.issues,
            vec![OpIssue {
                path: dir.join("b.txt"),
                reason: "Already in this folder".into(),
            }]
        );
        assert!(!done.cancelled);

        let missing = dir.join("gone.txt");
        let expected_reason = fs::symlink_metadata(&missing).unwrap_err().to_string();
        let done = run_op(Op::Delete {
            paths: vec![missing.clone()],
        });
        assert!(
            done.error
                .as_deref()
                .is_some_and(|error| error.contains("Can't delete"))
        );
        assert!(!done.cancelled);
        assert_eq!(
            done.issues,
            vec![OpIssue {
                path: missing,
                reason: expected_reason,
            }]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn run_op_wrapper_still_runs_without_progress_or_cancellation() {
        let dir = temp_tree("op-wrapper");
        let made = dir.join("made");
        let done = run_op(Op::NewFolder {
            dir: dir.clone(),
            name: "made".into(),
        });
        assert!(done.error.is_none());
        assert!(!done.cancelled);
        assert!(done.issues.is_empty());
        assert_eq!(done.select, vec![made.clone()]);
        assert!(made.is_dir());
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
