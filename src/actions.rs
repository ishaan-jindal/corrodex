//! Selection, navigation, clipboard, prompts and the keyboard map.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(all(unix, not(target_os = "macos")))]
use std::collections::HashMap;
#[cfg(all(unix, not(target_os = "macos")))]
use std::sync::{Mutex, OnceLock};

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::{
    Clip, Fnav, Prompt, TypeAhead, absolute, apply_settings, cycle_sort, flip_sort, home, refresh,
    request_find, resort, toggle_folders_first, toggle_pin,
};
use crate::files::{self, AddressCandidate, Conflict, Entry, LinkKind, Op, Sort, resolve_path};
use crate::keymap::{Action, chord_of};
use crate::navigation::{Page, back, forward, jump_page, leave_page, navigate};

pub(crate) fn move_selection(s: &mut Fnav, delta: isize) {
    if s.page != Page::Folder {
        return;
    }
    let (len, current) = {
        let rows = s.rows();
        (
            rows.len(),
            s.selected
                .lead()
                .and_then(|path| rows.iter().position(|e| e.path == path)),
        )
    };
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
    let (len, current) = {
        let rows = s.rows();
        (
            rows.len(),
            s.selected
                .lead()
                .and_then(|path| rows.iter().position(|e| e.path == path)),
        )
    };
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
    let (len, lead) = {
        let rows = s.rows();
        (
            rows.len(),
            s.selected
                .lead()
                .and_then(|path| rows.iter().position(|entry| entry.path == path)),
        )
    };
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
        s.open.request_opt(vec![path], open_files);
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
        s.open.request_opt(files, open_files);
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

pub(crate) struct OpenFailure(String);

impl std::fmt::Display for OpenFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn open_files(paths: Vec<PathBuf>) -> Option<OpenFailure> {
    last_open_failure(paths, open_file)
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

fn open_file(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // A terminal editor would share this app's terminal: give it a window of its own,
        // opened in the file's folder.
        let terminal = terminal_handler(path);
        let own_window = terminal.is_some();
        let mut command = match terminal {
            Some((program, args)) => {
                let dir = path.parent().unwrap_or(Path::new("/"));
                let mut command = terminal_in(&program, dir);
                command.args(args).arg("xdg-open");
                command
            }
            None => std::process::Command::new("xdg-open"),
        };
        command.arg(path);
        if own_window {
            command
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
        }
        command.spawn()?;
    }
    Ok(())
}

/// The terminal to run the file's handler in, when the handler is a terminal app and a
/// terminal launcher is installed: the program and the args before the command.
#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_handler(path: &Path) -> Option<(String, &'static [&'static str])> {
    handler_wants_terminal(path).then(find_terminal).flatten()
}

/// The default handler for the file is a terminal app: its desktop entry says Terminal=true.
#[cfg(all(unix, not(target_os = "macos")))]
fn handler_wants_terminal(path: &Path) -> bool {
    let key = terminal_cache_key(path);
    if let Some(key) = &key
        && let Ok(cache) = terminal_cache().lock()
        && let Some(wants) = cache.get(key)
    {
        return *wants;
    }
    let wants = detect_terminal_handler(path);
    if let Some(key) = key
        && let Ok(mut cache) = terminal_cache().lock()
    {
        cache.insert(key, wants);
    }
    wants
}

