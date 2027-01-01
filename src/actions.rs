//! Selection, navigation, clipboard, prompts and the keyboard map.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::{
    Clip, Fnav, Prompt, TypeAhead, absolute, apply_settings, close_properties, cycle_sort,
    flip_sort, home, open_chooser, refresh, request_find, resort, show_properties,
    toggle_folders_first, toggle_pin,
};
use crate::files::{
    self, AddressCandidate, Conflict, Entry, LinkKind, Op, RenamePair, Sort, resolve_path,
};
use crate::keymap::{Action, chord_of};
use crate::navigation::{Page, back, forward, jump_page, leave_page, navigate};
use crate::opener::{self, DesktopApp, OpenChoice, OpenKey, OpenTargets};

fn row_position(s: &Fnav) -> (usize, Option<usize>) {
    let rows = s.rows();
    (
        rows.len(),
        s.selected
            .lead()
            .and_then(|path| rows.iter().position(|e| e.path == path)),
    )
}

pub(crate) fn move_selection(s: &mut Fnav, delta: isize) {
    if s.page != Page::Folder {
        return;
    }
    let (len, current) = row_position(s);
    let len = len as isize;
    if len == 0 {
        s.selected.clear();
        return;
    }
    let next = match (current, delta) {
        (Some(i), _) => (i as isize + delta).rem_euclid(len) as usize,
        (None, d) if d > 0 => 0,
        (None, _) => (len - 1) as usize,
    };
    if let Some(path) = s.rows().get(next).map(|e| e.path.clone()) {
        s.selected.select(path);
    }
}

const UNMEASURED_PAGE_ROWS: usize = 10;

fn page_rows(s: &Fnav) -> usize {
    let span = s.visible.end.saturating_sub(s.visible.start);
    if span == 0 {
        UNMEASURED_PAGE_ROWS
    } else {
        span
    }
}

pub(crate) fn page_selection(s: &mut Fnav, dir: isize) {
    if s.page != Page::Folder {
        return;
    }
    let step = page_rows(s) as isize;
    let (len, current) = row_position(s);
    if len == 0 {
        s.selected.clear();
        return;
    }
    let next = match current {
        Some(i) => (i as isize + dir.signum() * step).clamp(0, len as isize - 1) as usize,
        None if dir > 0 => 0,
        None => len - 1,
    };
    if let Some(path) = s.rows().get(next).map(|e| e.path.clone()) {
        s.selected.select(path);
    }
}

fn extend_page_selection(s: &mut Fnav, dir: isize) {
    if s.selected.lead().is_none() {
        return page_selection(s, dir);
    }
    extend_selection(s, dir.signum() * page_rows(s) as isize);
}

/// Extends the selection one row past the lead, as Shift+Arrow does: the anchor stays, so
/// the range grows and shrinks from where it started. Clamps at the ends instead of wrapping.
pub(crate) fn extend_selection(s: &mut Fnav, delta: isize) {
    if s.page != Page::Folder {
        return;
    }
    let (len, lead) = row_position(s);
    if len == 0 {
        return;
    }
    let Some(lead) = lead else {
        return move_selection(s, delta);
    };
    let next = (lead as isize + delta).clamp(0, len as isize - 1) as usize;
    let path = s.rows()[next].path.clone();
    let rows = if s.search.text.is_empty() {
        &s.entries
    } else {
        &s.hits
    };
    s.selected.range(&path, rows);
}

pub(crate) fn reveal_selected(s: &Fnav, tx: &mut Tx) {
    if let Some(entry) = s.selected_entry() {
        tx.scroll_into_view(s.key_of(entry));
    }
}

/// A left press on a row: plain replaces, Cmd/Ctrl toggles, Shift extends from the anchor.
/// With single-click opening on, a plain press also opens the row; the modified presses keep
/// selecting.
pub(crate) fn select_path(s: &mut Fnav, path: &Path) {
    if s.page != Page::Folder || !s.rows().iter().any(|e| e.path == path) {
        return;
    }
    s.typeahead = None;
    if s.held.shift {
        let rows = if s.search.text.is_empty() {
            &s.entries
        } else {
            &s.hits
        };
        s.selected.range(path, rows);
    } else if s.held.cmd || s.held.ctrl {
        s.selected.toggle(path);
    } else {
        s.selected.select(path.to_path_buf());
        if s.single_click {
            open_path(s, path);
        }
    }
}

/// A secondary press: the row becomes the lead, joining the set only if it wasn't in it.
pub(crate) fn focus_row(s: &mut Fnav, path: &Path) {
    if s.page != Page::Folder {
        return;
    }
    s.typeahead = None;
    s.selected.focus(path);
}

pub(crate) fn up(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    // A relative folder like "." has an empty parent; navigating there can't be scanned.
    if let Some(parent) = s.dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        let parent = parent.to_path_buf();
        navigate(s, parent);
    }
}

