//! Selection, navigation, clipboard, prompts and the keyboard map.

use std::path::{Path, PathBuf};

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::{
    Clip, Fnav, Prompt, PromptKind, absolute, cycle_sort, flip_sort, home, navigate, refresh,
    request_find, resolve_path, toggle_folders_first, toggle_pin,
};
use crate::files::{self, Op};

pub(crate) fn move_selection(s: &mut Fnav, delta: isize) {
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

/// Extends the selection one row past the lead, as Shift+Arrow does: the anchor stays, so
/// the range grows and shrinks from where it started. Clamps at the ends instead of wrapping.
pub(crate) fn extend_selection(s: &mut Fnav, delta: isize) {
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
pub(crate) fn select_path(s: &mut Fnav, path: &Path) {
    if !s.rows().iter().any(|e| e.path == path) {
        return;
    }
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
    }
}

/// A secondary press: the row becomes the lead, joining the set only if it wasn't in it.
pub(crate) fn focus_row(s: &mut Fnav, path: &Path) {
    s.selected.focus(path);
}

pub(crate) fn up(s: &mut Fnav) {
    // A relative folder like "." has an empty parent; navigating there can't be scanned.
    if let Some(parent) = s.dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        let parent = parent.to_path_buf();
        navigate(s, parent);
    }
}

pub(crate) fn open_path(s: &mut Fnav, path: &Path) {
    let Some(entry) = s.rows().iter().find(|e| e.path == path) else {
        return;
    };
    let (dir, name, path) = (entry.dir, entry.name.clone(), entry.path.clone());
    if dir {
        navigate(s, path);
    } else if let Err(e) = open_file(&path) {
        s.error = Some(format!("Can't open {name}: {e}"));
    }
}

/// Opens the whole selection: every selected file launches, and folders get their own tab
/// once tabs exist - until then the lead folder (or the first one) opens in place.
pub(crate) fn open_selected(s: &mut Fnav) {
    let entries: Vec<(PathBuf, bool)> = s
        .selected_entries()
        .iter()
        .map(|entry| (entry.path.clone(), entry.dir))
        .collect();
    let lead = s.selected.lead().map(Path::to_path_buf);
    let (files, folder) = open_plan(&entries, lead.as_deref());
    for path in files {
        if let Err(e) = open_file(&path) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            s.error = Some(format!("Can't open {name}: {e}"));
        }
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
    if s.op_pending {
        return;
    }
    s.op_pending = true;
    s.error = None;
    s.op.request(op, files::run_op);
}

pub(crate) fn copy_selected(s: &mut Fnav, cut: bool) {
    if !s.selected.is_empty() {
        s.clip = Some(Clip {
            paths: s.selected.paths().to_vec(),
            cut,
        });
    }
}

pub(crate) fn paste(s: &mut Fnav) {
    let Some(clip) = s.clip.clone() else { return };
    start_op(
        s,
        Op::Paste {
            from: clip.paths,
            dir: s.dir.clone(),
            cut: clip.cut,
        },
    );
}

pub(crate) fn copy_selected_path(s: &Fnav, tx: &mut Tx) {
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
    let paths = s.rows().iter().map(|entry| entry.path.clone()).collect();
    s.selected.replace(paths);
}

pub(crate) fn toggle_hidden(s: &mut Fnav) {
    s.show_hidden = !s.show_hidden;
    refresh(s);
}

/// Pins the selected folder to the sidebar, or unpins it.
pub(crate) fn pin_selected(s: &mut Fnav) {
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
    s.address.text = s.dir.display().to_string();
    s.address.focused = true;
    s.address.set_selection(0, s.address.text.len());
}

/// Navigates to the typed address, or reports why it can't instead of panicking.
pub(crate) fn submit_address(s: &mut Fnav) {
    let path = absolute(resolve_path(&s.address.text, &s.dir, &home()));
    if path.is_dir() {
        s.address.focused = false;
        navigate(s, path);
    } else {
        s.error = Some(format!("Can't open {}: not a folder", path.display()));
    }
}

pub(crate) fn copy_current_path(s: &Fnav, tx: &mut Tx) {
    tx.copy(s.dir.display().to_string());
}

// ── Prompts ───────────────────────────────────────────────────────────────────────────────────

fn open_name_prompt(s: &mut Fnav, kind: PromptKind, initial: String) {
    let mut edit = TextEdit::new(initial);
    edit.anchor = 0;
    edit.focus = edit.text.len();
    edit.focused = true;
    s.prompt = Some(Prompt {
        kind,
        edit,
        targets: Vec::new(),
    });
}

