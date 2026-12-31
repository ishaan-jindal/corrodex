//! Runtime and state tests for the window, its keys, menus and prompts.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use rune::{Chord, Env, Key, KeyEvent, Mods, Runtime};

use crate::actions::{
    OpenEvent, OpenFailure, begin_capture, choose_open_app, copy_selected, create_link,
    delete_selected, focus_address, last_open_failure, on_key, open_choice_for, open_label,
    open_plan, open_properties, open_settings, pin_selected, remember_open_choice, rename_selected,
    reset_all, reset_scale, scale_by, select_path, start_op, submit_address, submit_prompt,
};
use crate::activity::{ActivityBatch, activity_requests, apply_activity};
use crate::app::{
    AddressMenu, Clip, Fnav, OP_LOG_LIMIT, Prompt, SettingsTab, SettingsView, SizeState, absolute,
    apply_address_completion, apply_listing, apply_op_done, apply_op_progress, apply_open_event,
    apply_settings, cancel_op, ensure_sizes, land_find, land_size, needs_size, persist_state,
    places_in, refresh, request_find, resort, settings_dirty, sort_by, toggle_folders_first,
};
use crate::files::{
    AddressCandidate, DirStats, Entry, FolderActivity, LinkKind, Listing, Op, OpDone, OpIssue,
    OpKind, OpProgress, Sort, SortDir, SortKey, SortOrder, complete_address, resolve_path,
};
use crate::history::{FolderHistory, History, now_secs};
use crate::keymap::{Action, ActionGroup};
use crate::navigation::{
    Location, Page, back, clear_history, forward, leave_page, navigate, open_page, record_visit,
};
use crate::opener::{DesktopApp, OpenChoice, OpenKey, OpenTargets, open_info_key};
#[cfg(all(unix, not(target_os = "macos")))]
use crate::opener::{extension_key, terminal_in};
use crate::settings::{Settings, Window};
use crate::ui::dialog::delete_body;
use crate::ui::icons;
use crate::ui::list::{empty_message, items_size, relative_time, size_label};
use crate::ui::view;

fn entry(dir: &Path, name: &str) -> Entry {
    Entry {
        name: name.to_owned(),
        path: dir.join(name),
        dir: false,
        size: 0,
        modified: None,
        created: None,
    }
}

fn fnav(dir: PathBuf, entries: Vec<Entry>) -> Fnav {
    Fnav {
        dir,
        entries,
        sidebar_prefers_full: true,
        ..Default::default()
    }
}

fn cache_open_info(state: &mut Fnav) {
    for entry in &state.entries {
        if !entry.dir {
            state
                .open_infos
                .entry(open_info_key(&entry.path))
                .or_default();
        }
    }
}

fn fnav_cached(dir: PathBuf, entries: Vec<Entry>) -> Fnav {
    let mut state = fnav(dir, entries);
    cache_open_info(&mut state);
    state
}

fn ext_key(name: &str) -> OpenKey {
    OpenKey::Extension(name.to_owned())
}

fn app(id: &str, name: &str) -> DesktopApp {
    DesktopApp {
        id: id.to_owned(),
        name: name.to_owned(),
        exec: format!("{name} %f"),
        ..DesktopApp::default()
    }
}

fn open_with_prompt(path: PathBuf, targets: OpenTargets, remember: bool) -> Prompt {
    let mut edit = rune::TextEdit::new("");
    edit.focused = true;
    Prompt::OpenWith {
        path,
        targets,
        edit,
        remember,
    }
}

fn runtime(state: Fnav) -> Runtime<Fnav> {
    runtime_at(state, (760.0, 520.0))
}

fn runtime_at(state: Fnav, size: (f32, f32)) -> Runtime<Fnav> {
    let mut rt = Runtime::new(state, view, size, Env::new(true, 1.0));
    rt.on_key = Some(on_key);
    // As the app opts in: modifier presses arrive as key events.
    rt.set_modifier_keys(true);
    rt.poll = Some(crate::app::poll);
    rt.frame(0.0);
    rt
}

fn hist(path: &str, visits: u32, last_visit: u64) -> FolderHistory {
    FolderHistory {
        path: PathBuf::from(path),
        visits,
        last_visit,
        events: if last_visit == 0 {
            Vec::new()
        } else {
            vec![last_visit]
        },
    }
}

fn activity(path: &str, changed: &[&str], new: &[&str]) -> FolderActivity {
    FolderActivity {
        path: PathBuf::from(path),
        changed: changed.iter().map(|name| (*name).to_owned()).collect(),
        new: new.iter().map(|name| (*name).to_owned()).collect(),
        error: None,
    }
}