pub(crate) fn open_path(s: &mut Fnav, path: &Path) {
    if s.page != Page::Folder {
        return;
    }
    let Some(entry) = s.rows().iter().find(|e| e.path == path) else {
        return;
    };
    let (dir, path) = (entry.dir, entry.path.clone());
    if dir {
        navigate(s, path);
    } else {
        open_paths(s, vec![path]);
    }
}

/// Opens the whole selection: every selected file launches, and folders get their own tab
/// once tabs exist - until then the lead folder (or the first one) opens in place.
pub(crate) fn open_selected(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    let entries: Vec<(PathBuf, bool)> = s
        .selected_entries()
        .iter()
        .map(|entry| (entry.path.clone(), entry.dir))
        .collect();
    let lead = s.selected.lead().map(Path::to_path_buf);
    let (files, folder) = open_plan(&entries, lead.as_deref());
    if !files.is_empty() {
        open_paths(s, files);
    }
    if let Some(dir) = folder {
        navigate(s, dir);
    }
}

/// What opening a selection does: every file launches, and one folder is entered (the lead's,
/// or the first) until folders get tabs of their own.
pub(crate) fn open_plan(
    entries: &[(PathBuf, bool)],
    lead: Option<&Path>,
) -> (Vec<PathBuf>, Option<PathBuf>) {
    let mut files = Vec::new();
    let mut folder = None;
    for (path, dir) in entries {
        if *dir {
            if folder.is_none() || lead == Some(path.as_path()) {
                folder = Some(path.clone());
            }
        } else {
            files.push(path.clone());
        }
    }
    (files, folder)
}

pub(crate) struct OpenFailure(pub(crate) String);

impl std::fmt::Display for OpenFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub(crate) struct OpenLookup {
    pub(crate) key: OpenKey,
    pub(crate) targets: OpenTargets,
}

pub(crate) enum OpenEvent {
    Failure(OpenFailure),
    Choose { path: PathBuf, targets: OpenTargets },
    DefaultSet { mime: String, app: DesktopApp },
    DefaultFailed(String),
}

struct OpenRequest {
    path: PathBuf,
    choice: Option<OpenChoice>,
}

enum OpenJob {
    Open(Vec<OpenRequest>),
    Choose { path: PathBuf },
    SetDefault { mime: String, app: DesktopApp },
}

enum OpenStep {
    Choose {
        path: PathBuf,
        targets: Box<OpenTargets>,
    },
    Failed(OpenFailure),
}

pub(crate) fn last_open_failure(
    paths: impl IntoIterator<Item = PathBuf>,
    mut open: impl FnMut(&Path) -> std::io::Result<()>,
) -> Option<OpenFailure> {
    let mut failure = None;
    for path in paths {
        if let Err(e) = open(&path) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            failure = Some(OpenFailure(format!("Can't open {name}: {e}")));
        }
    }
    failure
}

fn open_paths(s: &mut Fnav, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let requests = paths
        .into_iter()
        .map(|path| OpenRequest {
            choice: open_choice_for(s, &path),
            path,
        })
        .collect();
    let job = OpenJob::Open(requests);
    s.open_action.request_opt(job, run_open_job);
}

pub(crate) fn open_choice_for(s: &Fnav, path: &Path) -> Option<OpenChoice> {
    if let Some(choice) = opener::extension_key(path).and_then(|ext| s.open_overrides.get(&ext)) {
        return Some(choice.clone());
    }
    let key = opener::open_info_key(path);
    s.open_infos
        .get(&key)
        .and_then(|targets| targets.default.clone())
        .map(OpenChoice::App)
}

pub(crate) fn open_label(s: &Fnav, path: &Path) -> String {
    match open_choice_for(s, path) {
        Some(OpenChoice::App(app)) => format!("Open in {}", app.name),
        _ => "Open".to_owned(),
    }
}

pub(crate) fn request_open_lookup(s: &mut Fnav, path: &Path) {
    let key = opener::open_info_key(path);
    if s.open_infos.contains_key(&key) {
        return;
    }
    let request_path = path.to_path_buf();
    s.open_lookup
        .request((key, request_path), |(key, path)| OpenLookup {
            key,
            targets: opener::detect_targets(&path),
        });
}

pub(crate) fn open_with(s: &mut Fnav, path: &Path) {
    if s.page != Page::Folder {
        return;
    }
    let Some(entry) = s.rows().iter().find(|entry| entry.path == path) else {
        return;
    };
    if entry.dir {
        return;
    }
    let key = opener::open_info_key(path);
    if let Some(targets) = s.open_infos.get(&key).cloned() {
        open_chooser(s, path.to_path_buf(), targets);
    } else {
        let job = OpenJob::Choose {
            path: path.to_path_buf(),
        };
        s.open_action.request_opt(job, run_open_job);
    }
}