pub(crate) fn new_folder(s: &mut Fnav) {
    open_name_prompt(s, PromptKind::NewFolder, String::new());
}

pub(crate) fn rename_selected(s: &mut Fnav) {
    let Some(entry) = s.selected_entry() else {
        return;
    };
    let name = entry.name.clone();
    open_name_prompt(s, PromptKind::Rename, name);
}

pub(crate) fn delete_selected(s: &mut Fnav) {
    if s.selected.is_empty() {
        return;
    }
    let mut edit = TextEdit::new("");
    edit.focused = false;
    s.prompt = Some(Prompt {
        kind: PromptKind::Delete,
        edit,
        targets: s.selected.paths().to_vec(),
    });
}

pub(crate) fn submit_prompt(s: &mut Fnav) {
    let Some(prompt) = s.prompt.take() else {
        return;
    };
    match prompt.kind {
        PromptKind::Delete => {
            if prompt.targets.is_empty() {
                return;
            }
            if let Some(clip) = &mut s.clip {
                clip.paths.retain(|path| !prompt.targets.contains(path));
            }
            if s.clip.as_ref().is_some_and(|clip| clip.paths.is_empty()) {
                s.clip = None;
            }
            start_op(
                s,
                Op::Delete {
                    paths: prompt.targets,
                },
            );
        }
        PromptKind::NewFolder | PromptKind::Rename => {
            let Some(name) = files::clean_name(&prompt.edit.text) else {
                s.error = Some("Names can't be empty or contain / or \\".into());
                s.prompt = Some(prompt);
                return;
            };
            match prompt.kind {
                PromptKind::NewFolder => {
                    start_op(
                        s,
                        Op::NewFolder {
                            dir: s.dir.clone(),
                            name,
                        },
                    );
                }
                PromptKind::Rename => {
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
                PromptKind::Delete => unreachable!(),
            }
        }
    }
}

// ── Keyboard ─────────────────────────────────────────────────────────────────────────────────

pub(crate) fn on_key(s: &mut Fnav, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // A press reads the modifiers the last key event reported.
    s.held = ev.mods;
    if s.menu.is_some() {
        if ev.key == Key::Escape {
            s.menu = None;
        }
        return true;
    }
    if s.prompt.is_some() || s.op_pending {
        return false;
    }
    if s.address.focused {
        if ev.key == Key::Command('l') {
            focus_address(s);
            return true;
        }
        return false;
    }
    // The keycap the search field advertises. A focused field keeps its own slash.
    if !s.search.focused && matches!(&ev.key, Key::Text(text) if text == "/") {
        focus_search(s);
        return true;
    }
    if ev.key == Key::Escape && !s.search.text.is_empty() {
        clear_search(s);
        return true;
    }
    match ev.key {
        Key::Down if ev.mods.shift => {
            extend_selection(s, 1);
            reveal_selected(s, tx);
        }
        Key::Up if ev.mods.shift => {
            extend_selection(s, -1);
            reveal_selected(s, tx);
        }
        Key::Down => {
            move_selection(s, 1);
            reveal_selected(s, tx);
        }
        Key::Up => {
            move_selection(s, -1);
            reveal_selected(s, tx);
        }
        Key::Home => {
            if let Some(path) = s.rows().first().map(|e| e.path.clone()) {
                s.selected.select(path);
            }
            reveal_selected(s, tx);
        }
        Key::End => {
            if let Some(path) = s.rows().last().map(|e| e.path.clone()) {
                s.selected.select(path);
            }
            reveal_selected(s, tx);
        }
        Key::Command('a') if !s.search.focused => select_all(s),
        Key::Enter => open_selected(s),
        Key::Backspace => up(s),
        Key::Delete => delete_selected(s),
        Key::Function(2) => rename_selected(s),
        Key::Command('n') if ev.mods.shift => new_folder(s),
        Key::Command('c') if ev.mods.shift => match s.selected_entry() {
            Some(_) => copy_selected_path(s, tx),
            None => copy_current_path(s, tx),
        },
        Key::Command('c') => copy_selected(s, false),
        Key::Command('x') => copy_selected(s, true),
        Key::Command('v') => paste(s),
        Key::Command('h') => toggle_hidden(s),
        Key::Command('r') => refresh(s),
        Key::Command('s') if ev.mods.shift => flip_sort(s),
        Key::Command('s') => cycle_sort(s),
        Key::Command('g') => toggle_folders_first(s),
        Key::Command('f') => focus_search(s),
        Key::Command('l') => focus_address(s),
        _ => return false,
    }
    true
}