fn history_page_state(dir: &Path, folders: Vec<FolderHistory>, page: Page) -> Fnav {
    let mut state = fnav(dir.to_path_buf(), Vec::new());
    state.history = History { folders };
    state.history_revision = 1;
    state.page = page;
    state
}

fn texts(rt: &Runtime<Fnav>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

fn populated(dir: &Path) -> Fnav {
    let mut state = fnav(
        dir.to_path_buf(),
        vec![
            Entry {
                size: 2048,
                modified: Some(SystemTime::now() - Duration::from_secs(7_200)),
                ..entry(dir, "a.txt")
            },
            Entry {
                dir: true,
                ..entry(dir, "sub")
            },
        ],
    );
    state.places = ["Home", "Downloads", "Documents", "Desktop", "Root"]
        .iter()
        .map(|name| ((*name).to_owned(), dir.join(name)))
        .collect();
    state.selected.select(dir.join("a.txt"));
    state
}

fn assert_inside(rt: &Runtime<Fnav>, width: f32, height: f32) {
    for e in rt.elements() {
        let [x, y, w, h] = e.rect;
        assert!(
            x >= -0.5 && y >= -0.5 && x + w <= width + 0.5 && y + h <= height + 0.5,
            "{} {:?} at {:?}",
            e.path,
            e.key,
            e.rect
        );
    }
}

fn press(rt: &mut Runtime<Fnav>, key: Key) {
    // A Command key arrives with the platform's primary modifier held, as the OS sends it:
    // Cmd on macOS, Ctrl (reported as cmd too) elsewhere.
    let mods = match key {
        Key::Command(_) => Mods {
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Mods::default()
        },
        _ => Mods::default(),
    };
    rt.key(KeyEvent { key, mods });
    rt.frame(0.0);
}

fn press_alt(rt: &mut Runtime<Fnav>, c: char) {
    rt.key(KeyEvent {
        key: Key::Text(c.to_string()),
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    });
    rt.frame(0.0);
}

fn press_alt_key(rt: &mut Runtime<Fnav>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    });
    rt.frame(0.0);
}

fn press_shift(rt: &mut Runtime<Fnav>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    rt.frame(0.0);
}

fn right_click_at(rt: &mut Runtime<Fnav>, x: f32, y: f32) {
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.0);
}

fn right_click(rt: &mut Runtime<Fnav>, key: &str) {
    let (x, y) = rt.find(key).expect(key);
    right_click_at(rt, x, y);
}

fn click(rt: &mut Runtime<Fnav>, key: &str) {
    let (x, y) = rt.find(key).expect(key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn address_fixture(tag: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("corrodex-address-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("alpha")).unwrap();
    std::fs::create_dir_all(base.join("alpine")).unwrap();
    std::fs::write(base.join("alpha.txt"), b"x").unwrap();
    std::fs::create_dir_all(base.join("beta")).unwrap();
    base
}

fn land_address_completion(rt: &mut Runtime<Fnav>) {
    let completion = complete_address(&rt.state.address.text, &rt.state.dir, &crate::app::home());
    rt.update(|s, _| {
        s.address_complete.cancel();
        apply_address_completion(s, completion);
    });
    rt.settle_all();
    rt.frame(0.0);
    rt.frame(0.0);
}

fn a11y_disabled(rt: &Runtime<Fnav>, key: &str) -> bool {
    let tree = rt.accessibility_tree();
    let node = tree
        .nodes
        .iter()
        .find_map(|(_, node)| (node.author_id() == Some(key)).then_some(node))
        .unwrap_or_else(|| panic!("{key} is missing from the accessibility tree"));
    node.is_disabled()
}

fn texts_under(rt: &Runtime<Fnav>, key: &str) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| e.path.split('/').any(|segment| segment == key))
        .filter_map(|e| e.text)
        .collect()
}

fn assert_interactive_roles_have_help(rt: &Runtime<Fnav>, view: &str) {
    for e in rt.elements() {
        if matches!(
            e.role,
            "button" | "switch" | "menuitem" | "menuitemcheckbox" | "option" | "textbox"
        ) {
            assert!(
                e.help
                    .as_deref()
                    .is_some_and(|help| !help.trim().is_empty()),
                "{view}: {:?} key {:?} role {} label {:?} has no help",
                e.path,
                e.key,
                e.role,
                e.label
            );
        }
    }
}

mod address_bar;
mod clipboard_badges;
mod file_operations;
mod history_pages;
mod layout_sidebar_tooltips;
mod list_sorting_sizes_labels;
mod menus_pins;
mod navigation_places;
mod open_open_with;
mod properties;
mod recent_frequent_activity;
mod search;
mod selection_typeahead;
mod settings_keybindings_help;