pub(crate) fn toggle_open_remember(s: &mut Fnav) {
    if let Some(Prompt::OpenWith { path, remember, .. }) = s.prompt.as_mut()
        && opener::extension_key(path).is_some()
    {
        *remember = !*remember;
    }
}

pub(crate) fn remember_open_choice(s: &mut Fnav, path: &Path, choice: OpenChoice, remember: bool) {
    let Some(ext) = opener::extension_key(path) else {
        return;
    };
    if remember {
        s.open_overrides.insert(ext, choice);
    } else {
        s.open_overrides.remove(&ext);
    }
}

fn open_prompt_context(s: &Fnav) -> Option<(PathBuf, bool)> {
    match s.prompt.as_ref()? {
        Prompt::OpenWith { path, remember, .. } => Some((path.clone(), *remember)),
        _ => None,
    }
}

pub(crate) fn choose_open_app(s: &mut Fnav, app: DesktopApp) {
    let Some((path, remember)) = open_prompt_context(s) else {
        return;
    };
    s.prompt = None;
    remember_open_choice(s, &path, OpenChoice::App(app.clone()), remember);
    let requests = vec![OpenRequest {
        path,
        choice: Some(OpenChoice::App(app)),
    }];
    let job = OpenJob::Open(requests);
    s.open_action.request_opt(job, run_open_job);
}

pub(crate) fn run_open_command(s: &mut Fnav) {
    let Some(Prompt::OpenWith {
        path,
        edit,
        remember,
        ..
    }) = s.prompt.as_ref()
    else {
        return;
    };
    let command = edit.text.trim().to_owned();
    if command.is_empty() {
        return;
    }
    let (path, remember) = (path.clone(), *remember);
    s.prompt = None;
    remember_open_choice(s, &path, OpenChoice::Command(command.clone()), remember);
    let requests = vec![OpenRequest {
        path,
        choice: Some(OpenChoice::Command(command)),
    }];
    let job = OpenJob::Open(requests);
    s.open_action.request_opt(job, run_open_job);
}

pub(crate) fn set_open_default(s: &mut Fnav, app: DesktopApp) {
    let Some(Prompt::OpenWith { targets, .. }) = s.prompt.as_ref() else {
        return;
    };
    let Some(mime) = targets.mime.clone() else {
        return;
    };
    let job = OpenJob::SetDefault { mime, app };
    s.open_action.request_opt(job, run_open_job);
}

fn run_open_job(job: OpenJob) -> Option<OpenEvent> {
    match job {
        OpenJob::Choose { path } => {
            let targets = opener::detect_targets(&path);
            Some(OpenEvent::Choose { path, targets })
        }
        OpenJob::SetDefault { mime, app } => match opener::set_default_app(&mime, &app.id) {
            Ok(()) => Some(OpenEvent::DefaultSet { mime, app }),
            Err(error) => Some(OpenEvent::DefaultFailed(format!(
                "Can't set default app: {error}"
            ))),
        },
        OpenJob::Open(requests) => run_open_steps(requests, open_request),
    }
}

fn run_open_steps(
    requests: impl IntoIterator<Item = OpenRequest>,
    mut step: impl FnMut(OpenRequest) -> Result<(), OpenStep>,
) -> Option<OpenEvent> {
    let mut failure = None;
    let mut choose = None;
    for request in requests {
        match step(request) {
            Ok(()) => {}
            Err(OpenStep::Choose { path, targets }) => {
                if choose.is_none() {
                    choose = Some((path, *targets));
                }
            }
            Err(OpenStep::Failed(failed)) => failure = Some(OpenEvent::Failure(failed)),
        }
    }
    if let Some((path, targets)) = choose {
        return Some(OpenEvent::Choose { path, targets });
    }
    failure
}

fn launch_with_choice(path: PathBuf, choice: OpenChoice) -> Result<(), OpenStep> {
    let paths = [path.clone()];
    last_open_failure(std::iter::once(path), |_| {
        opener::launch_choice(&choice, &paths)
    })
    .map_or(Ok(()), |failure| Err(OpenStep::Failed(failure)))
}

fn open_request(request: OpenRequest) -> Result<(), OpenStep> {
    let path = request.path;
    if let Some(choice) = request.choice {
        return launch_with_choice(path, choice);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let targets = opener::detect_targets(&path);
        if let Some(app) = targets.default.clone() {
            return launch_with_choice(path, OpenChoice::App(app));
        }
        Err(OpenStep::Choose {
            path,
            targets: Box::new(targets),
        })
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        last_open_failure(std::iter::once(path.clone()), opener::system_open)
            .map_or(Ok(()), |failure| Err(OpenStep::Failed(failure)))
    }
}

/// Opens the user's terminal in the open folder, reporting a spawn failure in the status bar.
pub(crate) fn open_terminal(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    if let Err(message) = opener::launch_terminal(&s.dir) {
        s.error = Some(message);
    }
}