#[cfg(all(unix, not(target_os = "macos")))]
fn detect_terminal_handler(path: &Path) -> bool {
    let Some(mime) = run_capture("xdg-mime", &["query", "filetype", &path.to_string_lossy()])
    else {
        return false;
    };
    let Some(entry) = run_capture("xdg-mime", &["query", "default", mime.trim()]) else {
        return false;
    };
    let Some(file) = desktop_file(entry.trim()) else {
        return false;
    };
    std::fs::read_to_string(file).is_ok_and(|text| terminal_entry(&text))
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn terminal_cache_key(path: &Path) -> Option<String> {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_cache() -> &'static Mutex<HashMap<String, bool>> {
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a desktop entry asks for a terminal of its own.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn terminal_entry(text: &str) -> bool {
    text.lines().any(|line| line.trim() == "Terminal=true")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run_capture(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A desktop entry by name, from the applications dirs, local first.
#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_file(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"));
    let dirs = std::env::var_os("XDG_DATA_DIRS")
        .map(|dirs| std::env::split_paths(&dirs).collect())
        .unwrap_or_else(|| {
            vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share"),
            ]
        });
    std::iter::once(data)
        .chain(dirs)
        .map(|dir| dir.join("applications").join(name))
        .find(|path| path.is_file())
}

/// Terminals tried in order, with the args each needs before a command.
#[cfg(all(unix, not(target_os = "macos")))]
const TERMINALS: &[(&str, &[&str])] = &[
    ("xdg-terminal-exec", &[]),
    ("ghostty", &["-e"]),
    ("kitty", &[]),
    ("alacritty", &["-e"]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("konsole", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("xterm", &["-e"]),
];

/// The user's terminal: `$TERMINAL` when set, the standard xdg-terminal-exec, then common
/// emulators.
#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_program() -> Option<String> {
    if let Some(terminal) = std::env::var_os("TERMINAL").filter(|terminal| !terminal.is_empty()) {
        return Some(terminal.to_string_lossy().into_owned());
    }
    TERMINALS
        .iter()
        .find(|(program, _)| in_path(program))
        .map(|(program, _)| (*program).to_owned())
}

/// A terminal opening in `dir`: its own working-directory argument where it has one, and the
/// inherited folder for the rest.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn terminal_in(program: &str, dir: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.current_dir(dir);
    // The flag's path follows it, joined or as the next arg per the table's shape.
    if let Some(flag) = working_dir_flag(program) {
        command.arg(format!("{flag}{}", dir.display()));
    }
    command
}

/// The flag that opens a terminal in a folder, when it has one.
#[cfg(all(unix, not(target_os = "macos")))]
fn working_dir_flag(program: &str) -> Option<&'static str> {
    let name = Path::new(program).file_name()?.to_string_lossy();
    match name.as_ref() {
        "ghostty" => Some("--working-directory="),
        "kitty" => Some("--directory="),
        "alacritty" => Some("--working-directory="),
        "foot" => Some("--working-directory="),
        "konsole" => Some("--workdir="),
        "gnome-terminal" => Some("--working-directory="),
        // xdg-terminal-exec, wezterm and xterm inherit the current folder.
        _ => None,
    }
}

/// A terminal launcher and its args before the command. Terminals differ on how they take
/// a command.
#[cfg(all(unix, not(target_os = "macos")))]
fn find_terminal() -> Option<(String, &'static [&'static str])> {
    let program = terminal_program()?;
    let args = TERMINALS
        .iter()
        .find(|(known, _)| *known == program.as_str())
        .map(|(_, args)| *args)
        // An unknown $TERMINAL is assumed to take the command after `-e`.
        .unwrap_or(&["-e"]);
    Some((program, args))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn in_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// Opens the user's terminal in the open folder, reporting a spawn failure in the status bar.
pub(crate) fn open_terminal(s: &mut Fnav) {
    if s.page != Page::Folder {
        return;
    }
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open")
        .args(["-a", "Terminal"])
        .arg(&s.dir)
        .spawn();
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("cmd")
        .current_dir(&s.dir)
        .args(["/C", "start", "cmd"])
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = {
        let Some(program) = terminal_program() else {
            s.error = Some("No terminal found to open".into());
            return;
        };
        terminal_in(&program, &s.dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    };
    if let Err(e) = spawned {
        s.error = Some(format!("Can't open a terminal: {e}"));
    }
}

// ── Operations ────────────────────────────────────────────────────────────────────────────────

pub(crate) fn start_op(s: &mut Fnav, op: Op) {
    if s.page != Page::Folder || s.op_pending {
        return;
    }
    s.op_pending = true;
    s.error = None;
    s.op.request(op, files::run_op);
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

fn accept_selected_address(s: &mut Fnav) -> bool {
    let Some(candidate) = s
        .address_menu
        .as_ref()
        .and_then(|menu| menu.candidates.get(menu.selected))
        .cloned()
    else {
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
    if let Some(candidate) = s
        .address_menu
        .as_ref()
        .and_then(|menu| menu.candidates.get(menu.selected))
        .cloned()
    {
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

// ── Prompts ───────────────────────────────────────────────────────────────────────────────────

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
    let Some(entry) = s.selected_entry() else {
        return;
    };
    let name = entry.name.clone();
    s.prompt = Some(Prompt::Rename(name_edit(name)));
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
        Prompt::NewFolder(edit) => {
            let Some(name) = files::clean_name(&edit.text) else {
                s.error = Some("Names can't be empty or contain / or \\".into());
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
            let Some(name) = files::clean_name(&edit.text) else {
                s.error = Some("Names can't be empty or contain / or \\".into());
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
        Prompt::Link { kind, source, edit } => {
            let Some(name) = files::clean_name(&edit.text) else {
                s.error = Some("Names can't be empty or contain / or \\".into());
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
        if let Some(action) = action {
            if action == Action::Help && s.search.focused {
                return false;
            }
            s.typeahead = None;
            action.run(s, tx);
            return true;
        }
        return false;
    }
    if !s.search.focused && plain && ev.key == Key::Backspace {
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
    if !s.search.focused && plain {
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
