//! Selection, navigation, clipboard, prompts and the keyboard map.

use std::path::Path;

use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::{
    Clip, Fnav, Prompt, PromptKind, absolute, home, navigate, refresh, request_find, resolve_path,
    toggle_pin,
};
use crate::files::{self, Op};

pub(crate) fn move_selection(s: &mut Fnav, delta: isize) {
    let (len, current) = {
        let rows = s.rows();
        (
            rows.len(),
            s.selected
                .as_ref()
                .and_then(|path| rows.iter().position(|e| &e.path == path)),
        )
    };
    let len = len as isize;
    if len == 0 {
        s.selected = None;
        return;
    }
    let next = match (current, delta) {
        (Some(i), _) => (i as isize + delta).rem_euclid(len) as usize,
        (None, d) if d > 0 => 0,
        (None, _) => (len - 1) as usize,
    };
    s.selected = s.rows().get(next).map(|e| e.path.clone());
}

pub(crate) fn reveal_selected(s: &Fnav, tx: &mut Tx) {
    if let Some(entry) = s.selected_entry() {
        tx.scroll_into_view(s.key_of(entry));
    }
}

pub(crate) fn select_path(s: &mut Fnav, path: &Path) {
    if s.rows().iter().any(|e| e.path == path) {
        s.selected = Some(path.to_path_buf());
    }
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

pub(crate) fn open_selected(s: &mut Fnav) {
    if let Some(entry) = s.selected_entry() {
        let path = entry.path.clone();
        open_path(s, &path);
    }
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
        std::process::Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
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
    if let Some(entry) = s.selected_entry() {
        s.clip = Some(Clip {
            path: entry.path.clone(),
            cut,
        });
    }
}

pub(crate) fn paste(s: &mut Fnav) {
    let Some(clip) = s.clip.clone() else { return };
    start_op(
        s,
        Op::Paste {
            from: clip.path,
            dir: s.dir.clone(),
            cut: clip.cut,
        },
    );
}

pub(crate) fn copy_selected_path(s: &Fnav, tx: &mut Tx) {
    if let Some(entry) = s.selected_entry() {
        tx.copy(entry.path.display().to_string());
    }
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
        target: None,
        name: String::new(),
        items: None,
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
    let Some(entry) = s.selected_entry() else {
        return;
    };
    let mut edit = TextEdit::new("");
    edit.focused = false;
    let items = if entry.dir {
        s.sizes.get(&entry.path).map(|state| state.items)
    } else {
        None
    };
    s.prompt = Some(Prompt {
        kind: PromptKind::Delete,
        edit,
        target: Some(entry.path.clone()),
        name: entry.name.clone(),
        items,
    });
}

pub(crate) fn submit_prompt(s: &mut Fnav) {
    let Some(prompt) = s.prompt.take() else {
        return;
    };
    match prompt.kind {
        PromptKind::Delete => {
            let Some(path) = prompt.target else { return };
            if s.clip.as_ref().is_some_and(|clip| clip.path == path) {
                s.clip = None;
            }
            start_op(s, Op::Delete { path });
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
                    if s.clip.as_ref().is_some_and(|clip| clip.path == from) {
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
        Key::Down => {
            move_selection(s, 1);
            reveal_selected(s, tx);
        }
        Key::Up => {
            move_selection(s, -1);
            reveal_selected(s, tx);
        }
        Key::Home => {
            s.selected = s.rows().first().map(|e| e.path.clone());
            reveal_selected(s, tx);
        }
        Key::End => {
            s.selected = s.rows().last().map(|e| e.path.clone());
            reveal_selected(s, tx);
        }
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
        Key::Command('f') => focus_search(s),
        Key::Command('l') => focus_address(s),
        _ => return false,
    }
    true
}