// ── Operations ────────────────────────────────────────────────────────────────────────────────

pub(crate) fn start_op(s: &mut Fnav, op: Op) {
    if s.page != Page::Folder || s.op_pending {
        return;
    }
    s.op_pending = true;
    s.op_cancelling = false;
    s.op_progress = None;
    s.error = None;
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    s.op_rx = Some(rx);
    s.op_cancel = Some(Arc::clone(&cancel));
    let waker = s.waker.clone();
    s.op.request((op, cancel, tx, waker), |(op, cancel, tx, waker)| {
        files::run_op_with(
            op,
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

pub(crate) fn open_op_log(s: &mut Fnav) {
    s.prompt = Some(Prompt::OpLog);
}

pub(crate) fn open_properties(s: &mut Fnav, path: &Path) {
    if s.page != Page::Folder {
        return;
    }
    show_properties(s, path);
}

pub(crate) fn copy_properties_path(s: &Fnav, tx: &mut Tx) {
    let Some(path) = s.properties.as_ref().map(|panel| &panel.path) else {
        return;
    };
    tx.copy(path.display().to_string());
}

pub(crate) fn copy_selected(s: &mut Fnav, cut: bool) {
    if s.page == Page::Folder && !s.selected.is_empty() {
        s.clip = Some(Clip {
            paths: s.selected.paths().to_vec(),
            cut,
        });
    }
}

pub(crate) fn paste(s: &mut Fnav) {
    paste_with(s, Conflict::Ask);
}

pub(crate) fn paste_with(s: &mut Fnav, on_conflict: Conflict) {
    if s.page != Page::Folder {
        return;
    }
    let Some(clip) = s.clip.clone() else { return };
    start_op(
        s,
        Op::Paste {
            from: clip.paths,
            dir: s.dir.clone(),
            cut: clip.cut,
            on_conflict,
        },
    );
}

pub(crate) fn copy_selected_path(s: &Fnav, tx: &mut Tx) {
    if s.page != Page::Folder {
        return;
    }
    let paths = s
        .selected
        .paths()
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    if !paths.is_empty() {
        tx.copy(paths.join("\n"));
    }
}

/// Takes every listed row, as Cmd+A does.
pub(crate) fn select_all(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    let paths = s.rows().iter().map(|entry| entry.path.clone()).collect();
    s.selected.replace(paths);
}

pub(crate) fn toggle_hidden(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    s.show_hidden = !s.show_hidden;
    refresh(s);
}

pub(crate) fn toggle_sidebar(s: &mut Fnav) {
    s.sidebar_prefers_full = !s.sidebar_prefers_full;
}

/// Pins the selected folder to the sidebar, or unpins it.
pub(crate) fn pin_selected(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    if let Some(path) = s.selected_dir().map(Path::to_path_buf) {
        toggle_pin(s, &path);
    }
}

/// Whether a folder is on the sidebar's pinned list.
pub(crate) fn is_pinned(s: &Fnav, path: &Path) -> bool {
    s.pinned.iter().any(|pinned| pinned == path)
}

pub(crate) fn focus_search(s: &mut Fnav) {
    s.search.focused = true;
    s.search.set_selection(0, s.search.text.len());
}

pub(crate) fn clear_search(s: &mut Fnav) {
    s.search.clear();
    request_find(s);
}

/// Focuses the address bar with the current folder in it, selected for replacement.
pub(crate) fn focus_address(s: &mut Fnav) {
    if s.page != Page::Folder {
        leave_page(s);
    }
    s.address.text = s.dir.display().to_string();
    s.address.focused = true;
    s.address.set_selection(0, s.address.text.len());
    s.address_menu = None;
    s.address_complete.cancel();
}

pub(crate) fn request_address_completion(s: &mut Fnav) {
    s.address_menu = None;
    if !s.address.focused {
        s.address_complete.cancel();
        return;
    }
    let request = (s.address.text.clone(), s.dir.clone(), home());
    s.address_complete.request(request, |(typed, base, home)| {
        files::complete_address(&typed, &base, &home)
    });
}

fn move_address_selection(s: &mut Fnav, delta: isize, tx: &mut Tx) -> bool {
    let Some(menu) = s.address_menu.as_mut() else {
        return false;
    };
    let len = menu.candidates.len();
    if len == 0 {
        return false;
    }
    menu.selected = (menu.selected as isize + delta).rem_euclid(len as isize) as usize;
    let key = format!("address-suggestion-{}", menu.candidates[menu.selected].name);
    tx.scroll_into_view(key);
    true
}

pub(crate) fn accept_address_candidate(s: &mut Fnav, candidate: &AddressCandidate) {
    let Some(menu) = s.address_menu.take() else {
        return;
    };
    let from = menu.replace_from.min(s.address.text.len());
    if !s.address.text.is_char_boundary(from) {
        return;
    }
    let mut text = s.address.text[..from].to_owned();
    if text.ends_with('~') {
        text.push(std::path::MAIN_SEPARATOR);
    }
    text.push_str(&candidate.name);
    if candidate.dir {
        text.push(std::path::MAIN_SEPARATOR);
    }
    s.address.text = text;
    let end = s.address.text.len();
    s.address.set_selection(end, end);
    s.address.focused = true;
    s.address_complete.cancel();
}

fn selected_address_candidate(s: &Fnav) -> Option<AddressCandidate> {
    s.address_menu
        .as_ref()
        .and_then(|menu| menu.candidates.get(menu.selected))
        .cloned()
}

fn accept_selected_address(s: &mut Fnav) -> bool {
    let Some(candidate) = selected_address_candidate(s) else {
        return false;
    };
    accept_address_candidate(s, &candidate);
    true
}

pub(crate) fn address_key(s: &mut Fnav, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        s.address.text = s.dir.display().to_string();
        s.address_menu = None;
        s.address_complete.cancel();
        return false;
    }
    let plain = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.logo && !ev.mods.shift;
    if plain && ev.key == Key::Up {
        return move_address_selection(s, -1, tx);
    }
    if plain && ev.key == Key::Down {
        return move_address_selection(s, 1, tx);
    }
    if plain && ev.key == Key::Tab {
        return accept_selected_address(s);
    }
    false
}

/// Navigates to the typed address, or reports why it can't instead of panicking.
pub(crate) fn submit_address(s: &mut Fnav) {
    let path = absolute(resolve_path(&s.address.text, &s.dir, &home()));
    if path.is_dir() {
        s.address.focused = false;
        s.address_menu = None;
        s.address_complete.cancel();
        navigate(s, path);
        return;
    }
    if let Some(candidate) = selected_address_candidate(s) {
        if candidate.dir {
            s.address.focused = false;
            s.address_menu = None;
            s.address_complete.cancel();
            navigate(s, absolute(candidate.path));
        } else {
            s.error = Some(format!(
                "Can't open {}: not a folder",
                candidate.path.display()
            ));
        }
        return;
    }
    s.error = Some(format!("Can't open {}: not a folder", path.display()));
}

pub(crate) fn copy_current_path(s: &Fnav, tx: &mut Tx) {
    tx.copy(s.dir.display().to_string());
}

fn clean_prompt_name(s: &mut Fnav, raw: &str) -> Option<String> {
    let name = files::clean_name(raw);
    if name.is_none() {
        s.error = Some(files::BAD_NAME.into());
    }
    name
}

fn name_edit(initial: String) -> TextEdit {
    let mut edit = TextEdit::new(initial);
    edit.anchor = 0;
    edit.focus = edit.text.len();
    edit.focused = true;
    edit
}

pub(crate) fn new_folder(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    s.prompt = Some(Prompt::NewFolder(name_edit(String::new())));
}

pub(crate) fn rename_selected(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    let targets: Vec<Entry> = s.selected_entries().into_iter().cloned().collect();
    match targets.len() {
        0 => {}
        1 => {
            let name = targets[0].name.clone();
            s.prompt = Some(Prompt::Rename(name_edit(name)));
        }
        _ => {
            s.prompt = Some(Prompt::BatchRename {
                edit: name_edit(String::new()),
                targets,
            });
        }
    }
}

pub(crate) fn create_link(s: &mut Fnav, source: &Path, kind: LinkKind) {
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let suffix = match kind {
        LinkKind::Symbolic => "symlink",
        LinkKind::Hard => "hardlink",
    };
    let initial = if name.is_empty() {
        suffix.to_owned()
    } else {
        format!("{name} {suffix}")
    };
    s.prompt = Some(Prompt::Link {
        kind,
        source: source.to_path_buf(),
        edit: name_edit(initial),
    });
}

pub(crate) fn delete_selected(s: &mut Fnav) {
    if s.page != Page::Folder || s.selected.is_empty() {
        return;
    }
    s.prompt = Some(Prompt::Delete(s.selected.paths().to_vec()));
}

pub(crate) fn submit_prompt(s: &mut Fnav) {
    let Some(prompt) = s.prompt.take() else {
        return;
    };
    match prompt {
        Prompt::Delete(targets) => {
            if targets.is_empty() {
                return;
            }
            if let Some(clip) = &mut s.clip {
                clip.paths.retain(|path| !targets.contains(path));
            }
            if s.clip.as_ref().is_some_and(|clip| clip.paths.is_empty()) {
                s.clip = None;
            }
            start_op(s, Op::Delete { paths: targets });
        }
        Prompt::Conflict(_) => paste_with(s, Conflict::Overwrite),
        Prompt::OpLog => s.prompt = Some(Prompt::OpLog),
        Prompt::NewFolder(edit) => {
            let Some(name) = clean_prompt_name(s, &edit.text) else {
                s.prompt = Some(Prompt::NewFolder(edit));
                return;
            };
            start_op(
                s,
                Op::NewFolder {
                    dir: s.dir.clone(),
                    name,
                },
            );
        }
        Prompt::Rename(edit) => {
            let Some(name) = clean_prompt_name(s, &edit.text) else {
                s.prompt = Some(Prompt::Rename(edit));
                return;
            };
            let Some(entry) = s.selected_entry() else {
                return;
            };
            if entry.name == name {
                return;
            }
            let from = entry.path.clone();
            if s.clip
                .as_ref()
                .is_some_and(|clip| clip.paths.contains(&from))
            {
                s.clip = None;
            }
            let to = s.dir.join(&name);
            start_op(s, Op::Rename { from, to });
        }
        Prompt::BatchRename { edit, targets } => {
            let plan = files::batch_rename_plan(&s.dir, &targets, &edit.text);
            if plan.error.is_some() {
                s.prompt = Some(Prompt::BatchRename { edit, targets });
                return;
            }
            let renames: Vec<RenamePair> = plan
                .rows
                .into_iter()
                .filter(|row| row.new_name != row.old_name)
                .map(|row| RenamePair {
                    from: row.from,
                    to: s.dir.join(&row.new_name),
                })
                .collect();
            if renames.is_empty() {
                return;
            }
            if s.clip
                .as_ref()
                .is_some_and(|clip| renames.iter().any(|pair| clip.paths.contains(&pair.from)))
            {
                s.clip = None;
            }
            start_op(s, Op::BatchRename { renames });
        }
        Prompt::Link { kind, source, edit } => {
            let Some(name) = clean_prompt_name(s, &edit.text) else {
                s.prompt = Some(Prompt::Link { kind, source, edit });
                return;
            };
            start_op(
                s,
                Op::Link {
                    from: source,
                    to: s.dir.join(name),
                    kind,
                },
            );
        }
        Prompt::ResetSettings => reset_all(s),
        Prompt::OpenWith {
            path,
            targets,
            edit,
            remember,
        } => {
            s.prompt = Some(Prompt::OpenWith {
                path,
                targets,
                edit,
                remember,
            });
            run_open_command(s);
        }
    }
}

// ── Keyboard ─────────────────────────────────────────────────────────────────────────────────

const TYPEAHEAD_TIMEOUT: Duration = Duration::from_secs(1);

fn typeahead_target(
    rows: &[Entry],
    current: Option<&Path>,
    prefix: &str,
    continuing: bool,
) -> Option<PathBuf> {
    if prefix.is_empty() || rows.is_empty() {
        return None;
    }
    let prefix = prefix.to_lowercase();
    let matches = |entry: &Entry| entry.name.to_lowercase().starts_with(&prefix);
    let current_index = current.and_then(|path| rows.iter().position(|e| e.path == path));
    if continuing
        && let Some(index) = current_index
        && matches(&rows[index])
    {
        return Some(rows[index].path.clone());
    }
    let start = current_index.map_or(0, |index| (index + 1) % rows.len());
    (0..rows.len())
        .map(|offset| &rows[(start + offset) % rows.len()])
        .find(|entry| matches(entry))
        .map(|entry| entry.path.clone())
}

fn typeahead_active(s: &Fnav, now: Instant) -> bool {
    s.typeahead
        .as_ref()
        .is_some_and(|typeahead| now.saturating_duration_since(typeahead.at) <= TYPEAHEAD_TIMEOUT)
}

fn typeahead_text(text: &str) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    (!cleaned.is_empty()).then(|| cleaned.to_lowercase())
}

fn type_ahead(s: &mut Fnav, text: &str, tx: &mut Tx) {
    let now = Instant::now();
    let continuing = typeahead_active(s, now);
    let prefix = match &s.typeahead {
        Some(typeahead) if continuing => format!("{}{text}", typeahead.prefix),
        _ => text.to_owned(),
    };
    let target = typeahead_target(s.rows(), s.selected.lead(), &prefix, continuing);
    if let Some(path) = target {
        s.selected.select(path);
        reveal_selected(s, tx);
    }
    s.typeahead = Some(TypeAhead { prefix, at: now });
}

fn backspace_type_ahead(s: &mut Fnav, tx: &mut Tx) {
    let Some(typeahead) = s.typeahead.as_mut() else {
        return;
    };
    typeahead.prefix.pop();
    if typeahead.prefix.is_empty() {
        s.typeahead = None;
        return;
    }
    typeahead.at = Instant::now();
    let prefix = typeahead.prefix.clone();
    let target = typeahead_target(s.rows(), s.selected.lead(), &prefix, true);
    if let Some(path) = target {
        s.selected.select(path);
        reveal_selected(s, tx);
    }
}

pub(crate) fn on_key(s: &mut Fnav, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // A press reads the modifiers the last key event reported.
    s.held = ev.mods;
    let plain = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.logo;
    let typeahead_input = plain && matches!(ev.key, Key::Text(_) | Key::Backspace);
    // A bare modifier press reports a key event but leaves type-ahead alone: Shift types capitals.
    if !matches!(ev.key, Key::Modifier { .. }) && !typeahead_input {
        s.typeahead = None;
    }
    if s.help_open {
        let closes = ev.key == Key::Escape
            || s.keymap
                .chords(Action::Help)
                .iter()
                .any(|chord| chord.matches_tx(ev, tx));
        if closes {
            s.help_open = false;
        }
        return true;
    }
    if s.menu.is_some() {
        if ev.key == Key::Escape {
            s.menu = None;
        }
        return true;
    }
    // A prompt (including the settings reset confirmation) owns its keys first.
    if s.prompt.is_some() || s.op_pending {
        return false;
    }
    if s.settings.is_some() {
        return settings_key(s, ev);
    }
    if ev.key == Key::Escape && s.properties.is_some() {
        close_properties(s);
        tx.instant();
        return true;
    }
    if ev.key == Key::Escape && !s.search.text.is_empty() {
        clear_search(s);
        return true;
    }
    if ev.key == Key::Escape && s.page != Page::Folder {
        leave_page(s);
        return true;
    }
    let action = s.keymap.action_for(ev, tx);
    // A focused address field keeps its typing: only its own shortcut runs.
    if s.address.focused {
        if action == Some(Action::Address) {
            s.typeahead = None;
            focus_address(s);
            return true;
        }
        return false;
    }
    if s.page != Page::Folder {
        if !s.search.focused
            && plain
            && let Key::Text(text) = &ev.key
            && let mut chars = text.chars()
            && let (Some(c), None) = (chars.next(), chars.next())
            && let Some(digit) = c.to_digit(10)
        {
            jump_page(s, digit as usize);
            return true;
        }
    } else if !s.search.focused && plain && ev.key == Key::Backspace {
        if typeahead_active(s, Instant::now()) {
            backspace_type_ahead(s, tx);
            return true;
        }
        s.typeahead = None;
    }
    if let Some(action) = action {
        if action == Action::Help && s.search.focused {
            return false;
        }
        s.typeahead = None;
        action.run(s, tx);
        return true;
    }
    if s.page == Page::Folder && !s.search.focused && plain {
        if let Key::Text(text) = &ev.key {
            if let Some(text) = typeahead_text(text) {
                type_ahead(s, &text, tx);
                return true;
            }
            return false;
        }
    }
    false
}

/// The keys the settings dialog takes: Escape backs out one level at a time, capture mode
/// binds the next chord, and the rest is swallowed except focus traversal.
fn settings_key(s: &mut Fnav, ev: &KeyEvent) -> bool {
    let capturing = s
        .settings
        .as_ref()
        .is_some_and(|view| view.capture.is_some());
    if ev.key == Key::Escape {
        if let Some(view) = s.settings.as_mut() {
            if view.capture.is_some() {
                view.capture = None;
                view.capture_error = None;
            } else if view.sort_open {
                view.sort_open = false;
            } else {
                s.settings = None;
            }
        }
        return true;
    }
    if capturing {
        match chord_of(ev) {
            Ok(chord) => {
                if let Some(view) = s.settings.as_mut() {
                    if let Some(action) = view.capture.take() {
                        view.capture_error = None;
                        s.keymap.set(action, vec![chord]);
                    }
                }
            }
            Err(error) => {
                if let Some(view) = s.settings.as_mut() {
                    view.capture_error = Some(error);
                }
            }
        }
        return true;
    }
    // Tab keeps moving focus through the dialog; every other key is the dialog's.
    !matches!(ev.key, Key::Tab | Key::Modifier { .. })
}

/// Opens the settings dialog, retrying a failed read first: fixing the file and reopening
/// settings applies it.
pub(crate) fn open_settings(s: &mut Fnav) {
    if s.config_warning.is_some() {
        let (loaded, mut warnings) = crate::settings::load();
        warnings.extend(apply_settings(s, &loaded));
        if warnings.is_empty() {
            s.config_warning = None;
            // The fixed file may change what is listed or how it is ordered.
            refresh(s);
        } else {
            s.config_warning = Some(warnings.join(" "));
        }
    }
    s.settings = Some(crate::app::SettingsView::default());
}

/// Puts every preference back to its default, including the shortcuts; the sidebar's pins and
/// visit history are session state, and stay.
pub(crate) fn reset_all(s: &mut Fnav) {
    s.show_hidden = false;
    s.sort = Sort::default();
    s.single_click = false;
    s.ui_percent = 100;
    s.restore_session = true;
    s.sidebar_prefers_full = true;
    s.keymap.reset_all();
    resort(s);
    refresh(s);
}

/// Starts a rebind: the next chord pressed goes to `action`.
pub(crate) fn begin_capture(s: &mut Fnav, action: Action) {
    if let Some(view) = s.settings.as_mut() {
        view.capture = Some(action);
        view.capture_error = None;
    }
}

pub(crate) fn unbind_action(s: &mut Fnav, action: Action) {
    s.keymap.unbind(action);
}

pub(crate) fn reset_action(s: &mut Fnav, action: Action) {
    s.keymap.reset(action);
}

/// Steps the UI zoom, within the range the settings file accepts.
pub(crate) fn scale_by(s: &mut Fnav, delta: i64) {
    let percent = s.ui_percent as i64 + delta;
    s.ui_percent = percent.clamp(80, 200) as u32;
}

pub(crate) fn reset_scale(s: &mut Fnav) {
    s.ui_percent = 100;
}

/// What a bound chord does.
impl Action {
    pub(crate) fn run(self, s: &mut Fnav, tx: &mut Tx) {
        if s.page != Page::Folder {
            match self {
                Action::Back
                | Action::Forward
                | Action::ToggleSidebar
                | Action::Refresh
                | Action::Search
                | Action::Address
                | Action::Settings
                | Action::Help => {}
                _ => return,
            }
        }
        match self {
            Action::MoveDown => {
                move_selection(s, 1);
                reveal_selected(s, tx);
            }
            Action::MoveUp => {
                move_selection(s, -1);
                reveal_selected(s, tx);
            }
            Action::ExtendDown => {
                extend_selection(s, 1);
                reveal_selected(s, tx);
            }
            Action::ExtendUp => {
                extend_selection(s, -1);
                reveal_selected(s, tx);
            }
            Action::PageDown => {
                page_selection(s, 1);
                reveal_selected(s, tx);
            }
            Action::PageUp => {
                page_selection(s, -1);
                reveal_selected(s, tx);
            }
            Action::ExtendPageDown => {
                extend_page_selection(s, 1);
                reveal_selected(s, tx);
            }
            Action::ExtendPageUp => {
                extend_page_selection(s, -1);
                reveal_selected(s, tx);
            }
            Action::First => {
                if let Some(path) = s.rows().first().map(|e| e.path.clone()) {
                    s.selected.select(path);
                }
                reveal_selected(s, tx);
            }
            Action::Last => {
                if let Some(path) = s.rows().last().map(|e| e.path.clone()) {
                    s.selected.select(path);
                }
                reveal_selected(s, tx);
            }
            Action::SelectAll => {
                if !s.search.focused {
                    select_all(s);
                }
            }
            Action::Open => open_selected(s),
            Action::Parent => up(s),
            Action::Back => back(s),
            Action::Forward => forward(s),
            Action::NewFolder => new_folder(s),
            Action::Rename => rename_selected(s),
            Action::Delete => delete_selected(s),
            Action::Copy => copy_selected(s, false),
            Action::Cut => copy_selected(s, true),
            Action::Paste => paste(s),
            Action::CopyPath => match s.selected_entry() {
                Some(_) => copy_selected_path(s, tx),
                None => copy_current_path(s, tx),
            },
            Action::Pin => pin_selected(s),
            Action::ToggleHidden => toggle_hidden(s),
            Action::ToggleSidebar => toggle_sidebar(s),
            Action::Refresh => refresh(s),
            Action::Search => focus_search(s),
            Action::CycleSort => cycle_sort(s),
            Action::FlipSort => flip_sort(s),
            Action::FoldersFirst => toggle_folders_first(s),
            Action::Address => focus_address(s),
            Action::Settings => open_settings(s),
            Action::Help => {
                if !s.search.focused {
                    s.help_open = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_batch_keeps_going_after_one_missing_handler() {
        let dir = PathBuf::from("/corrodex/a");
        let requests = vec![
            OpenRequest {
                path: dir.join("missing.bin"),
                choice: None,
            },
            OpenRequest {
                path: dir.join("a.txt"),
                choice: None,
            },
            OpenRequest {
                path: dir.join("b.txt"),
                choice: None,
            },
        ];
        let mut attempted = Vec::new();
        let event = run_open_steps(requests, |request| {
            attempted.push(request.path.clone());
            if request.path.extension().and_then(|ext| ext.to_str()) == Some("bin") {
                Err(OpenStep::Choose {
                    path: request.path,
                    targets: Box::new(OpenTargets::default()),
                })
            } else {
                Ok(())
            }
        });
        assert_eq!(
            attempted,
            [
                dir.join("missing.bin"),
                dir.join("a.txt"),
                dir.join("b.txt")
            ]
        );
        assert!(matches!(
            event,
            Some(OpenEvent::Choose { path, .. }) if path == dir.join("missing.bin")
        ));
    }
}
