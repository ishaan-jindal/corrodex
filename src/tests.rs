//! Runtime and state tests for the window, its keys, menus and prompts.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use rune::{Chord, Env, Key, KeyEvent, Mods, Runtime};

use crate::actions::{
    OpenEvent, OpenFailure, OpenLookup, begin_capture, choose_open_app, copy_selected, create_link,
    delete_selected, focus_address, last_open_failure, on_key, open_choice_for, open_label,
    open_plan, open_settings, pin_selected, remember_open_choice, rename_selected, reset_all,
    reset_scale, scale_by, select_path, submit_address, submit_prompt, toggle_open_remember,
};
use crate::activity::{ActivityBatch, activity_requests, apply_activity};
use crate::app::{
    AddressMenu, Clip, Fnav, Prompt, SettingsTab, SettingsView, SizeState, absolute,
    apply_address_completion, apply_listing, apply_op_done, apply_open_event, apply_open_lookup,
    apply_settings, ensure_sizes, land_find, land_size, needs_size, persist_state, places_in,
    refresh, request_find, resort, settings_dirty, sort_by, toggle_folders_first,
};
use crate::files::{
    AddressCandidate, DirStats, Entry, FolderActivity, LinkKind, Listing, OpDone, Sort, SortDir,
    SortKey, SortOrder, complete_address, resolve_path,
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

#[test]
fn arrow_keys_move_the_selection_and_wrap_at_the_edges() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            entry(&dir, "b.txt"),
            entry(&dir, "c.txt"),
        ],
    ));
    let selected = |rt: &Runtime<Fnav>| rt.state.selected.lead().map(Path::to_path_buf);

    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(dir.join("a.txt")));
    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(dir.join("b.txt")));
    press(&mut rt, Key::Up);
    assert_eq!(selected(&rt), Some(dir.join("a.txt")));
    press(&mut rt, Key::Up);
    assert_eq!(selected(&rt), Some(dir.join("c.txt")));
    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(dir.join("a.txt")));
    press(&mut rt, Key::End);
    assert_eq!(selected(&rt), Some(dir.join("c.txt")));
    press(&mut rt, Key::Home);
    assert_eq!(selected(&rt), Some(dir.join("a.txt")));
}

#[test]
fn page_keys_move_by_the_visible_screenful_and_clamp() {
    let dir = PathBuf::from("/corrodex/a");
    let entries: Vec<Entry> = (0..30)
        .map(|i| entry(&dir, &format!("item{i:02}.txt")))
        .collect();
    let mut state = fnav(dir.clone(), entries);
    state.selected.select(dir.join("item00.txt"));
    let mut rt = runtime(state);
    rt.settle_all();
    rt.frame(0.0);
    let span = rt.state.visible.end - rt.state.visible.start;
    assert!(
        span > 1,
        "the viewport reports its rows: {:?}",
        rt.state.visible
    );
    let selected = |rt: &Runtime<Fnav>| {
        rt.state
            .selected
            .lead()
            .and_then(|path| rt.state.entries.iter().position(|e| e.path == path))
    };

    press(&mut rt, Key::PageDown);
    assert_eq!(selected(&rt), Some(span));
    press(&mut rt, Key::PageDown);
    assert_eq!(selected(&rt), Some((span * 2).min(29)));
    press(&mut rt, Key::PageUp);
    assert_eq!(selected(&rt), Some(span));
    press(&mut rt, Key::PageUp);
    assert_eq!(selected(&rt), Some(0));
    press(&mut rt, Key::PageUp);
    assert_eq!(selected(&rt), Some(0));
}

#[test]
fn shift_page_keys_extend_the_selection_to_the_screenful() {
    let dir = PathBuf::from("/corrodex/a");
    let entries: Vec<Entry> = (0..30)
        .map(|i| entry(&dir, &format!("item{i:02}.txt")))
        .collect();
    let mut state = fnav(dir.clone(), entries);
    state.selected.select(dir.join("item00.txt"));
    let mut rt = runtime(state);
    rt.settle_all();
    rt.frame(0.0);
    let span = (rt.state.visible.end - rt.state.visible.start).min(29);

    press_shift(&mut rt, Key::PageDown);
    assert_eq!(rt.state.selected.len(), span + 1);
    assert!(
        rt.state
            .selected
            .contains(&dir.join(format!("item{span:02}.txt")))
    );

    press_shift(&mut rt, Key::PageUp);
    assert_eq!(rt.state.selected.len(), 1);
    assert!(rt.state.selected.contains(&dir.join("item00.txt")));
}

#[test]
fn alt_arrows_walk_back_and_forward_through_history() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.back = vec![Location::Folder(dir.join("previous"))];
    let mut rt = runtime(state);

    press_alt_key(&mut rt, Key::Left);
    assert_eq!(rt.state.dir, dir.join("previous"));
    assert_eq!(rt.state.forward, vec![Location::Folder(dir.clone())]);

    press_alt_key(&mut rt, Key::Right);
    assert_eq!(rt.state.dir, dir);
    assert_eq!(rt.state.back, vec![Location::Folder(dir.join("previous"))]);
}

#[test]
fn sorting_orders_by_key_direction_and_folder_grouping() {
    let dir = PathBuf::from("/corrodex/a");
    let file = |name: &str, size: u64| Entry {
        size,
        ..entry(&dir, name)
    };
    let folder = |name: &str, size: u64| Entry {
        dir: true,
        size,
        ..entry(&dir, name)
    };
    let mut s = fnav(
        dir.clone(),
        vec![
            file("b10.txt", 5),
            folder("Zdir", 7),
            file("b2.txt", 9),
            folder("adir", 1),
        ],
    );
    let names = |s: &Fnav| s.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();

    // The default: folders on top, names natural and case-insensitive.
    resort(&mut s);
    assert_eq!(names(&s), ["adir", "Zdir", "b2.txt", "b10.txt"]);

    // Size starts at the biggest, folders still grouped.
    sort_by(&mut s, SortKey::Size);
    assert_eq!(names(&s), ["Zdir", "adir", "b2.txt", "b10.txt"]);

    // Pressing the same key flips the direction.
    sort_by(&mut s, SortKey::Size);
    assert_eq!(names(&s), ["adir", "Zdir", "b10.txt", "b2.txt"]);

    // Interleaved, folders join the size order.
    toggle_folders_first(&mut s);
    assert_eq!(names(&s), ["adir", "b10.txt", "Zdir", "b2.txt"]);
}

#[test]
fn size_sort_orders_folders_by_their_counted_bytes_over_metadata_size() {
    let dir = PathBuf::from("/corrodex/a");
    let folder = |name: &str| Entry {
        dir: true,
        size: 4096,
        ..entry(&dir, name)
    };
    let file = Entry {
        size: 500,
        ..entry(&dir, "medium.txt")
    };
    let mut s = fnav(
        dir.clone(),
        vec![folder("small-folder"), folder("big-folder"), file],
    );
    s.sizes.insert(
        dir.join("small-folder"),
        SizeState {
            items: 1,
            bytes: 10,
            failed: false,
        },
    );
    s.sizes.insert(
        dir.join("big-folder"),
        SizeState {
            items: 1,
            bytes: 1000,
            failed: false,
        },
    );
    s.sort = Sort {
        key: SortKey::Size,
        dir: SortDir::Desc,
        folders_first: false,
    };

    resort(&mut s);

    let names: Vec<&str> = s.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["big-folder", "medium.txt", "small-folder"]);
}

#[test]
fn landing_a_folder_count_resorts_a_size_sorted_listing() {
    let dir = PathBuf::from("/corrodex/a");
    let folder = |name: &str| Entry {
        dir: true,
        size: 1,
        ..entry(&dir, name)
    };
    let mut s = fnav(dir.clone(), vec![folder("a"), folder("z")]);
    s.sort = Sort {
        key: SortKey::Size,
        dir: SortDir::Desc,
        folders_first: true,
    };
    resort(&mut s);
    assert_eq!(s.entries[0].name, "a");

    land_size(
        &mut s,
        DirStats {
            path: dir.join("z"),
            items: 1,
            bytes: 1000,
            error: None,
        },
    );
    assert_eq!(s.entries[0].name, "z");
}

#[test]
fn applying_a_listing_sorts_folders_by_counted_bytes_when_sorted_by_size() {
    let dir = PathBuf::from("/corrodex/a");
    let folder = |name: &str| Entry {
        dir: true,
        size: 4096,
        ..entry(&dir, name)
    };
    let mut s = fnav(dir.clone(), Vec::new());
    s.sort = Sort {
        key: SortKey::Size,
        dir: SortDir::Desc,
        folders_first: false,
    };
    s.sizes.insert(
        dir.join("a"),
        SizeState {
            items: 1,
            bytes: 10,
            failed: false,
        },
    );
    s.sizes.insert(
        dir.join("z"),
        SizeState {
            items: 1,
            bytes: 1000,
            failed: false,
        },
    );

    let sort = s.sort;
    apply_listing(
        &mut s,
        Listing {
            dir: dir.clone(),
            entries: vec![folder("a"), folder("z")],
            error: None,
            order: SortOrder::from_worker(sort),
        },
    );

    let names: Vec<&str> = s.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["z", "a"]);
}

#[test]
fn a_landed_listing_and_find_follow_the_sort() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    sort_by(&mut s, SortKey::Size); // the biggest first
    let item = |name: &str, size: u64| Entry {
        size,
        ..entry(&dir, name)
    };

    apply_listing(
        &mut s,
        Listing {
            dir: dir.clone(),
            entries: vec![item("small.txt", 1), item("big.txt", 9)],
            error: None,
            order: SortOrder::from_worker(Sort::default()),
        },
    );
    assert_eq!(s.entries[0].name, "big.txt");

    land_find(&mut s, vec![item("small.txt", 1), item("big.txt", 9)]);
    assert_eq!(s.hits[0].name, "big.txt");
}

#[test]
fn clicking_a_header_sorts_and_clicking_again_flips_it() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![
            Entry {
                size: 5,
                ..entry(&dir, "a.txt")
            },
            Entry {
                size: 9,
                ..entry(&dir, "b.txt")
            },
        ],
    ));

    click(&mut rt, "header-size");
    assert_eq!(rt.state.sort.key, SortKey::Size);
    assert_eq!(rt.state.sort.dir, SortDir::Desc);
    assert_eq!(rt.state.entries[0].name, "b.txt");

    click(&mut rt, "header-size");
    assert_eq!(rt.state.sort.dir, SortDir::Asc);
    assert_eq!(rt.state.entries[0].name, "a.txt");
}

#[test]
fn cmd_s_cycles_the_sort_and_shift_flips_it() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    press(&mut rt, Key::Command('s'));
    assert_eq!(rt.state.sort.key, SortKey::Modified);
    assert_eq!(rt.state.sort.dir, SortDir::Desc);

    rt.key(KeyEvent {
        key: Key::Command('s'),
        mods: Mods {
            shift: true,
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    });
    rt.frame(0.0);
    assert_eq!(rt.state.sort.dir, SortDir::Asc);

    // The cycle reaches Created, which has no column, and wraps to Name.
    for key in [SortKey::Size, SortKey::Created, SortKey::Name] {
        press(&mut rt, Key::Command('s'));
        assert_eq!(rt.state.sort.key, key);
    }

    press(&mut rt, Key::Command('g'));
    assert!(!rt.state.sort.folders_first);
}

#[test]
fn the_background_menu_sorts_and_flips_the_direction() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![
            Entry {
                size: 5,
                ..entry(&dir, "a.txt")
            },
            Entry {
                size: 9,
                ..entry(&dir, "b.txt")
            },
        ],
    ));

    // Near the top, so the whole menu (it grew with terminal and settings) is on the window.
    right_click_at(&mut rt, 20.0, 20.0);
    click(&mut rt, "menu-sort");
    click(&mut rt, "menu-sort-size");
    assert_eq!(rt.state.sort.key, SortKey::Size);
    assert_eq!(rt.state.sort.dir, SortDir::Desc);
    assert_eq!(rt.state.entries[0].name, "b.txt");
    assert!(rt.state.menu.is_none());

    // Choosing the active key again flips it back.
    right_click_at(&mut rt, 20.0, 20.0);
    click(&mut rt, "menu-sort");
    click(&mut rt, "menu-sort-size");
    assert_eq!(rt.state.sort.dir, SortDir::Asc);
    assert_eq!(rt.state.entries[0].name, "a.txt");

    right_click_at(&mut rt, 20.0, 20.0);
    click(&mut rt, "menu-sort");
    click(&mut rt, "menu-sort-folders");
    assert!(!rt.state.sort.folders_first);
}

#[test]
fn the_status_bar_names_the_active_sort() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));
    let texts = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .filter_map(|e| e.text)
            .collect::<Vec<_>>()
    };

    assert!(texts(&rt).iter().any(|text| text == "Sorted by name"));

    press(&mut rt, Key::Command('s')); // modified, descending
    assert!(texts(&rt).iter().any(|text| text == "Sorted by modified"));
}

#[test]
fn shift_click_selects_the_range_and_cmd_click_toggles() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            entry(&dir, "b.txt"),
            entry(&dir, "c.txt"),
        ],
    );
    let names = |s: &Fnav| s.selected.paths().to_vec();

    select_path(&mut s, &dir.join("a.txt"));
    assert_eq!(names(&s), vec![dir.join("a.txt")]);

    s.held = Mods {
        shift: true,
        ..Default::default()
    };
    select_path(&mut s, &dir.join("c.txt"));
    assert_eq!(
        names(&s),
        vec![dir.join("a.txt"), dir.join("b.txt"), dir.join("c.txt")]
    );
    // The anchor stays, so a shorter Shift range shrinks the set again.
    select_path(&mut s, &dir.join("b.txt"));
    assert_eq!(names(&s), vec![dir.join("a.txt"), dir.join("b.txt")]);

    s.held = Mods {
        cmd: true,
        ..Default::default()
    };
    select_path(&mut s, &dir.join("a.txt"));
    assert_eq!(names(&s), vec![dir.join("b.txt")]);
    select_path(&mut s, &dir.join("c.txt"));
    assert_eq!(names(&s), vec![dir.join("b.txt"), dir.join("c.txt")]);
}

#[test]
fn shift_arrows_extend_the_selection_without_wrapping() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            entry(&dir, "b.txt"),
            entry(&dir, "c.txt"),
        ],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);
    let shift = |rt: &mut Runtime<Fnav>, key: Key| {
        rt.key(KeyEvent {
            key,
            mods: Mods {
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(0.0);
    };
    let paths = |rt: &Runtime<Fnav>| rt.state.selected.paths().to_vec();

    shift(&mut rt, Key::Down);
    assert_eq!(paths(&rt), vec![dir.join("b.txt"), dir.join("c.txt")]);
    // Clamps at the end instead of wrapping.
    shift(&mut rt, Key::Down);
    assert_eq!(paths(&rt), vec![dir.join("b.txt"), dir.join("c.txt")]);
    // Shrinking walks back toward the anchor.
    shift(&mut rt, Key::Up);
    assert_eq!(paths(&rt), vec![dir.join("b.txt")]);
    shift(&mut rt, Key::Up);
    assert_eq!(paths(&rt), vec![dir.join("a.txt"), dir.join("b.txt")]);
}

#[test]
fn opening_a_selection_launches_files_and_enters_the_lead_folder() {
    let dir = PathBuf::from("/corrodex/a");
    let entries = vec![
        (dir.join("a.txt"), false),
        (dir.join("one"), true),
        (dir.join("b.txt"), false),
        (dir.join("two"), true),
    ];

    let (files, folder) = open_plan(&entries, Some(&dir.join("two")));
    assert_eq!(files, vec![dir.join("a.txt"), dir.join("b.txt")]);
    assert_eq!(folder, Some(dir.join("two")));

    // Without a lead folder, the first one wins; tabs will open the rest.
    let (_, folder) = open_plan(&entries, Some(&dir.join("a.txt")));
    assert_eq!(folder, Some(dir.join("one")));
}

#[test]
fn opening_a_batch_keeps_the_last_failure_with_its_file_name() {
    let dir = PathBuf::from("/corrodex/a");
    let paths = vec![
        dir.join("bad.txt"),
        dir.join("fine.txt"),
        dir.join("worse.txt"),
    ];
    let result = last_open_failure(paths, |path| {
        if path.file_name().is_some_and(|name| name == "fine.txt") {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no handler",
            ))
        }
    });
    assert_eq!(
        result.map(|failure| failure.to_string()).as_deref(),
        Some("Can't open worse.txt: no handler")
    );

    let ok = last_open_failure(vec![dir.join("fine.txt")], |_| Ok(()));
    assert!(ok.is_none());
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn opener_cache_keys_use_lowercased_extensions_or_the_path_for_extensionless_files() {
    assert_eq!(open_info_key(Path::new("/a/notes.MD")), ext_key("md"));
    assert_eq!(open_info_key(Path::new("/a/b.tar.gz")), ext_key("gz"));
    assert_eq!(extension_key(Path::new("/a/notes.MD")), Some("md".into()));
    assert_eq!(extension_key(Path::new("/a/README")), None);
    assert_ne!(
        open_info_key(Path::new("/a/README")),
        open_info_key(Path::new("/a/OTHER"))
    );
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_terminal_opens_in_the_requested_folder() {
    let dir = PathBuf::from("/corrodex/a");

    let command = terminal_in("ghostty", &dir);
    assert_eq!(command.get_current_dir(), Some(dir.as_path()));
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["--working-directory=/corrodex/a"]
    );

    // A terminal with no working-directory flag still inherits the folder.
    let command = terminal_in("xterm", &dir);
    assert_eq!(command.get_current_dir(), Some(dir.as_path()));
    assert_eq!(command.get_args().next(), None);

    let command = terminal_in("wezterm", &dir);
    assert_eq!(command.get_current_dir(), Some(dir.as_path()));
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["start", "--cwd", "/corrodex/a", "--"]
    );
}

#[test]
fn the_row_menu_names_the_default_app_for_a_file() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "notes.txt"), entry(&dir, "plain.txt")],
    );
    state.open_infos.insert(
        ext_key("txt"),
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(editor.clone()),
            apps: vec![editor],
        },
    );
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-notes.txt");
    let menu_open = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("menu-open"))
            .and_then(|e| e.label)
    };
    assert_eq!(menu_open(&rt).as_deref(), Some("Open in Text Editor"));
    press(&mut rt, Key::Escape);

    rt.update(|s, _| {
        s.open_infos.insert(ext_key("txt"), OpenTargets::default());
    });
    rt.frame(0.0);
    right_click(&mut rt, "entry-plain.txt");
    assert_eq!(menu_open(&rt).as_deref(), Some("Open"));
}

#[test]
fn extensionless_files_cache_opener_info_by_path() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let viewer = app("viewer.desktop", "Viewer");
    let readme = dir.join("README");
    let other = dir.join("OTHER");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "README"), entry(&dir, "OTHER")],
    );
    state.open_infos.insert(
        open_info_key(&readme),
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(editor),
            apps: Vec::new(),
        },
    );
    state.open_infos.insert(
        open_info_key(&other),
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(viewer),
            apps: Vec::new(),
        },
    );
    let mut rt = runtime(state);

    let menu_open = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("menu-open"))
            .and_then(|e| e.label)
    };
    right_click(&mut rt, "entry-README");
    assert_eq!(menu_open(&rt).as_deref(), Some("Open in Text Editor"));
    press(&mut rt, Key::Escape);
    right_click(&mut rt, "entry-OTHER");
    assert_eq!(menu_open(&rt).as_deref(), Some("Open in Viewer"));
}

#[test]
fn a_session_override_names_the_row_menu_open_item() {
    let dir = PathBuf::from("/corrodex/a");
    let pager = app("pager.desktop", "Pager");
    let state = fnav_cached(dir.clone(), vec![entry(&dir, "notes.txt")]);
    let mut rt = runtime(state);
    let menu_open = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("menu-open"))
            .and_then(|e| e.label)
    };

    rt.update(|s, _| {
        s.open_overrides
            .insert("txt".into(), OpenChoice::App(pager.clone()));
    });
    rt.frame(0.0);
    right_click(&mut rt, "entry-notes.txt");
    assert_eq!(menu_open(&rt).as_deref(), Some("Open in Pager"));
    press(&mut rt, Key::Escape);

    rt.update(|s, _| {
        s.open_overrides
            .insert("txt".into(), OpenChoice::Command("editor %f".into()));
    });
    rt.frame(0.0);
    right_click(&mut rt, "entry-notes.txt");
    assert_eq!(menu_open(&rt).as_deref(), Some("Open"));
}

#[test]
fn the_row_menu_offers_open_with_only_for_files() {
    let dir = PathBuf::from("/corrodex/a");
    let pin = PathBuf::from("/corrodex/pinned");
    let mut state = fnav_cached(
        dir.clone(),
        vec![
            entry(&dir, "notes.txt"),
            Entry {
                dir: true,
                ..entry(&dir, "sub")
            },
        ],
    );
    state.pinned = vec![pin.clone()];
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-notes.txt");
    let item = rt
        .find("menu-open-with")
        .expect("a file row offers Open with");
    let open_with = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("menu-open-with"))
        .expect("the Open with item");
    assert_eq!(open_with.label.as_deref(), Some("Open with…"));
    assert!(item.1 > 0.0);
    press(&mut rt, Key::Escape);

    right_click(&mut rt, "entry-sub");
    assert!(rt.find("menu-open-with").is_none());
    press(&mut rt, Key::Escape);

    right_click(&mut rt, &format!("pin-{}", pin.display()));
    assert!(rt.find("menu-open-with").is_none());
    press(&mut rt, Key::Escape);

    right_click_at(&mut rt, 400.0, 400.0);
    assert!(rt.find("menu-open-with").is_none());
}

#[test]
fn the_open_with_chooser_lists_apps_default_badge_and_set_default() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let viewer = app("viewer.desktop", "Viewer");
    let path = dir.join("notes.txt");
    let targets = OpenTargets {
        mime: Some("text/plain".into()),
        default: Some(editor.clone()),
        apps: vec![editor, viewer],
    };
    let mut state = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    state.prompt = Some(open_with_prompt(path, targets, false));
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    let shown = texts(&rt);
    for expected in [
        "Open with",
        "notes.txt",
        "Text Editor",
        "Viewer",
        "Default",
        "Use %f for the file path",
    ] {
        assert!(
            shown.iter().any(|text| text == expected),
            "{expected}: {shown:?}"
        );
    }
    assert!(rt.find("open-app-editor.desktop").is_some());
    assert!(rt.find("open-app-viewer.desktop").is_some());
    assert!(rt.find("open-default-editor.desktop").is_none());
    let set_default = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("open-default-viewer.desktop"))
        .expect("a Set default action for a non-default app");
    assert_eq!(set_default.label.as_deref(), Some("Set default"));
    assert_eq!(set_default.role, "button");
    assert!(rt.find("open-command").is_some());
    assert!(rt.find("open-remember").is_some());
    let run = rt.find("open-run").expect("the Run command button");
    assert!(run.1 > 0.0);
    assert!(a11y_disabled(&rt, "open-run"));
    assert_interactive_roles_have_help(&rt, "open with chooser");
}

#[test]
fn the_open_with_chooser_fits_the_minimum_window() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let apps: Vec<DesktopApp> = (0..5)
        .map(|index| app(&format!("app{index}.desktop"), &format!("App {index}")))
        .collect();
    let path = dir.join("notes.txt");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    state.prompt = Some(open_with_prompt(
        path,
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(editor),
            apps,
        },
        false,
    ));
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    let (rect, _) = rt.presented("prompt").expect("the chooser");
    assert!(rect[0] >= 15.5, "{rect:?}");
    assert!(rect[0] + rect[2] <= 504.5, "{rect:?}");
    assert!(rect[1] >= -0.5 && rect[1] + rect[3] <= 400.5, "{rect:?}");
    assert!(rt.find("open-apps").is_some());
    assert!(rt.find("open-command").is_some());
    assert!(rt.find("open-remember").is_some());
    assert!(rt.find("open-run").is_some());
}

#[test]
fn the_open_with_chooser_falls_back_to_the_command_field_without_apps() {
    let dir = PathBuf::from("/corrodex/a");
    let path = dir.join("README");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "README")]);
    state.prompt = Some(open_with_prompt(path, OpenTargets::default(), false));
    let mut rt = runtime(state);
    rt.frame(0.0);

    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "No registered apps found"),
        "{shown:?}"
    );
    assert!(rt.find("open-command").is_some());
    assert!(rt.find("open-remember").is_none());
    assert!(!rt.elements().iter().any(|e| {
        e.key
            .as_deref()
            .is_some_and(|key| key.starts_with("open-default-"))
    }));
    assert!(a11y_disabled(&rt, "open-run"));
}

#[test]
fn the_open_with_chooser_hides_set_default_without_a_mime_type_but_keeps_remember() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let viewer = app("viewer.desktop", "Viewer");
    let path = dir.join("notes.txt");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    state.prompt = Some(open_with_prompt(
        path,
        OpenTargets {
            mime: None,
            default: None,
            apps: vec![editor, viewer],
        },
        false,
    ));
    let mut rt = runtime(state);
    rt.frame(0.0);

    assert!(rt.find("open-app-viewer.desktop").is_some());
    assert!(!rt.elements().iter().any(|e| {
        e.key
            .as_deref()
            .is_some_and(|key| key.starts_with("open-default-"))
    }));
    assert!(rt.find("open-remember").is_some());
}

#[test]
fn the_open_with_remember_toggle_flips_and_a_command_enables_run() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let path = dir.join("notes.txt");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    state.prompt = Some(open_with_prompt(
        path,
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(editor),
            apps: Vec::new(),
        },
        false,
    ));
    let mut rt = runtime(state);
    rt.settle_all();
    rt.frame(0.0);

    assert!(a11y_disabled(&rt, "open-run"));
    click(&mut rt, "open-remember");
    let remember = match rt.state.prompt.as_ref().expect("the chooser") {
        Prompt::OpenWith { remember, .. } => *remember,
        _ => panic!("the chooser"),
    };
    assert!(remember);
    assert!(a11y_disabled(&rt, "open-run"));

    rt.update(|s, _| {
        if let Some(Prompt::OpenWith { edit, .. }) = s.prompt.as_mut() {
            edit.text = "editor %f".into();
        }
    });
    rt.frame(0.0);
    assert!(!a11y_disabled(&rt, "open-run"));

    click(&mut rt, "open-remember");
    let remember = match rt.state.prompt.as_ref().expect("the chooser") {
        Prompt::OpenWith { remember, .. } => *remember,
        _ => panic!("the chooser"),
    };
    assert!(!remember);
}

#[test]
fn the_menu_open_with_action_opens_the_chooser_from_cached_targets() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let path = dir.join("notes.txt");
    let targets = OpenTargets {
        mime: Some("text/plain".into()),
        default: Some(editor.clone()),
        apps: vec![editor],
    };
    let mut state = fnav_cached(dir.clone(), vec![entry(&dir, "notes.txt")]);
    state.open_infos.insert(ext_key("txt"), targets.clone());
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-notes.txt");
    click(&mut rt, "menu-open-with");
    assert!(rt.state.menu.is_none());
    match rt.state.prompt.as_ref().expect("the chooser") {
        Prompt::OpenWith {
            path: actual,
            targets: actual_targets,
            edit,
            remember,
        } => {
            assert_eq!(actual, &path);
            assert_eq!(actual_targets, &targets);
            assert!(edit.text.is_empty());
            assert!(edit.focused);
            assert!(!remember);
        }
        _ => panic!("the chooser"),
    }
    assert!(rt.find("open-app-editor.desktop").is_some());
}

#[test]
fn applying_a_lookup_lands_in_the_cache() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let targets = OpenTargets {
        mime: Some("text/plain".into()),
        default: Some(editor.clone()),
        apps: vec![editor],
    };
    let mut s = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);

    assert!(apply_open_lookup(
        &mut s,
        OpenLookup {
            key: ext_key("txt"),
            targets: targets.clone(),
        }
    ));
    assert_eq!(s.open_infos.get(&ext_key("txt")), Some(&targets));
}

#[test]
fn a_chooser_event_caches_targets_and_opens_the_chooser() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let path = dir.join("notes.txt");
    let targets = OpenTargets {
        mime: Some("text/plain".into()),
        default: Some(editor.clone()),
        apps: vec![editor],
    };
    let mut rt = runtime(fnav(dir.clone(), vec![entry(&dir, "notes.txt")]));

    rt.update(|s, _| {
        assert!(apply_open_event(
            s,
            OpenEvent::Choose {
                path: path.clone(),
                targets: targets.clone(),
            }
        ));
    });
    rt.frame(0.0);

    assert_eq!(rt.state.open_infos.get(&ext_key("txt")), Some(&targets));
    match rt.state.prompt.as_ref().expect("the chooser") {
        Prompt::OpenWith {
            path: actual,
            targets: actual_targets,
            edit,
            remember,
        } => {
            assert_eq!(actual, &path);
            assert_eq!(actual_targets, &targets);
            assert!(edit.text.is_empty());
            assert!(edit.focused);
            assert!(!remember);
        }
        _ => panic!("the chooser"),
    }
    assert!(rt.find("open-app-editor.desktop").is_some());
}

#[test]
fn open_events_surface_failures_and_set_default_in_cache_and_chooser() {
    let dir = PathBuf::from("/corrodex/a");
    let editor = app("editor.desktop", "Text Editor");
    let viewer = app("viewer.desktop", "Viewer");
    let path = dir.join("notes.txt");
    let targets = OpenTargets {
        mime: Some("text/plain".into()),
        default: Some(editor.clone()),
        apps: vec![editor.clone(), viewer.clone()],
    };
    let other = OpenTargets {
        mime: Some("image/png".into()),
        default: Some(editor),
        apps: Vec::new(),
    };
    let mut s = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    s.open_infos.insert(ext_key("txt"), targets.clone());
    s.open_infos.insert(ext_key("png"), other.clone());
    s.prompt = Some(open_with_prompt(path, targets, true));
    if let Some(Prompt::OpenWith { edit, .. }) = s.prompt.as_mut() {
        edit.text = "keep %f".into();
    }

    assert!(apply_open_event(
        &mut s,
        OpenEvent::DefaultSet {
            mime: "text/plain".into(),
            app: viewer.clone(),
        }
    ));
    let updated = s.open_infos.get(&ext_key("txt")).expect("the cached info");
    assert_eq!(
        updated.default.as_ref().map(|app| app.id.as_str()),
        Some("viewer.desktop")
    );
    assert_eq!(updated.apps[0].id, "viewer.desktop");
    assert_eq!(updated.apps.len(), 2);
    assert_eq!(s.open_infos.get(&ext_key("png")), Some(&other));
    match s.prompt.as_ref().expect("the chooser") {
        Prompt::OpenWith {
            targets,
            edit,
            remember,
            ..
        } => {
            assert_eq!(
                targets.default.as_ref().map(|app| app.id.as_str()),
                Some("viewer.desktop")
            );
            assert_eq!(targets.apps[0].id, "viewer.desktop");
            assert_eq!(edit.text, "keep %f");
            assert!(*remember);
        }
        _ => panic!("the chooser"),
    }

    assert!(apply_open_event(
        &mut s,
        OpenEvent::Failure(OpenFailure("Can't open notes.txt: no handler".into()))
    ));
    assert_eq!(s.error.as_deref(), Some("Can't open notes.txt: no handler"));
    assert!(apply_open_event(
        &mut s,
        OpenEvent::DefaultFailed("Can't set default app: denied".into())
    ));
    assert_eq!(s.error.as_deref(), Some("Can't set default app: denied"));
}

#[test]
fn remembering_a_choice_uses_it_for_the_extension_on_the_next_open() {
    let dir = PathBuf::from("/corrodex/a");
    let notes = dir.join("notes.MD");
    let other = dir.join("other.md");
    let readme = dir.join("README");
    let editor = app("editor.desktop", "Text Editor");
    let mut s = fnav(
        dir.clone(),
        vec![entry(&dir, "notes.MD"), entry(&dir, "README")],
    );

    remember_open_choice(&mut s, &notes, OpenChoice::App(editor.clone()), true);
    assert_eq!(
        s.open_overrides.get("md"),
        Some(&OpenChoice::App(editor.clone()))
    );
    assert_eq!(
        open_choice_for(&s, &notes),
        Some(OpenChoice::App(editor.clone()))
    );
    assert_eq!(
        open_choice_for(&s, &other),
        Some(OpenChoice::App(editor.clone()))
    );
    assert_eq!(open_label(&s, &notes), "Open in Text Editor");

    remember_open_choice(&mut s, &readme, OpenChoice::App(editor.clone()), true);
    assert_eq!(s.open_overrides.len(), 1);
    assert_eq!(open_choice_for(&s, &readme), None);

    remember_open_choice(
        &mut s,
        &notes,
        OpenChoice::Command("editor %f".into()),
        true,
    );
    assert_eq!(
        open_choice_for(&s, &notes),
        Some(OpenChoice::Command("editor %f".into()))
    );
    assert_eq!(open_label(&s, &notes), "Open");

    remember_open_choice(&mut s, &notes, OpenChoice::App(editor.clone()), false);
    assert!(s.open_overrides.is_empty());
    assert_eq!(open_choice_for(&s, &notes), None);

    let plain = dir.join("plain.txt");
    s.open_infos.insert(
        ext_key("txt"),
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(editor.clone()),
            apps: vec![editor.clone()],
        },
    );
    assert_eq!(open_choice_for(&s, &plain), Some(OpenChoice::App(editor)));
}

#[test]
fn choosing_an_app_from_the_chooser_remembers_it_and_closes_the_chooser() {
    let dir = PathBuf::from("/corrodex/a");
    let path = dir.join("notes.txt");
    let editor = DesktopApp {
        id: "editor.desktop".into(),
        name: "Editor".into(),
        ..DesktopApp::default()
    };
    let mut s = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    s.prompt = Some(open_with_prompt(
        path.clone(),
        OpenTargets {
            mime: Some("text/plain".into()),
            default: None,
            apps: vec![editor.clone()],
        },
        true,
    ));

    choose_open_app(&mut s, editor.clone());

    assert!(s.prompt.is_none());
    assert_eq!(
        s.open_overrides.get("txt"),
        Some(&OpenChoice::App(editor.clone()))
    );
    assert_eq!(open_choice_for(&s, &path), Some(OpenChoice::App(editor)));
}

#[test]
fn toggling_remember_does_nothing_for_an_extensionless_file() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "README")]);
    s.prompt = Some(open_with_prompt(
        dir.join("README"),
        OpenTargets::default(),
        false,
    ));

    toggle_open_remember(&mut s);

    let remember = match s.prompt.as_ref().expect("the chooser") {
        Prompt::OpenWith { remember, .. } => *remember,
        _ => panic!("the chooser"),
    };
    assert!(!remember);
}

#[test]
fn session_override_and_cached_default_decide_the_open_choice() {
    let dir = PathBuf::from("/corrodex/a");
    let path = dir.join("notes.txt");
    let editor = app("editor.desktop", "Text Editor");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "notes.txt")]);
    s.open_infos.insert(
        ext_key("txt"),
        OpenTargets {
            mime: Some("text/plain".into()),
            default: Some(editor.clone()),
            apps: vec![editor.clone()],
        },
    );
    assert_eq!(
        open_choice_for(&s, &path),
        Some(OpenChoice::App(editor.clone()))
    );
    s.open_overrides
        .insert("txt".into(), OpenChoice::Command("nvim %f".into()));
    assert_eq!(
        open_choice_for(&s, &path),
        Some(OpenChoice::Command("nvim %f".into()))
    );
}

#[test]
fn cmd_a_selects_every_row() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    ));

    press(&mut rt, Key::Command('a'));

    assert_eq!(
        rt.state.selected.paths().to_vec(),
        vec![dir.join("a.txt"), dir.join("b.txt")]
    );
}

#[test]
fn a_multi_selection_copies_and_deletes_together() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            entry(&dir, "b.txt"),
            entry(&dir, "c.txt"),
        ],
    );
    s.held = Mods {
        cmd: true,
        ..Default::default()
    };
    select_path(&mut s, &dir.join("a.txt"));
    select_path(&mut s, &dir.join("c.txt"));

    copy_selected(&mut s, true);
    let clip = s.clip.as_ref().expect("a clipboard");
    assert_eq!(clip.paths, vec![dir.join("a.txt"), dir.join("c.txt")]);
    assert!(clip.cut);

    delete_selected(&mut s);
    let prompt = s.prompt.as_ref().expect("a delete prompt");
    let Prompt::Delete(targets) = prompt else {
        panic!("a delete prompt")
    };
    assert_eq!(targets, &vec![dir.join("a.txt"), dir.join("c.txt")]);
    assert!(delete_body(&s, targets).contains("2 items"));
}

#[test]
fn the_status_bar_sums_a_multi_selection() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![
            Entry {
                size: 1024,
                ..entry(&dir, "a.bin")
            },
            Entry {
                size: 2048,
                ..entry(&dir, "b.bin")
            },
        ],
    );
    let paths = state
        .entries
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    state.selected.replace(paths);
    let rt = runtime(state);

    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts
            .iter()
            .any(|text| text.contains("2 items selected · 3.0 KB")),
        "{texts:?}"
    );
}

#[test]
fn f2_prefills_the_rename_prompt_with_the_selected_name() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Function(2));
    let prompt = rt.state.prompt.as_ref().expect("a rename prompt");
    let Prompt::Rename(edit) = prompt else {
        panic!("a rename prompt")
    };
    assert_eq!(edit.text, "b.txt");

    press(&mut rt, Key::Escape);
    assert!(rt.state.prompt.is_none());
}

#[test]
fn cmd_shift_n_opens_an_empty_new_folder_prompt() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    rt.key(KeyEvent {
        key: Key::Command('n'),
        mods: Mods {
            shift: true,
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    });
    rt.frame(0.0);

    let prompt = rt.state.prompt.as_ref().expect("a new folder prompt");
    let Prompt::NewFolder(edit) = prompt else {
        panic!("a new folder prompt")
    };
    assert!(edit.text.is_empty());
}

#[test]
fn delete_asks_to_confirm_the_selected_path_and_escape_cancels() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Delete);
    let prompt = rt.state.prompt.as_ref().expect("a delete prompt");
    let Prompt::Delete(targets) = prompt else {
        panic!("a delete prompt")
    };
    assert_eq!(targets, &vec![dir.join("a.txt")]);

    press(&mut rt, Key::Escape);
    assert!(rt.state.prompt.is_none());
    assert!(!rt.state.op_pending);
}

#[test]
fn row_menu_copy_path_copies_the_right_clicked_row() {
    let clipboard = rune::clipboard::memory();
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);
    rt.use_clipboard(&clipboard);

    right_click(&mut rt, "entry-a.txt");
    assert_eq!(
        rt.state
            .menu
            .as_ref()
            .and_then(|menu| menu.target.as_deref()),
        Some(dir.join("a.txt").as_path())
    );
    assert_eq!(rt.state.selected.lead(), Some(dir.join("a.txt").as_path()));

    click(&mut rt, "menu-copy-path");
    assert!(rt.state.menu.is_none());
    assert_eq!(
        clipboard.text().unwrap().as_str(),
        dir.join("a.txt").display().to_string()
    );
}

#[test]
fn row_menu_opens_a_symbolic_link_prompt_for_the_right_clicked_file() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-a.txt");
    assert!(rt.find("menu-link-symbolic").is_none());
    click(&mut rt, "menu-links");
    assert!(
        rt.state.menu.is_some(),
        "opening the submenu keeps the menu"
    );
    click(&mut rt, "menu-link-symbolic");

    let prompt = rt.state.prompt.as_ref().expect("a link prompt");
    let Prompt::Link { kind, source, edit } = prompt else {
        panic!("a link prompt")
    };
    assert_eq!(*kind, LinkKind::Symbolic);
    assert_eq!(source, &dir.join("a.txt"));
    assert_eq!(edit.text, "a.txt symlink");
    assert_eq!((edit.anchor, edit.focus), (0, edit.text.len()));
    assert!(edit.focused);
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts.iter().any(|text| text == "New symbolic link"),
        "{texts:?}"
    );
}

#[test]
fn row_menu_opens_a_hard_link_prompt_for_the_right_clicked_file() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-a.txt");
    click(&mut rt, "menu-links");
    click(&mut rt, "menu-link-hard");

    let prompt = rt.state.prompt.as_ref().expect("a link prompt");
    let Prompt::Link { kind, source, edit } = prompt else {
        panic!("a link prompt")
    };
    assert_eq!(*kind, LinkKind::Hard);
    assert_eq!(source, &dir.join("a.txt"));
    assert_eq!(edit.text, "a.txt hardlink");
    assert_eq!((edit.anchor, edit.focus), (0, edit.text.len()));
    assert!(edit.focused);
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts.iter().any(|text| text == "New hard link"),
        "{texts:?}"
    );
}

#[test]
fn folder_menu_disables_the_hard_link_but_keeps_the_symbolic_link() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            Entry {
                dir: true,
                ..entry(&dir, "sub")
            },
        ],
    );
    state.selected.select(dir.join("sub"));
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-sub");
    click(&mut rt, "menu-links");
    assert!(rt.find("menu-link-symbolic").is_some());
    assert!(rt.find("menu-link-hard").is_some());
    assert!(!a11y_disabled(&rt, "menu-link-symbolic"));
    assert!(a11y_disabled(&rt, "menu-link-hard"));

    click(&mut rt, "menu-link-hard");
    assert!(
        rt.state.menu.is_some(),
        "a disabled item keeps the menu open"
    );
    assert!(rt.state.prompt.is_none());

    click(&mut rt, "menu-link-symbolic");
    assert!(rt.state.menu.is_none());
    let prompt = rt.state.prompt.as_ref().expect("a link prompt");
    assert!(matches!(
        prompt,
        Prompt::Link {
            kind: LinkKind::Symbolic,
            source,
            ..
        } if source == &dir.join("sub")
    ));
}

#[test]
fn row_menu_copy_and_cut_fill_the_clipboard() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-a.txt");
    click(&mut rt, "menu-copy");
    let clip = rt.state.clip.as_ref().expect("a copied clipboard");
    assert_eq!(clip.paths, vec![dir.join("a.txt")]);
    assert!(!clip.cut);

    right_click(&mut rt, "entry-a.txt");
    click(&mut rt, "menu-cut");
    let clip = rt.state.clip.as_ref().expect("a cut clipboard");
    assert_eq!(clip.paths, vec![dir.join("a.txt")]);
    assert!(clip.cut);
}

#[test]
fn the_empty_space_menu_shows_paste_disabled_without_a_clipboard() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    ));

    right_click(&mut rt, "entry-a.txt");
    assert!(rt.find("menu-paste").is_none());
    press(&mut rt, Key::Escape);

    right_click_at(&mut rt, 400.0, 400.0);
    assert!(
        rt.state
            .menu
            .as_ref()
            .is_some_and(|menu| menu.target.is_none())
    );
    assert!(rt.find("menu-paste").is_some());
    assert!(a11y_disabled(&rt, "menu-paste"));
    click(&mut rt, "menu-paste");
    assert!(
        rt.state.menu.is_some(),
        "a disabled item keeps the menu open"
    );
    assert!(!rt.state.op_pending);
    press(&mut rt, Key::Escape);
    assert!(rt.state.menu.is_none());

    rt.update(|s, _| {
        s.clip = Some(Clip {
            paths: vec![dir.join("b.txt")],
            cut: false,
        });
    });
    rt.frame(0.0);
    right_click_at(&mut rt, 400.0, 400.0);
    assert!(rt.find("menu-paste").is_some());
    assert!(!a11y_disabled(&rt, "menu-paste"));
    click(&mut rt, "menu-paste");
    assert!(rt.state.menu.is_none());
    assert!(rt.state.op_pending, "paste starts an operation");
}

#[test]
fn the_row_menu_groups_actions_in_order() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav_cached(dir.clone(), vec![entry(&dir, "a.txt")]));

    right_click(&mut rt, "entry-a.txt");
    let ys: Vec<f32> = [
        "menu-open",
        "menu-open-with",
        "menu-pin",
        "menu-rename",
        "menu-cut",
        "menu-copy",
        "menu-copy-path",
        "menu-links",
        "menu-delete",
        "menu-settings",
    ]
    .into_iter()
    .map(|key| rt.find(key).unwrap_or_else(|| panic!("missing {key}")).1)
    .collect();
    assert!(
        ys.windows(2).all(|pair| pair[0] < pair[1]),
        "row menu items out of order: {ys:?}"
    );
}

#[test]
fn the_background_menu_groups_actions_in_order() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    right_click_at(&mut rt, 20.0, 20.0);
    let ys: Vec<f32> = [
        "menu-new-folder",
        "menu-paste",
        "menu-hidden",
        "menu-refresh",
        "menu-terminal",
        "menu-sort",
        "menu-settings",
    ]
    .into_iter()
    .map(|key| rt.find(key).unwrap_or_else(|| panic!("missing {key}")).1)
    .collect();
    assert!(
        ys.windows(2).all(|pair| pair[0] < pair[1]),
        "background menu items out of order: {ys:?}"
    );
}

#[test]
fn the_sort_submenu_holds_the_sort_options_in_order() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    right_click_at(&mut rt, 20.0, 20.0);
    assert!(rt.find("menu-sort-name").is_none());
    click(&mut rt, "menu-sort");
    assert!(
        rt.state.menu.is_some(),
        "opening the submenu keeps the menu"
    );
    assert!(rt.find("context-sort").is_some());
    let ys: Vec<f32> = [
        "menu-sort-name",
        "menu-sort-modified",
        "menu-sort-size",
        "menu-sort-created",
        "menu-sort-folders",
    ]
    .into_iter()
    .map(|key| rt.find(key).unwrap_or_else(|| panic!("missing {key}")).1)
    .collect();
    assert!(
        ys.windows(2).all(|pair| pair[0] < pair[1]),
        "sort submenu items out of order: {ys:?}"
    );
}

#[test]
fn menu_rename_targets_the_right_clicked_row() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("b.txt"));
    let mut rt = runtime(state);

    right_click(&mut rt, "entry-a.txt");
    click(&mut rt, "menu-rename");

    let prompt = rt.state.prompt.as_ref().expect("a rename prompt");
    let Prompt::Rename(edit) = prompt else {
        panic!("a rename prompt")
    };
    assert_eq!(edit.text, "a.txt");
}

#[test]
fn the_background_menu_opens_a_terminal_here() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    right_click_at(&mut rt, 400.0, 400.0);

    // Offered, not pressed: pressing would spawn a real terminal.
    assert!(rt.find("menu-terminal").is_some());
}

#[test]
fn the_row_menu_opens_at_the_pointer() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav_cached(dir.clone(), vec![entry(&dir, "a.txt")]));

    let (x, y) = rt.find("entry-a.txt").expect("the row");
    right_click_at(&mut rt, x, y);

    let menu = rt.state.menu.as_ref().expect("a row menu");
    assert_eq!(menu.target.as_deref(), Some(dir.join("a.txt").as_path()));
    assert_eq!((menu.x, menu.y), (x, y));

    let (rect, _) = rt.presented("context").expect("the drawn menu");
    assert!(
        (rect[0] - x).abs() <= 1.0,
        "menu x {} vs pointer {x}",
        rect[0]
    );
    assert!(
        (rect[1] - y).abs() <= 1.0,
        "menu y {} vs pointer {y}",
        rect[1]
    );
}

#[test]
fn a_search_hit_opens_its_menu_and_navigates() {
    let dir = PathBuf::from("/corrodex/a");
    let hit = Entry {
        dir: true,
        ..entry(&dir, "sub")
    };
    let path = hit.path.clone();
    let mut state = fnav(dir.clone(), Vec::new());
    state.search.text = "su".into();
    state.hits = vec![hit];
    let mut rt = runtime(state);
    let key = format!("entry-{}", path.display());

    right_click(&mut rt, &key);
    assert_eq!(
        rt.state
            .menu
            .as_ref()
            .and_then(|menu| menu.target.as_deref()),
        Some(path.as_path())
    );
    press(&mut rt, Key::Escape);

    click(&mut rt, &key);
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.dir, path);
    assert!(rt.state.search.text.is_empty());
}

#[test]
fn right_click_on_a_pinned_folder_offers_to_unpin_it() {
    let dir = PathBuf::from("/corrodex/a");
    let pin = PathBuf::from("/corrodex/pinned");
    let mut state = fnav(dir, Vec::new());
    state.pinned = vec![pin.clone()];
    let mut rt = runtime(state);

    right_click(&mut rt, &format!("pin-{}", pin.display()));
    let menu = rt.state.menu.as_ref().expect("a pin menu");
    assert_eq!(menu.target.as_deref(), Some(pin.as_path()));
    assert!(menu.pinned);
    assert!(rt.find("menu-open").is_none());

    click(&mut rt, "menu-unpin");
    assert!(rt.state.menu.is_none());
    assert!(rt.state.pinned.is_empty());
}

#[test]
fn right_click_on_empty_space_offers_and_creates_a_folder() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir.clone(), vec![entry(&dir, "a.txt")]));

    right_click_at(&mut rt, 100.0, 200.0);

    let menu = rt.state.menu.as_ref().expect("an empty-space menu");
    assert!(menu.target.is_none());
    assert_eq!((menu.x, menu.y), (100.0, 200.0));
    assert!(rt.find("menu-open").is_none());
    assert!(rt.find("menu-new-folder").is_some());

    click(&mut rt, "menu-new-folder");
    assert!(rt.state.menu.is_none());
    assert!(matches!(
        rt.state.prompt.as_ref(),
        Some(Prompt::NewFolder(_))
    ));
}

#[test]
fn a_menu_at_the_window_edge_stays_inside() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir.clone(), vec![entry(&dir, "a.txt")]));

    right_click_at(&mut rt, 755.0, 515.0);

    let (rect, _) = rt.presented("context").expect("the drawn menu");
    assert!(rect[0] >= 8.0, "left {}", rect[0]);
    assert!(rect[1] >= 8.0, "top {}", rect[1]);
    assert!(rect[0] + rect[2] <= 760.0, "right {}", rect[0] + rect[2]);
    assert!(rect[1] + rect[3] <= 520.0, "bottom {}", rect[1] + rect[3]);
    assert!(rect[1] < 515.0, "the menu flips above the pointer");
}

#[test]
fn escape_closes_the_row_menu_and_frees_the_keys() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav_cached(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    ));

    right_click(&mut rt, "entry-a.txt");
    assert!(rt.state.menu.is_some());

    press(&mut rt, Key::Escape);
    assert!(rt.state.menu.is_none());

    press(&mut rt, Key::Down);
    assert_eq!(rt.state.selected.lead(), Some(dir.join("b.txt").as_path()));
}

#[test]
fn enter_opens_a_folder_and_backspace_returns() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![
            Entry {
                dir: true,
                ..entry(&dir, "sub")
            },
            entry(&dir, "a.txt"),
        ],
    );
    state.selected.select(dir.join("sub"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.dir, dir.join("sub"));
    assert!(rt.state.entries.is_empty());
    assert!(rt.state.loading);
    assert!(rt.state.selected.is_empty());

    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.dir, dir);
    assert!(rt.state.loading);
}

#[test]
fn typing_a_prefix_selects_the_next_matching_row_case_insensitively() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![
            entry(&dir, "beta.txt"),
            entry(&dir, "Alpha.txt"),
            entry(&dir, "apricot"),
            entry(&dir, "gamma"),
        ],
    );
    state
        .selected
        .replace(vec![dir.join("beta.txt"), dir.join("gamma")]);
    let mut rt = runtime(state);
    let selected = |rt: &Runtime<Fnav>| rt.state.selected.paths().to_vec();

    press(&mut rt, Key::Text("AL".into()));
    assert_eq!(selected(&rt), vec![dir.join("Alpha.txt")]);

    press(&mut rt, Key::Text("z".into()));
    assert_eq!(selected(&rt), vec![dir.join("Alpha.txt")]);
}

#[test]
fn extending_a_prefix_keeps_a_matching_row_selected() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![entry(&dir, "alpha"), entry(&dir, "albert")],
    ));

    press(&mut rt, Key::Text("a".into()));
    assert_eq!(rt.state.selected.lead(), Some(dir.join("alpha").as_path()));
    press(&mut rt, Key::Text("l".into()));
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("alpha").as_path()),
        "a continuing prefix keeps the current match instead of jumping to albert"
    );
}

#[test]
fn backspace_shortens_an_active_prefix_without_going_up() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![entry(&dir, "alpha"), entry(&dir, "apricot")],
    ));

    press(&mut rt, Key::Text("ap".into()));
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("apricot").as_path())
    );

    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.dir, dir);
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("apricot").as_path())
    );
    assert_eq!(rt.state.typeahead.as_ref().unwrap().prefix, "a");

    press(&mut rt, Key::Text("l".into()));
    assert_eq!(rt.state.selected.lead(), Some(dir.join("alpha").as_path()));
    assert_eq!(rt.state.typeahead.as_ref().unwrap().prefix, "al");

    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.dir, dir);
    assert!(rt.state.typeahead.is_none());
}

#[test]
fn a_stale_prefix_starts_a_fresh_query() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![
            entry(&dir, "alpha"),
            entry(&dir, "apricot"),
            entry(&dir, "banana"),
        ],
    ));

    press(&mut rt, Key::Text("ap".into()));
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("apricot").as_path())
    );

    rt.update(|s, _| {
        let typeahead = s.typeahead.as_mut().expect("an active prefix");
        typeahead.at = Instant::now() - Duration::from_secs(2);
    });
    rt.frame(0.0);

    press(&mut rt, Key::Text("a".into()));
    assert_eq!(rt.state.selected.lead(), Some(dir.join("alpha").as_path()));
    assert_eq!(rt.state.typeahead.as_ref().unwrap().prefix, "a");
}

#[test]
fn an_expired_prefix_does_not_swallow_backspace() {
    let dir = PathBuf::from("/corrodex/a");
    let parent = PathBuf::from("/corrodex");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![entry(&dir, "alpha"), entry(&dir, "apricot")],
    ));

    press(&mut rt, Key::Text("ap".into()));
    rt.update(|s, _| {
        let typeahead = s.typeahead.as_mut().expect("an active prefix");
        typeahead.at = Instant::now() - Duration::from_secs(2);
    });
    rt.frame(0.0);

    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.dir, parent);
    assert!(rt.state.typeahead.is_none());
}

#[test]
fn typeahead_wraps_and_matches_search_hits() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "other.txt")]);
    state.search.text = "a".into();
    state.hits = vec![entry(&dir, "alpha.txt"), entry(&dir, "apricot")];
    state.selected.select(dir.join("apricot"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Text("a".into()));
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("alpha.txt").as_path()),
        "a fresh query wraps from the last row to an earlier hit"
    );

    press(&mut rt, Key::Text("p".into()));
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("apricot").as_path()),
        "continuing flow selects among the hits"
    );
    assert_eq!(rt.state.search.text, "a");
}

#[test]
fn non_text_keys_actions_and_clicks_clear_the_type_ahead_prefix() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav_cached(
        dir.clone(),
        vec![
            entry(&dir, "alpha"),
            entry(&dir, "apricot"),
            entry(&dir, "banana"),
        ],
    ));

    press(&mut rt, Key::Text("a".into()));
    assert!(rt.state.typeahead.is_some());
    press(&mut rt, Key::Down);
    assert!(rt.state.typeahead.is_none());

    press(&mut rt, Key::Text("b".into()));
    assert!(rt.state.typeahead.is_some());
    press(&mut rt, Key::Command('a'));
    assert!(rt.state.typeahead.is_none());

    press(&mut rt, Key::Text("a".into()));
    assert!(rt.state.typeahead.is_some());
    click(&mut rt, "entry-banana");
    assert!(rt.state.typeahead.is_none());

    press(&mut rt, Key::Text("a".into()));
    right_click(&mut rt, "entry-alpha");
    assert!(rt.state.typeahead.is_none());
    press(&mut rt, Key::Escape);
}

#[test]
fn typing_in_the_focused_search_field_does_not_start_type_ahead() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "alpha"), entry(&dir, "beta")]);
    state.search.focused = true;
    let mut rt = runtime(state);

    press(&mut rt, Key::Text("be".into()));
    assert_eq!(rt.state.search.text, "be");
    assert!(rt.state.typeahead.is_none());
    assert!(rt.state.selected.is_empty());
}

#[test]
fn clicking_a_place_navigates_to_it() {
    let dir = PathBuf::from("/corrodex/a");
    let other = PathBuf::from("/corrodex/b");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.selected.select(dir.join("a.txt"));
    state.places = vec![
        ("Home".into(), dir.clone()),
        ("Other".into(), other.clone()),
    ];
    let mut rt = runtime(state);

    click(&mut rt, "place-Other");

    assert_eq!(rt.state.dir, other);
    assert!(rt.state.entries.is_empty());
    assert!(rt.state.selected.is_empty());
    assert!(rt.state.loading);
}

#[test]
fn places_only_include_dirs_that_exist() {
    let base = std::env::temp_dir().join(format!("corrodex-places-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("Downloads")).unwrap();

    let names: Vec<String> = places_in(&base).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["Home", "Downloads"]);

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn going_up_from_a_relative_folder_never_navigates_to_an_empty_path() {
    let mut rt = runtime(fnav(PathBuf::from("."), Vec::new()));

    press(&mut rt, Key::Backspace);

    assert_eq!(rt.state.dir, PathBuf::from("."));
    assert!(!rt.state.loading);
}

#[test]
fn a_relative_folder_argument_resolves_to_an_absolute_path() {
    let base = std::env::temp_dir().join(format!("corrodex-abs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();
    let real = std::fs::canonicalize(&base).unwrap();

    assert_eq!(absolute(base.join("sub").join("..")), real);

    // A path that can't be resolved is left as it was.
    let missing = base.join("nope");
    assert_eq!(absolute(missing.clone()), missing);

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn files_get_an_icon_by_extension() {
    assert_eq!(icons::file("main.rs").name, "code");
    assert_eq!(icons::file("photo.PNG").name, "image");
    assert_eq!(icons::file("song.mp3").name, "music");
    assert_eq!(icons::file("clip.mp4").name, "film");
    assert_eq!(icons::file("bundle.tar.gz").name, "archive");
    assert_eq!(icons::file("notes.md").name, "file-text");
    assert_eq!(icons::file("mystery.zzz").name, "file");
    assert_eq!(icons::file("README").name, "file");
}

#[test]
fn command_x_cuts_the_selected_item() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Command('x'));

    let clip = rt.state.clip.as_ref().expect("a clipboard");
    assert_eq!(clip.paths, vec![dir.join("a.txt")]);
    assert!(clip.cut);
}

#[test]
fn listing_keeps_a_listed_selection_and_ignores_stale_ones() {
    let dir = PathBuf::from("/corrodex/a");
    let kept = dir.join("a.txt");
    let mut s = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    s.selected.select(kept.clone());
    s.loading = true;

    let listing = Listing {
        dir: dir.clone(),
        entries: vec![entry(&dir, "a.txt"), entry(&dir, "c.txt")],
        error: Some("nope".into()),
        order: SortOrder::from_worker(Sort::default()),
    };
    assert!(apply_listing(&mut s, listing));
    assert_eq!(s.selected.lead(), Some(kept.as_path()));
    assert!(!s.loading);
    assert_eq!(s.error.as_deref(), Some("nope"));

    // A listing for another folder changes nothing.
    s.selected.select(kept.clone());
    s.loading = true;
    let stale = Listing {
        dir: PathBuf::from("/corrodex/b"),
        entries: vec![entry(&dir, "z.txt")],
        error: Some("stale".into()),
        order: SortOrder::from_worker(Sort::default()),
    };
    assert!(!apply_listing(&mut s, stale));
    assert_eq!(s.entries.len(), 2);
    assert_eq!(s.entries[0].name, "a.txt");
    assert_eq!(s.selected.lead(), Some(kept.as_path()));
    assert!(s.loading);
    assert_eq!(s.error.as_deref(), Some("nope"));
}

#[test]
fn a_selection_the_rows_lose_is_cleared_on_the_next_poll() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.selected.select(dir.join("gone.txt"));

    let rt = runtime(state);
    assert!(rt.state.selected.is_empty());
}

#[test]
fn a_selection_is_rechecked_when_the_rows_change_after_polling() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime(state);
    assert_eq!(rt.state.selected.lead(), Some(dir.join("a.txt").as_path()));

    rt.update(|s, _| {
        assert!(apply_listing(
            s,
            Listing {
                dir: dir.clone(),
                entries: vec![entry(&dir, "b.txt")],
                error: None,
                order: SortOrder::from_worker(Sort::default()),
            },
        ));
    });
    rt.frame(0.0);
    assert!(rt.state.selected.is_empty());
}

#[test]
fn recording_visits_keeps_them_in_canonical_frequency_order() {
    let dir = PathBuf::from("/corrodex/a");
    let mut history = History::default();

    history.record(&dir.join("a"), 10);
    history.record(&dir.join("b"), 20);
    history.record(&dir.join("b"), 30);

    let ranked: Vec<(PathBuf, u32)> = history
        .frequent()
        .into_iter()
        .map(|folder| (folder.path.clone(), folder.visits))
        .collect();
    assert_eq!(ranked, vec![(dir.join("b"), 2), (dir.join("a"), 1)]);
    assert_eq!(history.recent()[0].path, dir.join("b"));
}

#[test]
fn finished_cut_clears_the_clipboard() {
    let dir = PathBuf::from("/corrodex/a");
    let path = dir.join("a.txt");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.clip = Some(Clip {
        paths: vec![path.clone()],
        cut: true,
    });
    s.op_pending = true;

    let done = OpDone {
        cut: true,
        error: None,
        select: vec![path.clone()],
        conflicts: Vec::new(),
    };
    apply_op_done(&mut s, done);
    assert!(s.clip.is_none());
    assert!(!s.op_pending);
    assert_eq!(s.select_after, vec![path]);
}

#[test]
fn operation_error_keeps_the_clipboard_and_sets_the_error() {
    let dir = PathBuf::from("/corrodex/a");
    let path = dir.join("a.txt");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.clip = Some(Clip {
        paths: vec![path],
        cut: true,
    });
    s.op_pending = true;

    let done = OpDone {
        cut: true,
        error: Some("Can't paste".into()),
        select: Vec::new(),
        conflicts: Vec::new(),
    };
    apply_op_done(&mut s, done);
    assert!(s.clip.is_some());
    assert_eq!(s.error.as_deref(), Some("Can't paste"));
    assert!(s.select_after.is_empty());
    assert!(!s.op_pending);
}

#[test]
fn paste_conflicts_open_a_prompt_and_keep_the_clipboard() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.clip = Some(Clip {
        paths: vec![dir.join("a.txt")],
        cut: true,
    });
    s.op_pending = true;

    let done = OpDone {
        cut: true,
        error: None,
        select: Vec::new(),
        conflicts: vec![dir.join("a.txt"), dir.join("b.txt")],
    };
    apply_op_done(&mut s, done);

    let prompt = s.prompt.as_ref().expect("a conflict prompt");
    let Prompt::Conflict(targets) = prompt else {
        panic!("a conflict prompt")
    };
    assert_eq!(targets, &vec![dir.join("a.txt"), dir.join("b.txt")]);
    assert!(s.clip.is_some());
    assert!(s.error.is_none());
    assert!(!s.op_pending);
}

#[test]
fn select_after_lands_after_the_next_listing() {
    let dir = PathBuf::from("/corrodex/a");
    let old = dir.join("old.txt");
    let fresh = dir.join("fresh.txt");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "old.txt")]);
    s.selected.select(old.clone());

    let done = OpDone {
        cut: false,
        error: None,
        select: vec![fresh.clone()],
        conflicts: Vec::new(),
    };
    apply_op_done(&mut s, done);
    let listing = Listing {
        dir: dir.clone(),
        entries: vec![entry(&dir, "fresh.txt"), entry(&dir, "old.txt")],
        error: None,
        order: SortOrder::from_worker(Sort::default()),
    };
    assert!(apply_listing(&mut s, listing));
    assert_eq!(s.selected.lead(), Some(fresh.as_path()));

    // A select_after the listing lacks clears the selection, even if the old path survived.
    s.selected.select(old.clone());
    let done = OpDone {
        cut: false,
        error: None,
        select: vec![dir.join("vanished.txt")],
        conflicts: Vec::new(),
    };
    apply_op_done(&mut s, done);
    let listing = Listing {
        dir: dir.clone(),
        entries: vec![entry(&dir, "old.txt")],
        error: None,
        order: SortOrder::from_worker(Sort::default()),
    };
    assert!(apply_listing(&mut s, listing));
    assert!(s.selected.is_empty());
}

#[test]
fn invalid_rename_keeps_the_prompt_open() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.selected.select(dir.join("a.txt"));

    rename_selected(&mut s);
    let Prompt::Rename(edit) = s.prompt.as_mut().expect("a rename prompt") else {
        panic!("a rename prompt")
    };
    edit.text = "a/b".into();
    submit_prompt(&mut s);

    let prompt = s.prompt.as_ref().expect("the prompt stays open");
    let Prompt::Rename(edit) = prompt else {
        panic!("the prompt stays open")
    };
    assert_eq!(edit.text, "a/b");
    assert!(s.error.is_some());
    assert!(!s.op_pending);
}

#[test]
fn invalid_link_name_keeps_the_prompt_open() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    create_link(&mut s, &dir.join("a.txt"), LinkKind::Hard);
    let Prompt::Link { edit, .. } = s.prompt.as_mut().expect("a link prompt") else {
        panic!("a link prompt")
    };
    edit.text = "a/b".into();
    edit.anchor = 1;
    edit.focus = 3;
    submit_prompt(&mut s);

    let prompt = s.prompt.as_ref().expect("the prompt stays open");
    let Prompt::Link { kind, source, edit } = prompt else {
        panic!("the prompt stays open")
    };
    assert_eq!(*kind, LinkKind::Hard);
    assert_eq!(source, &dir.join("a.txt"));
    assert_eq!(edit.text, "a/b");
    assert_eq!((edit.anchor, edit.focus), (1, 3));
    assert_eq!(
        s.error.as_deref(),
        Some("Names can't be empty or contain / or \\")
    );
    assert!(!s.op_pending);
}

#[test]
fn valid_link_prompt_starts_the_link_operation() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    create_link(&mut s, &dir.join("a.txt"), LinkKind::Symbolic);
    let Prompt::Link { edit, .. } = s.prompt.as_mut().expect("a link prompt") else {
        panic!("a link prompt")
    };
    edit.text = "a-link".into();
    submit_prompt(&mut s);

    assert!(s.prompt.is_none());
    assert!(s.error.is_none());
    assert!(s.op_pending, "the link operation starts");
}

#[test]
fn delete_prompt_targets_the_selected_path() {
    let dir = PathBuf::from("/corrodex/a");
    let target = dir.join("a.txt");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);

    select_path(&mut s, &target);
    delete_selected(&mut s);

    let prompt = s.prompt.as_ref().expect("a delete prompt");
    let Prompt::Delete(targets) = prompt else {
        panic!("a delete prompt")
    };
    assert_eq!(targets, &vec![target]);
}

#[test]
fn copy_and_cut_set_a_single_item_clipboard() {
    let dir = PathBuf::from("/corrodex/a");
    let target = dir.join("a.txt");
    let mut s = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    select_path(&mut s, &target);

    copy_selected(&mut s, false);
    copy_selected(&mut s, false);
    let clip = s.clip.as_ref().expect("a clipboard");
    assert_eq!(clip.paths, vec![target.clone()]);
    assert!(!clip.cut);

    copy_selected(&mut s, true);
    let clip = s.clip.as_ref().expect("a clipboard");
    assert_eq!(clip.paths, vec![target.clone()]);
    assert!(clip.cut);
}

#[test]
fn a_search_clears_a_selection_it_hides() {
    let dir = PathBuf::from("/corrodex/a");
    let entries = || vec![entry(&dir, "alpha.txt"), entry(&dir, "beta.txt")];

    // The selected entry is still among the hits: the selection stays.
    let mut state = fnav(dir.clone(), entries());
    state.selected.select(dir.join("beta.txt"));
    state.search.text = "be".into();
    state.hits = vec![entry(&dir, "beta.txt")];
    let rt = runtime(state);
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("beta.txt").as_path())
    );

    // The query no longer matches it: the selection is dropped.
    let mut state = fnav(dir.clone(), entries());
    state.selected.select(dir.join("alpha.txt"));
    state.search.text = "be".into();
    state.hits = vec![entry(&dir, "beta.txt")];
    let rt = runtime(state);
    assert!(rt.state.selected.is_empty());
}

#[test]
fn a_landed_find_becomes_the_rows_while_the_query_is_set() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.search.text = "b".into();
    assert!(s.rows().is_empty());

    assert!(land_find(&mut s, vec![entry(&dir, "sub/b.txt")]));
    assert_eq!(s.rows().len(), 1);
    assert_eq!(s.rows()[0].path, dir.join("sub/b.txt"));

    // Clearing the query brings the folder's own listing back.
    s.search.clear();
    assert_eq!(s.rows()[0].name, "a.txt");
}

#[test]
fn an_empty_query_stops_the_finder_and_drops_its_hits() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    s.hits = vec![entry(&dir, "b.txt")];

    request_find(&mut s);

    assert!(s.hits.is_empty());
    assert!(!s.find.is_pending());
}

#[test]
fn escape_clears_the_search() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir, Vec::new());
    state.search.text = "alp".into();
    let mut rt = runtime(state);

    press(&mut rt, Key::Escape);

    assert!(rt.state.search.text.is_empty());
}

#[test]
fn cmd_f_focuses_the_search_field() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    press(&mut rt, Key::Command('f'));

    assert!(rt.state.search.focused);
}

#[test]
fn typing_in_the_search_field_finds_and_escape_clears() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "alpha.txt"), entry(&dir, "beta.txt")],
    );
    state.search.focused = true;
    let mut rt = runtime(state);

    press(&mut rt, Key::Text("be".into()));

    assert_eq!(rt.state.search.text, "be");
    // While the field has text, the list shows the finder's hits, not the folder's entries.
    assert!(rt.state.rows().is_empty());

    // A landed hit renders under its path key, since names repeat across folders.
    rt.update(|s, _| {
        s.find.cancel();
        s.hits = vec![entry(&dir, "beta.txt")];
    });
    rt.frame(0.0);
    let key = format!("entry-{}", dir.join("beta.txt").display());
    assert!(rt.find(&key).is_some());
    assert!(rt.find("entry-alpha.txt").is_none());

    press(&mut rt, Key::Escape);
    assert!(rt.state.search.text.is_empty());
    assert!(!rt.state.search.focused);
    assert!(rt.find("entry-alpha.txt").is_some());
}

#[test]
fn focusing_the_address_prefills_the_current_folder() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    s.address.text = "stale".into();

    focus_address(&mut s);

    assert!(s.address.focused);
    assert_eq!(s.address.text, dir.display().to_string());
    assert_eq!(
        (s.address.anchor, s.address.focus),
        (0, s.address.text.len())
    );
}

#[test]
fn typed_addresses_expand_tilde_and_resolve_against_the_current_folder() {
    let base = PathBuf::from("/corrodex/a");
    let home = PathBuf::from("/home/me");

    assert_eq!(resolve_path("~", &base, &home), home);
    assert_eq!(
        resolve_path(" ~/Downloads ", &base, &home),
        home.join("Downloads")
    );
    assert_eq!(resolve_path("sub/dir", &base, &home), base.join("sub/dir"));
    assert_eq!(resolve_path("/etc", &base, &home), PathBuf::from("/etc"));
    // Only a bare ~ or a ~/ prefix expands; ~user is an ordinary relative name.
    assert_eq!(resolve_path("~user/x", &base, &home), base.join("~user/x"));
}

#[test]
fn submitting_the_address_navigates_or_reports_the_error() {
    let base = std::env::temp_dir().join(format!("corrodex-address-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();

    let mut s = fnav(base.clone(), Vec::new());
    s.address.text = "sub".into();
    s.address.focused = true;
    submit_address(&mut s);
    assert_eq!(s.dir, std::fs::canonicalize(base.join("sub")).unwrap());
    assert!(!s.address.focused);

    let mut s = fnav(base.clone(), Vec::new());
    s.address.text = "nope".into();
    submit_address(&mut s);
    assert_eq!(s.dir, base);
    assert!(s.error.is_some());

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn address_enter_navigates_and_escape_cancels() {
    let base = std::env::temp_dir().join(format!("corrodex-address-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();
    let mut rt = runtime(fnav(base.clone(), Vec::new()));

    press(&mut rt, Key::Command('l'));
    assert!(rt.state.address.focused);
    assert_eq!(rt.state.address.text, base.display().to_string());

    rt.update(|s, _| s.address.text = "sub".into());
    press(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("sub")).unwrap()
    );
    assert!(!rt.state.address.focused);
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());

    press(&mut rt, Key::Command('l'));
    rt.update(|s, _| s.address.text = "nope".into());
    press(&mut rt, Key::Escape);
    assert!(!rt.state.address.focused);
    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("sub")).unwrap()
    );
    // Escape puts the folder back in the field.
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn typing_in_a_focused_address_field_shows_matching_suggestions() {
    let base = address_fixture("complete-typing");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    assert!(rt.state.address.focused);

    press(&mut rt, Key::Text("al".into()));
    assert_eq!(rt.state.address.text, "al");
    land_address_completion(&mut rt);

    assert!(rt.find("address-suggestions").is_some());
    let (field, _) = rt.presented("address-field").expect("address field");
    let (panel, _) = rt.presented("address-suggestions").expect("suggestions");
    assert!((panel[2] - field[2]).abs() <= 0.5, "{panel:?} vs {field:?}");
    assert!(panel[1] >= field[1] + field[3], "{panel:?} vs {field:?}");
    let alpha = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("address-suggestion-alpha"))
        .expect("alpha suggestion");
    assert_eq!(alpha.label.as_deref(), Some("alpha"));
    assert_eq!(alpha.role, "option");
    assert!(rt.find("address-suggestion-alpine").is_some());
    assert!(rt.find("address-suggestion-alpha.txt").is_some());
    let menu = rt.state.address_menu.as_ref().expect("address menu");
    let names: Vec<&str> = menu.candidates.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["alpha", "alpine", "alpha.txt"]);
    assert!(menu.candidates[0].dir);
    assert!(menu.candidates[1].dir);
    assert!(!menu.candidates[2].dir);
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn address_arrows_select_suggestions_and_tab_accepts_a_folder() {
    let base = address_fixture("complete-keys");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    let selected = |rt: &Runtime<Fnav>| rt.state.address_menu.as_ref().map(|menu| menu.selected);
    assert_eq!(selected(&rt), Some(0));

    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(1));
    press(&mut rt, Key::Up);
    assert_eq!(selected(&rt), Some(0));
    press(&mut rt, Key::Up);
    assert_eq!(selected(&rt), Some(2));
    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(0));
    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(1));
    press(&mut rt, Key::Tab);

    assert_eq!(rt.state.address.text, "alpine/");
    assert!(rt.state.address.focused);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("address") && e.focused)
    );
    assert_eq!(
        (rt.state.address.anchor, rt.state.address.focus),
        (rt.state.address.text.len(), rt.state.address.text.len())
    );
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn clicking_an_address_suggestion_accepts_it_and_keeps_focus() {
    let base = address_fixture("complete-click");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);

    click(&mut rt, "address-suggestion-alpine");

    assert_eq!(rt.state.address.text, "alpine/");
    assert!(rt.state.address.focused);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("address") && e.focused)
    );
    assert_eq!(
        (rt.state.address.anchor, rt.state.address.focus),
        (rt.state.address.text.len(), rt.state.address.text.len())
    );
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn enter_on_a_half_typed_address_opens_the_selected_folder() {
    let base = address_fixture("complete-enter");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);

    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);

    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("alpine")).unwrap()
    );
    assert!(!rt.state.address.focused);
    assert!(rt.state.address_menu.is_none());
    assert!(rt.state.error.is_none());
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn enter_on_a_selected_file_reports_not_a_folder() {
    let base = address_fixture("complete-file");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("alpha.".into()));
    land_address_completion(&mut rt);
    assert!(
        rt.state
            .address_menu
            .as_ref()
            .is_some_and(|menu| !menu.candidates[0].dir)
    );

    press(&mut rt, Key::Enter);

    assert_eq!(rt.state.dir, base);
    let error = rt.state.error.as_deref().expect("the error");
    assert!(error.contains("not a folder"), "{error}");
    assert!(
        error.contains(&base.join("alpha.txt").display().to_string()),
        "{error}"
    );
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn entering_an_exact_folder_path_still_navigates() {
    let base = address_fixture("complete-exact");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("beta".into()));
    land_address_completion(&mut rt);
    assert!(rt.state.address_menu.is_some());

    press(&mut rt, Key::Enter);

    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("beta")).unwrap()
    );
    assert!(!rt.state.address.focused);
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn escape_restores_the_folder_path_and_clears_address_suggestions() {
    let base = address_fixture("complete-escape");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestions").is_some());

    press(&mut rt, Key::Escape);

    assert!(!rt.state.address.focused);
    assert_eq!(rt.state.address.text, base.display().to_string());
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn unfocusing_the_address_field_clears_suggestions() {
    let base = address_fixture("complete-unfocused");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestions").is_some());

    rt.update(|s, _| s.address.focused = false);
    rt.frame(0.0);

    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn changing_or_whitespace_address_input_leaves_no_stale_suggestions() {
    let base = address_fixture("complete-stale");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestion-alpha").is_some());

    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("be".into()));
    assert!(
        !rt.state
            .address_menu
            .as_ref()
            .is_some_and(|menu| menu.candidates.iter().any(|c| c.name == "alpha"))
    );
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestion-beta").is_some());
    assert!(rt.find("address-suggestion-alpha").is_none());

    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("   ".into()));
    land_address_completion(&mut rt);
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn ctrl_shift_c_copies_the_folder_path_without_a_selection() {
    let clipboard = rune::clipboard::memory();
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir.clone(), Vec::new()));
    rt.use_clipboard(&clipboard);

    rt.key(KeyEvent {
        key: Key::Command('c'),
        mods: Mods {
            shift: true,
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    });
    rt.frame(0.0);

    assert_eq!(
        clipboard.text().unwrap().as_str(),
        dir.display().to_string()
    );
}

#[test]
fn back_and_forward_walk_the_visited_folders() {
    let a = PathBuf::from("/corrodex/a");
    let b = PathBuf::from("/corrodex/b");
    let c = PathBuf::from("/corrodex/c");
    let mut s = fnav(a.clone(), Vec::new());

    navigate(&mut s, b.clone());
    navigate(&mut s, c.clone());
    assert_eq!(s.dir, c);

    back(&mut s);
    assert_eq!(s.dir, b);
    back(&mut s);
    assert_eq!(s.dir, a);

    forward(&mut s);
    assert_eq!(s.dir, b);

    navigate(&mut s, c.clone());
    forward(&mut s);
    assert_eq!(s.dir, c);

    assert_eq!(s.history.get(&b).map(|folder| folder.visits), Some(3));
    assert_eq!(s.history.get(&c).map(|folder| folder.visits), Some(2));
}

#[test]
fn pinning_toggles_the_selected_folder_only() {
    let dir = PathBuf::from("/corrodex/a");
    let sub = dir.join("sub");
    let mut s = fnav(
        dir.clone(),
        vec![
            Entry {
                dir: true,
                ..entry(&dir, "sub")
            },
            entry(&dir, "a.txt"),
        ],
    );

    select_path(&mut s, &sub);
    pin_selected(&mut s);
    assert_eq!(s.pinned, vec![sub.clone()]);
    pin_selected(&mut s);
    assert!(s.pinned.is_empty());

    select_path(&mut s, &dir.join("a.txt"));
    pin_selected(&mut s);
    assert!(s.pinned.is_empty());
}

#[test]
fn the_folder_menu_pins_and_unpins_the_folder() {
    let dir = PathBuf::from("/corrodex/a");
    let sub = dir.join("sub");
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![Entry {
            dir: true,
            ..entry(&dir, "sub")
        }],
    ));
    let pin_label = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("menu-pin"))
            .and_then(|e| e.label)
    };

    right_click(&mut rt, "entry-sub");
    assert_eq!(pin_label(&rt).as_deref(), Some("Pin to sidebar"));
    assert!(!a11y_disabled(&rt, "menu-pin"));
    click(&mut rt, "menu-pin");
    assert_eq!(rt.state.pinned, vec![sub.clone()]);

    right_click(&mut rt, "entry-sub");
    assert_eq!(pin_label(&rt).as_deref(), Some("Unpin from sidebar"));
    click(&mut rt, "menu-pin");
    assert!(rt.state.pinned.is_empty());
}

#[test]
fn the_file_menu_shows_pin_disabled_and_keeps_the_menu_open() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav_cached(dir.clone(), vec![entry(&dir, "a.txt")]));

    right_click(&mut rt, "entry-a.txt");
    let pin = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("menu-pin"))
        .expect("the pin item");
    assert_eq!(pin.label.as_deref(), Some("Pin to sidebar"));
    assert!(a11y_disabled(&rt, "menu-pin"));

    click(&mut rt, "menu-pin");
    assert!(rt.state.pinned.is_empty());
    assert!(
        rt.state.menu.is_some(),
        "a disabled item keeps the menu open"
    );
}

#[test]
fn rows_offer_their_name_or_path_as_a_tooltip() {
    let dir = PathBuf::from("/corrodex/a");
    let long = "a-very-long-file-name-that-cannot-fit-in-the-name-column-of-the-list.txt";
    let rt = runtime(fnav(
        dir.clone(),
        vec![entry(&dir, long), entry(&dir, "a.txt")],
    ));
    let elements = rt.elements();
    let row_help = |name: &str| {
        elements
            .iter()
            .find(|e| e.role == "button" && e.label.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("row {name}"))
            .help
            .clone()
    };
    assert_eq!(row_help(long).as_deref(), Some(long));
    assert_eq!(row_help("a.txt").as_deref(), Some("a.txt"));

    // A search hit's tooltip carries the path, since its name can repeat across folders.
    let mut state = fnav(dir.clone(), Vec::new());
    state.search.text = "long".into();
    state.hits = vec![entry(&dir, long)];
    let rt = runtime(state);
    let help = rt
        .elements()
        .into_iter()
        .find(|e| e.role == "button" && e.label.as_deref() == Some(long))
        .expect("the search hit row")
        .help;
    let expected = dir.join(long).display().to_string();
    assert_eq!(help.as_deref(), Some(expected.as_str()));
}

#[test]
fn toolbar_and_status_tooltips_show_the_configured_shortcut() {
    let dir = PathBuf::from("/corrodex/a");
    let rt = runtime_at(populated(&dir), (900.0, 600.0));
    let helps: Vec<String> = rt.elements().into_iter().filter_map(|e| e.help).collect();
    for (label, action) in [
        ("Back", Action::Back),
        ("Forward", Action::Forward),
        ("Up", Action::Parent),
        ("New folder", Action::NewFolder),
        ("Show hidden", Action::ToggleHidden),
        ("Refresh", Action::Refresh),
        ("Settings", Action::Settings),
        ("Copy path", Action::CopyPath),
        ("Rename", Action::Rename),
        ("Copy", Action::Copy),
        ("Cut", Action::Cut),
        ("Delete", Action::Delete),
    ] {
        let shortcut = rt.state.keymap.label(action);
        assert!(!shortcut.is_empty(), "{action:?} should have a shortcut");
        let expected = format!("{label}  {shortcut}");
        assert!(
            helps.contains(&expected),
            "missing {expected:?} in {helps:?}"
        );
    }
}

#[test]
fn menu_items_show_the_configured_shortcut() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.keymap.set(
        Action::NewFolder,
        vec![rune::Chord::parse("mod+shift+m").unwrap()],
    );
    let expected = state.keymap.label(Action::NewFolder);
    let mut rt = runtime(state);
    right_click_at(&mut rt, 400.0, 400.0);
    assert!(rt.find("menu-new-folder").is_some());
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts.contains(&expected),
        "missing {expected:?} in {texts:?}"
    );
}

#[test]
fn modified_times_are_relative_and_short() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let at = |secs| Some(now - Duration::from_secs(secs));

    assert_eq!(relative_time(None, now), "");
    assert_eq!(relative_time(at(5), now), "now");
    assert_eq!(relative_time(at(180), now), "3m");
    assert_eq!(relative_time(at(7_200), now), "2h");
    assert_eq!(relative_time(at(5 * 86_400), now), "5d");
    assert_eq!(relative_time(at(60 * 86_400), now), "2mo");
}

#[test]
fn an_empty_search_result_names_the_query_and_escape() {
    let mut s = fnav(PathBuf::from("/corrodex/a"), Vec::new());
    assert_eq!(empty_message(&s), "This folder is empty");

    s.search.text = "zzz".into();
    assert_eq!(empty_message(&s), "No matches for “zzz”. Esc to clear.");
}

#[test]
fn the_delete_copy_names_what_goes_and_how_much() {
    let dir = PathBuf::from("/corrodex/a");
    let sub = dir.join("sub");
    let mut s = fnav(
        dir.clone(),
        vec![
            Entry {
                dir: true,
                ..entry(&dir, "sub")
            },
            entry(&dir, "a.txt"),
        ],
    );
    s.sizes.insert(
        sub.clone(),
        SizeState {
            items: 14,
            bytes: 0,
            failed: false,
        },
    );
    select_path(&mut s, &sub);
    delete_selected(&mut s);
    let prompt = s.prompt.as_ref().expect("a delete prompt");
    let Prompt::Delete(targets) = prompt else {
        panic!("a delete prompt")
    };
    assert_eq!(
        delete_body(&s, targets),
        "This permanently removes the folder and its 14 items. It can't be undone."
    );
    s.prompt = None;

    select_path(&mut s, &dir.join("a.txt"));
    delete_selected(&mut s);
    let prompt = s.prompt.as_ref().expect("a file delete prompt");
    let Prompt::Delete(targets) = prompt else {
        panic!("a file delete prompt")
    };
    assert_eq!(
        delete_body(&s, targets),
        "This permanently removes the file. It can't be undone."
    );
}

#[test]
fn folder_sizes_format_like_the_mockup() {
    assert_eq!(items_size(1, 5), "1 item · 5 B");
    assert_eq!(items_size(14, 217_088), "14 items · 212 KB");

    assert_eq!(size_label(None, false), "");
    assert_eq!(size_label(None, true), "…");

    let failed = SizeState {
        items: 0,
        bytes: 0,
        failed: true,
    };
    assert_eq!(size_label(Some(&failed), false), "–");

    let known = SizeState {
        items: 2,
        bytes: 2048,
        failed: false,
    };
    assert_eq!(size_label(Some(&known), true), "2 items · 2 KB");
}

#[test]
fn a_landed_size_is_reused_until_refresh_clears_it() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    assert!(needs_size(&s, &dir));

    s.sizes.insert(
        dir.clone(),
        SizeState {
            items: 1,
            bytes: 1,
            failed: false,
        },
    );
    assert!(!needs_size(&s, &dir));

    refresh(&mut s);
    assert!(needs_size(&s, &dir));
}

#[test]
fn visible_folders_queue_once_and_fresh_ones_do_not() {
    let a = PathBuf::from("/corrodex/a");
    let b = PathBuf::from("/corrodex/b");
    let mut s = fnav(PathBuf::from("/corrodex"), Vec::new());

    assert!(ensure_sizes(&mut s, vec![a.clone(), b.clone()]));
    assert!(!ensure_sizes(&mut s, vec![a.clone(), b.clone()]));
    assert_eq!(s.size_queue.len(), 2);

    s.sizes.insert(
        a.clone(),
        SizeState {
            items: 1,
            bytes: 1,
            failed: false,
        },
    );
    assert!(!ensure_sizes(&mut s, vec![a]));
    assert_eq!(s.size_queue.len(), 2);
}

#[test]
fn a_landed_count_replaces_the_entry_and_bumps_the_revision() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());

    let stats = |items, bytes| DirStats {
        path: dir.clone(),
        items,
        bytes,
        error: None,
    };
    land_size(&mut s, stats(3, 10));
    assert_eq!(s.sizes[&dir].items, 3);
    assert_eq!(s.revision, 1);

    land_size(&mut s, stats(4, 20));
    assert_eq!(s.sizes[&dir].items, 4);
    assert_eq!(s.revision, 2);
}

#[test]
fn refresh_clears_sizes_but_navigation_keeps_them() {
    let a = PathBuf::from("/corrodex/a");
    let b = PathBuf::from("/corrodex/b");
    let mut s = fnav(a.clone(), Vec::new());
    s.sizes.insert(
        a.clone(),
        SizeState {
            items: 2,
            bytes: 2,
            failed: false,
        },
    );

    navigate(&mut s, b);
    assert!(s.sizes.contains_key(&a));
    assert!(s.size_queue.is_empty());

    refresh(&mut s);
    assert!(s.sizes.is_empty());
}

#[test]
fn only_folders_in_view_are_asked_for() {
    let dir = PathBuf::from("/corrodex/a");
    let entries = (0..200)
        .map(|i| Entry {
            dir: true,
            ..entry(&dir, &format!("folder-{i:03}"))
        })
        .collect();
    let mut rt = runtime(fnav(dir.clone(), entries));
    // The visible range is reported after the first layout, so it lands on the next frame.
    rt.frame(0.0);

    assert!(!rt.state.size_queue.is_empty());
    assert!(rt.state.size_queue.len() < 200);
    assert_eq!(rt.state.size_queue.front(), Some(&dir.join("folder-000")));
}

#[test]
fn size_sort_queues_every_folder_not_only_the_visible_ones() {
    let dir = PathBuf::from("/corrodex/a");
    let entries = (0..200)
        .map(|i| Entry {
            dir: true,
            ..entry(&dir, &format!("folder-{i:03}"))
        })
        .collect();
    let mut state = fnav(dir.clone(), entries);
    sort_by(&mut state, SortKey::Size);

    let active = state
        .stats
        .iter()
        .filter(|slot| slot.path.is_some())
        .count();
    assert_eq!(state.size_queue.len() + active, 200);
}

#[test]
fn a_known_size_is_drawn_on_its_row() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![Entry {
            dir: true,
            ..entry(&dir, "sub")
        }],
    );
    state.sizes.insert(
        dir.join("sub"),
        SizeState {
            items: 1,
            bytes: 5,
            failed: false,
        },
    );
    let rt = runtime(state);

    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(texts.iter().any(|text| text == "1 item · 5 B"), "{texts:?}");
}

#[test]
fn the_settings_file_round_trips_the_session_state() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.show_hidden = true;
    state.sort = Sort {
        key: SortKey::Size,
        dir: SortDir::Desc,
        folders_first: false,
    };
    state.pinned = vec![dir.clone()];
    state.history = History {
        folders: vec![
            FolderHistory {
                path: dir.clone(),
                visits: 7,
                last_visit: 500,
                events: vec![100, 500],
            },
            FolderHistory {
                path: dir.join("sub"),
                visits: 2,
                last_visit: 200,
                events: vec![200],
            },
        ],
    };
    state.sidebar_prefers_full = false;
    state.single_click = true;
    state.ui_percent = 130;
    state.restore_session = false;
    state.window = Some(Window {
        x: 10,
        y: 20,
        width: 900,
        height: 600,
    });
    state
        .keymap
        .set(Action::Copy, vec![Chord::parse("mod+k").unwrap()]);

    let (read, warnings) = Settings::parse(&persist_state(&state).render());
    assert!(warnings.is_empty(), "{warnings:?}");

    let mut fresh = fnav(PathBuf::new(), Vec::new());
    let warnings = apply_settings(&mut fresh, &read);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(fresh.show_hidden);
    assert_eq!(fresh.sort.key, SortKey::Size);
    assert_eq!(fresh.sort.dir, SortDir::Desc);
    assert!(!fresh.sort.folders_first);
    assert_eq!(fresh.pinned, vec![dir.clone()]);
    assert_eq!(fresh.history, state.history);
    assert!(!fresh.sidebar_prefers_full);
    assert!(fresh.single_click);
    assert_eq!(fresh.ui_percent, 130);
    assert!(!fresh.restore_session);
    assert_eq!(fresh.window, state.window);
    assert_eq!(
        fresh.keymap.chords(Action::Copy),
        [Chord::parse("mod+k").unwrap()]
    );
}

#[test]
fn applied_settings_compare_clean_until_something_changes() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.ui_percent = 100;
    state.restore_session = true;
    state.history = History {
        folders: vec![FolderHistory {
            path: dir.join("b"),
            visits: 3,
            last_visit: 20,
            events: vec![20],
        }],
    };
    let saved = persist_state(&state);
    apply_settings(&mut state, &saved);
    assert!(!settings_dirty(&state));

    state.show_hidden = !state.show_hidden;
    assert!(settings_dirty(&state));
    state.show_hidden = !state.show_hidden;
    assert!(!settings_dirty(&state));

    state
        .keymap
        .set(Action::Copy, vec![Chord::parse("mod+k").unwrap()]);
    assert!(settings_dirty(&state));
}

#[test]
fn a_rebound_key_runs_its_action_and_the_old_one_stops() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));
    rt.state
        .keymap
        .set(Action::ToggleHidden, vec![Chord::parse("mod+t").unwrap()]);

    press(&mut rt, Key::Command('t'));
    assert!(rt.state.show_hidden);

    // The chord it replaced no longer does anything.
    press(&mut rt, Key::Command('h'));
    assert!(rt.state.show_hidden);
}

#[test]
fn capturing_a_chord_rebinds_the_action() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));
    open_settings(&mut rt.state);
    begin_capture(&mut rt.state, Action::Copy);

    press(&mut rt, Key::Command('k'));

    assert_eq!(
        rt.state.keymap.chords(Action::Copy),
        [Chord::parse("mod+k").unwrap()]
    );
    assert!(rt.state.settings.as_ref().unwrap().capture.is_none());
}

#[test]
fn escape_backs_out_of_capture_then_closes_the_dialog() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));
    open_settings(&mut rt.state);
    begin_capture(&mut rt.state, Action::Copy);

    press(&mut rt, Key::Escape);
    assert!(rt.state.settings.as_ref().unwrap().capture.is_none());

    press(&mut rt, Key::Escape);
    assert!(rt.state.settings.is_none());
}

#[test]
fn a_modifier_alone_is_not_a_shortcut() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));
    open_settings(&mut rt.state);
    begin_capture(&mut rt.state, Action::Copy);

    rt.key(KeyEvent {
        key: Key::Modifier {
            modifier: rune::Modifier::ShiftLeft,
            pressed: true,
        },
        mods: Mods {
            shift: true,
            ..Default::default()
        },
    });
    rt.frame(0.0);

    let view = rt.state.settings.as_ref().unwrap();
    assert_eq!(view.capture, Some(Action::Copy));
    assert!(
        view.capture_error
            .as_deref()
            .unwrap()
            .contains("modifier alone")
    );
}

#[test]
fn a_single_click_opens_when_asked_and_double_is_the_default() {
    let dir = PathBuf::from("/corrodex/a");
    let folder = Entry {
        dir: true,
        ..entry(&dir, "sub")
    };

    // The default: one click selects, it does not enter.
    let mut rt = runtime(fnav(
        dir.clone(),
        vec![Entry {
            dir: true,
            ..entry(&dir, "sub")
        }],
    ));
    click(&mut rt, "entry-sub");
    assert_eq!(rt.state.dir, dir);

    // With the preference on, one click opens the row.
    let mut rt = runtime(fnav(dir.clone(), vec![folder]));
    rt.state.single_click = true;
    click(&mut rt, "entry-sub");
    assert_eq!(rt.state.dir, dir.join("sub"));
}

#[test]
fn a_reset_restores_the_defaults_but_keeps_pins_and_recents() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), Vec::new());
    state.pinned = vec![dir.clone()];
    state.history = History {
        folders: vec![FolderHistory {
            path: dir.clone(),
            visits: 3,
            last_visit: 50,
            events: vec![50],
        }],
    };
    state.show_hidden = true;
    state.sort = Sort {
        key: SortKey::Size,
        dir: SortDir::Desc,
        folders_first: false,
    };
    state.single_click = true;
    state.ui_percent = 150;
    state.restore_session = false;
    state.sidebar_prefers_full = false;
    state
        .keymap
        .set(Action::Copy, vec![Chord::parse("mod+k").unwrap()]);

    reset_all(&mut state);

    assert!(!state.show_hidden);
    assert_eq!(state.sort, Sort::default());
    assert!(!state.single_click);
    assert_eq!(state.ui_percent, 100);
    assert!(state.restore_session);
    assert!(state.sidebar_prefers_full);
    assert!(!state.keymap.is_modified(Action::Copy));
    assert_eq!(state.pinned, vec![dir.clone()]);
    assert_eq!(state.history.get(&dir).map(|folder| folder.visits), Some(3));
}

#[test]
fn the_ui_scale_steps_and_clamps() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir, Vec::new());
    state.ui_percent = 100;

    scale_by(&mut state, 10);
    assert_eq!(state.ui_percent, 110);
    state.ui_percent = 195;
    scale_by(&mut state, 10);
    assert_eq!(state.ui_percent, 200);
    state.ui_percent = 85;
    scale_by(&mut state, -10);
    assert_eq!(state.ui_percent, 80);

    reset_scale(&mut state);
    assert_eq!(state.ui_percent, 100);
}

#[test]
fn a_wide_window_shows_the_full_sidebar() {
    let dir = PathBuf::from("/corrodex/a");
    let rt = runtime_at(fnav(dir, Vec::new()), (1120.0, 760.0));

    let panel = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("sidebar"))
        .expect("the sidebar");
    assert_eq!(panel.rect[2], 216.0);
    assert!(rt.find("sidebar-separator").is_some());

    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(texts.iter().any(|text| text == "PLACES"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "Recent"), "{texts:?}");
}

#[test]
fn a_narrow_window_folds_the_sidebar_into_an_icon_rail() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), Vec::new());
    state.places = vec![("Home".to_owned(), dir.clone())];
    state.pinned = vec![dir.clone()];
    let rt = runtime_at(state, (520.0, 400.0));

    let panel = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("sidebar"))
        .expect("the rail");
    assert_eq!(panel.rect[2], 48.0);

    let home = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("place-Home"))
        .expect("the home row");
    assert_eq!(home.label.as_deref(), Some("Home"));
    let pin = format!("pin-{}", dir.display());
    assert!(rt.find(&pin).is_some());

    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    for hidden in ["Home", "PLACES", "PINNED", "Recent", "Frequent"] {
        assert!(
            !texts.iter().any(|text| text == hidden),
            "{hidden}: {texts:?}"
        );
    }
}

#[test]
fn alt_b_folds_the_sidebar_to_the_rail_and_never_hides_it() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime_at(fnav(dir, Vec::new()), (1120.0, 760.0));
    let width = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("sidebar"))
            .expect("the sidebar")
            .rect[2]
    };
    assert_eq!(width(&rt), 216.0);

    press_alt(&mut rt, 'b');
    rt.settle_all();
    rt.frame(0.0);

    assert!(!rt.state.sidebar_prefers_full);
    assert_eq!(width(&rt), 48.0);
    assert!(rt.find("sidebar-separator").is_some());

    press_alt(&mut rt, 'b');
    rt.settle_all();
    rt.frame(0.0);

    assert!(rt.state.sidebar_prefers_full);
    assert_eq!(width(&rt), 216.0);
}

#[test]
fn the_minimum_window_keeps_every_surface_inside() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime_at(populated(&dir), (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    assert!(rt.find("header-name").is_some());
    assert!(rt.find("header-modified").is_none());
    assert!(rt.find("header-size").is_none());
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(!texts.iter().any(|text| text == "2h"), "{texts:?}");
    assert!(!texts.iter().any(|text| text == "2.0 KB"), "{texts:?}");

    assert!(rt.find("search").is_some());
    assert!(
        rt.presented("address-field")
            .is_some_and(|(rect, _)| rect[2] > 100.0),
        "the address field keeps real width"
    );
    assert!(rt.find("toolbar-actions").is_none());

    assert!(rt.find("status-sort").is_none());
    assert!(rt.find("status-actions").is_none());

    assert_inside(&rt, 520.0, 400.0);
}

#[test]
fn a_wide_window_shows_every_column_and_action() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime_at(populated(&dir), (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    assert!(rt.find("header-name").is_some());
    assert!(rt.find("header-modified").is_some());
    assert!(rt.find("header-size").is_some());
    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(texts.iter().any(|text| text == "2h"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "2.0 KB"), "{texts:?}");

    assert!(rt.find("toolbar-actions").is_some());
    assert!(rt.find("status-sort").is_some());
    assert!(rt.find("status-actions").is_some());

    assert_inside(&rt, 1120.0, 760.0);
}

#[test]
fn a_crowded_sidebar_scrolls_at_the_minimum_height() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.places = (0..8)
        .map(|i| (format!("Place{i}"), dir.join(format!("place{i}"))))
        .collect();
    state.pinned = (0..8).map(|i| dir.join(format!("pin{i}"))).collect();
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    let last = format!("pin-{}", dir.join("pin7").display());
    let top = |rt: &Runtime<Fnav>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(last.as_str()))
            .expect("the last pinned row")
            .rect[1]
    };
    assert!(top(&rt) >= 400.0, "the last row starts below the window");
    assert_eq!(rt.scroll_at_bottom("sidebar"), Some(false));

    rt.wheel(20.0, 300.0, -10_000.0);
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }

    assert_eq!(rt.scroll_at_bottom("sidebar"), Some(true));
    assert!(top(&rt) < 400.0, "the last row scrolled into reach");
}

#[test]
fn the_prompt_fits_a_narrow_window() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir, Vec::new());
    state.ui_percent = 200;
    state.prompt = Some(Prompt::NewFolder(rune::TextEdit::new("")));
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    let (rect, _) = rt.presented("prompt").expect("the prompt");
    assert!(rect[2] <= 228.5, "{rect:?}");
    assert!(rect[0] >= 15.5, "{rect:?}");
    assert!(rect[0] + rect[2] <= 244.5, "{rect:?}");
    assert!(rect[1] >= -0.5 && rect[1] + rect[3] <= 200.5, "{rect:?}");
}

#[test]
fn the_address_field_keeps_room_for_text_at_every_width() {
    let dir = PathBuf::from("/corrodex/a");
    for width in [640.0, 700.0, 760.0, 799.0, 800.0] {
        let mut rt = runtime_at(fnav(dir.clone(), Vec::new()), (width, 400.0));
        rt.settle_all();
        rt.frame(0.0);

        let (input, _) = rt.presented("address").expect("the address input");
        assert!(input[2] > 100.0, "width {width}: {input:?}");
        assert_inside(&rt, width, 400.0);
    }
}

#[test]
fn the_zoomed_minimum_window_keeps_every_surface_inside() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = populated(&dir);
    state.ui_percent = 200;
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    assert!(rt.find("search").is_none());
    let (input, _) = rt.presented("address").expect("the address input");
    assert!(input[2] > 0.0, "{input:?}");
    for e in rt.elements() {
        let [x, y, w, h] = e.rect;
        assert!(x >= -0.5 && x + w <= 260.5, "{} {:?}", e.path, e.rect);
        if !e.path.contains("sidebar") {
            assert!(y >= -0.5 && y + h <= 200.5, "{} {:?}", e.path, e.rect);
        }
    }
}

#[test]
fn the_conflict_prompt_stays_reachable_at_the_zoomed_minimum_window() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), Vec::new());
    state.ui_percent = 200;
    state.prompt = Some(Prompt::Conflict(vec![dir.join("a.txt")]));
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    let button = |rt: &Runtime<Fnav>, label: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.label.as_deref() == Some(label) && e.role == "button")
            .unwrap_or_else(|| panic!("{label}"))
            .rect
    };
    for label in ["Cancel", "Skip", "Keep both", "Overwrite"] {
        let rect = button(&rt, label);
        assert!(
            rect[0] >= -0.5 && rect[0] + rect[2] <= 260.5,
            "{label}: {rect:?}"
        );
    }
    assert!(button(&rt, "Overwrite")[1] > 200.0, "below the fold");

    rt.wheel(130.0, 100.0, -10_000.0);
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }

    let rect = button(&rt, "Overwrite");
    assert!(rect[1] >= -0.5 && rect[1] + rect[3] <= 200.5, "{rect:?}");
}

#[test]
fn alt_b_hides_the_rail_on_a_narrow_window_and_brings_it_back() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime_at(fnav(dir, Vec::new()), (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("sidebar").is_some());

    press_alt(&mut rt, 'b');
    rt.settle_all();
    rt.frame(0.0);

    assert!(!rt.state.sidebar_prefers_full);
    assert!(rt.find("sidebar").is_none());
    assert!(rt.find("sidebar-separator").is_none());

    press_alt(&mut rt, 'b');
    rt.settle_all();
    rt.frame(0.0);

    assert!(rt.state.sidebar_prefers_full);
    assert!(rt.find("sidebar").is_some());
}

#[test]
fn the_rail_opens_the_history_pages() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), Vec::new());
    state.places = vec![("Home".to_owned(), dir.clone())];
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "rail-recent");
    assert_eq!(rt.state.page, Page::Recent);
    assert!(rt.find("recent-page").is_some());

    click(&mut rt, "rail-frequent");
    assert_eq!(rt.state.page, Page::Frequent);
    assert!(rt.find("frequent-page").is_some());
    assert!(rt.find("recent-page").is_none());
}

#[test]
fn the_settings_shortcut_opens_the_dialog() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    press(&mut rt, Key::Command(','));

    assert!(rt.state.settings.is_some());
    assert!(rt.find("settings-sheet").is_some());
}

#[test]
fn a_config_warning_shows_in_the_dialog() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir, Vec::new());
    state.config_warning = Some("settings.toml couldn't be read.".into());
    state.settings = Some(SettingsView::default());

    let rt = runtime(state);

    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts.iter().any(|text| text.contains("couldn't be read")),
        "{texts:?}"
    );
}

#[test]
fn a_shared_chord_warns_on_both_rows() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir, Vec::new());
    state
        .keymap
        .set(Action::Pin, vec![Chord::parse("mod+shift+c").unwrap()]);
    state.settings = Some(SettingsView {
        tab: SettingsTab::Keybindings,
        ..SettingsView::default()
    });

    let rt = runtime(state);

    let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(
        texts.iter().any(|text| text == "Also used by Copy path"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "Also used by Pin folder"),
        "{texts:?}"
    );
}

#[test]
fn the_reset_confirm_takes_escape_before_the_dialog() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));
    open_settings(&mut rt.state);
    rt.state.prompt = Some(Prompt::ResetSettings);
    rt.frame(0.0);
    // A key turn lets the focus machine register the new modal.
    press(&mut rt, Key::Tab);

    press(&mut rt, Key::Escape);

    assert!(rt.state.prompt.is_none());
    assert!(rt.state.settings.is_some());
}

#[test]
fn each_prompt_shows_its_own_title_and_actions() {
    let dir = PathBuf::from("/corrodex/a");
    let target = dir.join("a.txt");
    let name = |text: &str| {
        let mut edit = rune::TextEdit::new(text);
        edit.focused = true;
        edit
    };
    let cases = [
        (Prompt::NewFolder(name("")), "New folder", "Create"),
        (Prompt::Rename(name("a.txt")), "Rename", "Rename"),
        (
            Prompt::Link {
                kind: LinkKind::Symbolic,
                source: target.clone(),
                edit: name("a.txt symlink"),
            },
            "New symbolic link",
            "Create",
        ),
        (
            Prompt::Link {
                kind: LinkKind::Hard,
                source: target.clone(),
                edit: name("a.txt hardlink"),
            },
            "New hard link",
            "Create",
        ),
        (
            Prompt::Delete(vec![target.clone()]),
            "Delete permanently?",
            "Delete",
        ),
        (
            Prompt::Conflict(vec![target.clone()]),
            "Replace existing items?",
            "Overwrite",
        ),
        (Prompt::ResetSettings, "Reset all settings?", "Reset"),
        (
            Prompt::OpenWith {
                path: target.clone(),
                targets: OpenTargets::default(),
                edit: name(""),
                remember: false,
            },
            "Open with",
            "Run command",
        ),
    ];

    for (prompt, title, confirm) in cases {
        let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
        state.prompt = Some(prompt);
        let rt = runtime(state);

        let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(texts.iter().any(|text| text == title), "{title}: {texts:?}");

        let buttons: Vec<String> = rt
            .elements()
            .into_iter()
            .filter(|e| e.role == "button")
            .filter_map(|e| e.label)
            .collect();
        assert!(
            buttons.iter().any(|label| label == confirm),
            "{confirm}: {buttons:?}"
        );
        assert!(buttons.iter().any(|label| label == "Cancel"), "{buttons:?}");
    }
}

#[test]
fn question_mark_toggles_help_and_swallows_background_keys() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(populated(&dir));
    let selected = rt.state.selected.lead().map(Path::to_path_buf);
    assert!(!rt.state.help_open);

    press_shift(&mut rt, Key::Text("?".into()));
    assert!(rt.state.help_open);
    assert!(rt.find("help-sheet").is_some());

    press(&mut rt, Key::Down);
    press(&mut rt, Key::Function(2));
    press(&mut rt, Key::Delete);
    assert_eq!(rt.state.selected.lead().map(Path::to_path_buf), selected);
    assert!(rt.state.prompt.is_none());
    assert!(rt.state.help_open);

    press(&mut rt, Key::Escape);
    assert!(!rt.state.help_open);
    assert!(rt.find("help-sheet").is_none());

    press_shift(&mut rt, Key::Text("?".into()));
    assert!(rt.state.help_open);
    press_shift(&mut rt, Key::Text("?".into()));
    assert!(!rt.state.help_open);
}

#[test]
fn the_help_sheet_lists_live_bindings_by_group() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = populated(&dir);
    state.help_open = true;
    let mut rt = runtime_at(state, (1120.0, 760.0));

    let texts = texts_under(&rt, "help-sheet");
    for group in ActionGroup::ALL {
        assert!(
            texts.iter().any(|text| text == group.label()),
            "missing group {} in {texts:?}",
            group.label()
        );
    }
    for action in Action::ALL {
        let bound = !rt.state.keymap.chords(*action).is_empty();
        let row = texts_under(&rt, &format!("help-action-{}", action.id()));
        assert_eq!(!row.is_empty(), bound, "{}: {row:?}", action.label());
        if bound {
            assert!(
                row.iter().any(|text| text == action.label()),
                "{}: {row:?}",
                action.label()
            );
        }
    }
    assert!(rt.state.keymap.chords(Action::Pin).is_empty());
    assert!(texts_under(&rt, "help-action-pin").is_empty());

    rt.update(|s, _| {
        s.keymap
            .set(Action::Copy, vec![Chord::parse("mod+k").unwrap()]);
        s.keymap
            .set(Action::Pin, vec![Chord::parse("mod+p").unwrap()]);
    });
    rt.frame(0.0);

    let platform = rune::KeyPlatform::current();
    let copy_row = texts_under(&rt, "help-action-copy");
    let new_caps = Chord::parse("mod+k").unwrap().keycaps_on(platform);
    let old_caps = Chord::parse("mod+c").unwrap().keycaps_on(platform);
    for cap in &new_caps {
        assert!(
            copy_row.iter().any(|text| text == cap),
            "missing keycap {cap} in {copy_row:?}"
        );
    }
    for cap in old_caps.iter().filter(|cap| !new_caps.contains(cap)) {
        assert!(
            !copy_row.iter().any(|text| text == cap),
            "old keycap {cap} still in {copy_row:?}"
        );
    }

    let pin_row = texts_under(&rt, "help-action-pin");
    assert!(
        pin_row.iter().any(|text| text == Action::Pin.label()),
        "{pin_row:?}"
    );
    for cap in Chord::parse("mod+p").unwrap().keycaps_on(platform) {
        assert!(
            pin_row.iter().any(|text| text == &cap),
            "missing keycap {cap} in {pin_row:?}"
        );
    }
}

#[test]
fn typing_question_mark_in_the_search_field_does_not_open_help() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "alpha.txt")]);
    state.search.focused = true;
    let mut rt = runtime(state);

    press_shift(&mut rt, Key::Text("?".into()));

    assert!(!rt.state.help_open);
    assert_eq!(rt.state.search.text, "?");
}

#[test]
fn every_interactive_control_has_a_tooltip() {
    let dir = PathBuf::from("/corrodex/a");

    let mut state = populated(&dir);
    state.address.focused = true;
    state.address.text = "al".into();
    state.address_menu = Some(AddressMenu {
        replace_from: 0,
        candidates: vec![AddressCandidate {
            name: "alpha".into(),
            path: dir.join("alpha"),
            dir: true,
        }],
        selected: 0,
    });
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("address-suggestion-alpha").is_some());
    assert_interactive_roles_have_help(&rt, "main view");

    let mut state = populated(&dir);
    state.settings = Some(SettingsView {
        sort_open: true,
        ..SettingsView::default()
    });
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("settings-sheet").is_some());
    assert!(rt.elements().iter().any(|e| e.role == "menuitemcheckbox"));
    assert_interactive_roles_have_help(&rt, "settings general");

    let mut state = populated(&dir);
    state.settings = Some(SettingsView {
        tab: SettingsTab::Keybindings,
        ..SettingsView::default()
    });
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("settings-sheet").is_some());
    assert_interactive_roles_have_help(&rt, "settings keybindings");

    let mut state = populated(&dir);
    cache_open_info(&mut state);
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    right_click(&mut rt, "entry-a.txt");
    click(&mut rt, "menu-links");
    assert!(rt.find("menu-link-symbolic").is_some());
    assert_interactive_roles_have_help(&rt, "row context menu links");
    press(&mut rt, Key::Escape);
    right_click_at(&mut rt, 400.0, 400.0);
    click(&mut rt, "menu-sort");
    assert!(rt.find("menu-sort-name").is_some());
    assert_interactive_roles_have_help(&rt, "context menu sort");

    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.prompt = Some(Prompt::NewFolder(rune::TextEdit::new(String::new())));
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("prompt-input").is_some());
    assert_interactive_roles_have_help(&rt, "name prompt");

    let now = now_secs();
    let state = history_page_state(
        &dir,
        vec![
            hist("/work/proj", 4, now - 100),
            hist("/work/other", 2, now - 200),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("frequent-page").is_some());
    assert_interactive_roles_have_help(&rt, "frequent page");

    let state = history_page_state(
        &dir,
        vec![
            hist("/work/proj", 4, now - 100),
            hist("/work/other", 2, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("recent-page").is_some());
    assert_interactive_roles_have_help(&rt, "recent page");
}

#[test]
fn sidebar_nav_and_header_switch_stay_in_sync() {
    let dir = PathBuf::from("/corrodex/a");
    let now = now_secs();
    let mut state = history_page_state(&dir, vec![hist("/work/one", 3, now - 100)], Page::Folder);
    state.places = vec![("Home".into(), dir.clone())];
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "nav-recent");
    rt.settle_all();
    rt.frame(0.0);
    assert_eq!(rt.state.page, Page::Recent);
    assert!(rt.find("recent-page").is_some());
    assert!(rt.find("address-field").is_some());
    assert!(rt.find("address").is_none());
    assert!(rt.find("search").is_some());
    let page_texts = texts(&rt);
    assert!(
        page_texts.iter().any(|text| text == "Recent"),
        "{page_texts:?}"
    );
    assert!(
        rt.presented("address-field")
            .is_some_and(|(rect, _)| rect[2] > 100.0)
    );

    click(&mut rt, "page-frequent");
    rt.settle_all();
    rt.frame(0.0);
    assert_eq!(rt.state.page, Page::Frequent);
    assert!(rt.find("frequent-page").is_some());
    assert!(rt.find("recent-page").is_none());
    let page_texts = texts(&rt);
    assert!(
        page_texts.iter().any(|text| text == "Frequent"),
        "{page_texts:?}"
    );

    click(&mut rt, "nav-recent");
    rt.settle_all();
    rt.frame(0.0);
    assert_eq!(rt.state.page, Page::Recent);
    assert!(rt.find("recent-page").is_some());

    click(&mut rt, "page-recent");
    rt.settle_all();
    rt.frame(0.0);
    assert_eq!(rt.state.page, Page::Recent);
}

#[test]
fn typing_in_search_filters_history_pages_by_name_and_path() {
    let dir = PathBuf::from("/corrodex/a");
    let now = now_secs();
    let state = history_page_state(
        &dir,
        vec![
            hist("/work/alpha", 5, now - 100),
            hist("/work/beta", 3, now - 200),
            hist("/other/alpha-notes", 1, now - 300),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    press(&mut rt, Key::Command('f'));
    assert!(rt.state.search.focused);
    press(&mut rt, Key::Text("alpha".into()));
    assert!(rt.find("frequent-card-alpha").is_some());
    assert!(rt.find("frequent-card-alpha-notes").is_some());
    assert!(rt.find("frequent-card-beta").is_none());

    press(&mut rt, Key::Escape);
    assert!(rt.state.search.text.is_empty());
    press(&mut rt, Key::Command('f'));
    press(&mut rt, Key::Text("other".into()));
    assert!(rt.find("frequent-card-alpha-notes").is_some());
    assert!(rt.find("frequent-card-alpha").is_none());
    assert!(rt.find("frequent-card-beta").is_none());

    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Command('f'));
    press(&mut rt, Key::Text("no-such-folder".into()));
    assert!(
        texts(&rt)
            .iter()
            .any(|text| text == "No folders match “no-such-folder”.")
    );
}

#[test]
fn digits_jump_to_displayed_entries_on_history_pages() {
    let now = now_secs();
    let frequent = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/alpha", 9, now - 10),
            hist("/work/beta", 5, now - 20),
            hist("/work/alpha-two", 7, now - 30),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(frequent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    rt.update(|s, _| s.search.text = "alpha".into());
    rt.frame(0.0);
    assert!(rt.find("frequent-card-alpha").is_some());
    assert!(rt.find("frequent-card-alpha-two").is_some());
    assert!(rt.find("frequent-card-beta").is_none());
    press(&mut rt, Key::Text("2".into()));
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, PathBuf::from("/work/alpha-two"));

    let recent = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/newest", 3, now - 10),
            hist("/work/second", 2, now - 20),
            hist("/work/third", 1, now - 30),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(recent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Text("8".into()));
    assert_eq!(rt.state.page, Page::Recent);
    press(&mut rt, Key::Text("1".into()));
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, PathBuf::from("/work/second"));

    let recent = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/newest", 3, now - 10),
            hist("/work/second", 2, now - 20),
            hist("/work/third", 1, now - 30),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(recent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Text("2".into()));
    assert_eq!(rt.state.dir, PathBuf::from("/work/third"));
}

#[test]
fn escape_clears_a_page_search_then_leaves_the_page() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = history_page_state(&dir, vec![hist("/work/one", 2, 100)], Page::Recent);
    state.search.text = "one".into();
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.page, Page::Recent);
    assert!(rt.state.search.text.is_empty());

    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, dir);
    assert!(rt.find("recent-page").is_none());
}

#[test]
fn back_and_forward_walk_between_folders_and_pages() {
    let a = PathBuf::from("/corrodex/a");
    let b = PathBuf::from("/corrodex/b");
    let mut s = history_page_state(
        &a,
        vec![hist("/corrodex/a", 1, 100), hist("/corrodex/b", 1, 90)],
        Page::Folder,
    );

    open_page(&mut s, Page::Recent);
    assert_eq!(s.back, vec![Location::Folder(a.clone())]);
    open_page(&mut s, Page::Frequent);
    assert_eq!(s.back, vec![Location::Folder(a.clone()), Location::Recent]);
    back(&mut s);
    assert_eq!(s.page, Page::Recent);
    back(&mut s);
    assert_eq!(s.page, Page::Folder);
    assert_eq!(s.dir, a);
    forward(&mut s);
    assert_eq!(s.page, Page::Recent);
    forward(&mut s);
    assert_eq!(s.page, Page::Frequent);

    let mut s = history_page_state(
        &a,
        vec![hist("/corrodex/a", 1, 100), hist("/corrodex/b", 1, 90)],
        Page::Recent,
    );
    navigate(&mut s, b.clone());
    assert_eq!(s.page, Page::Folder);
    assert_eq!(s.dir, b);
    assert_eq!(s.back, vec![Location::Recent]);
    back(&mut s);
    assert_eq!(s.page, Page::Recent);
    assert_eq!(s.dir, b);

    let mut s = history_page_state(&a, vec![hist("/corrodex/a", 1, 100)], Page::Recent);
    navigate(&mut s, a.clone());
    assert_eq!(s.page, Page::Folder);
    assert_eq!(s.dir, a);
    assert_eq!(s.back, vec![Location::Recent]);
    assert_eq!(s.history.get(&a).map(|folder| folder.visits), Some(2));
    assert!(s.history_revision >= 2);

    let mut s = history_page_state(&a, vec![hist("/corrodex/a", 1, 100)], Page::Folder);
    open_page(&mut s, Page::Recent);
    back(&mut s);
    assert_eq!(s.page, Page::Folder);
    assert_eq!(s.history.get(&a).map(|folder| folder.visits), Some(2));
}

#[test]
fn clicking_a_place_from_a_page_enters_that_folder() {
    let a = PathBuf::from("/corrodex/a");
    let b = PathBuf::from("/corrodex/b");
    let mut state = history_page_state(
        &a,
        vec![hist("/corrodex/a", 1, 100), hist("/corrodex/b", 1, 90)],
        Page::Recent,
    );
    state.places = vec![("Home".into(), a.clone()), ("Other".into(), b.clone())];
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "place-Home");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, a);
    assert_eq!(rt.state.back, vec![Location::Recent]);

    click(&mut rt, "nav-frequent");
    click(&mut rt, "place-Other");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, b);
}

#[test]
fn nested_card_pin_and_chip_clicks_do_not_fight_navigation() {
    let now = now_secs();
    let proj = PathBuf::from("/work/proj");
    let child = PathBuf::from("/work/proj/src");
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "frequent-pin-proj");
    assert_eq!(rt.state.pinned, vec![proj.clone()]);
    assert_eq!(rt.state.page, Page::Frequent);
    assert_eq!(rt.state.dir, PathBuf::from("/base"));
    click(&mut rt, "frequent-pin-proj");
    assert!(rt.state.pinned.is_empty());

    click(&mut rt, "frequent-chip-1");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, child);

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "frequent-card-proj");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, proj);
}

#[test]
fn recent_row_pin_and_resume_buttons_act_without_double_navigation() {
    let now = now_secs();
    let hero = PathBuf::from("/work/proj");
    let child = PathBuf::from("/work/proj/src");
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "recent-pin-src");
    assert_eq!(rt.state.pinned, vec![child.clone()]);
    assert_eq!(rt.state.page, Page::Recent);
    assert_eq!(rt.state.dir, PathBuf::from("/base"));

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "recent-row-src");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, child);

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "recent-resume");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, hero);
    assert_eq!(rt.state.back, vec![Location::Recent]);
}

#[test]
fn recent_page_shows_ages_nested_folder_and_activity_chips() {
    let now = now_secs();
    let repo = "/work/repo";
    let mut state = history_page_state(
        &PathBuf::from("/work/repo"),
        vec![
            hist("/work/repo", 10, now - 200),
            hist("/work/other", 5, now - 3_700),
            hist("/work/yesterday", 3, now - 26 * 3_600),
            hist("/work/old", 2, now - 4 * 86_400),
            hist("/work/repo/src", 4, now - 5 * 86_400),
        ],
        Page::Recent,
    );
    state.activity_items = std::collections::HashMap::from([
        (
            PathBuf::from(repo),
            activity(repo, &["a.rs", "b.rs", "c.rs"], &["new.txt"]),
        ),
        (
            PathBuf::from("/work/other"),
            activity("/work/other", &["x.txt", "y.txt", "z.txt", "w.txt"], &[]),
        ),
    ]);
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    let shown = texts(&rt);
    assert!(
        shown
            .iter()
            .any(|text| text == "Pick up where you left off · 3m ago"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "You were on src/"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "3 changed · 1 new"),
        "{shown:?}"
    );
    for chip in ["a.rs", "b.rs", "c.rs", "+1"] {
        assert!(
            shown.iter().any(|text| text == chip),
            "missing {chip}: {shown:?}"
        );
    }
    assert!(shown.iter().any(|text| text == "1h"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "Yesterday"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "4d"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "4 changed"), "{shown:?}");
    assert!(rt.find("recent-chip-1").is_some());
}

#[test]
fn frequent_page_ranks_six_cards_with_charts_trends_and_chips() {
    let now = now_secs();
    let folder = |name: &str, visits: u32, last: u64, events: Vec<u64>| FolderHistory {
        path: PathBuf::from(format!("/work/{name}")),
        visits,
        last_visit: last,
        events,
    };
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            folder(
                "alpha",
                10,
                now - 100,
                vec![now - 8 * 86_400, now - 2 * 86_400, now - 86_400],
            ),
            folder(
                "beta",
                7,
                now - 200,
                vec![now - 8 * 86_400, now - 2 * 86_400],
            ),
            folder(
                "gamma",
                5,
                now - 300,
                vec![now - 9 * 86_400, now - 8 * 86_400, now - 2 * 86_400],
            ),
            folder("delta", 4, now - 400, vec![now - 2 * 86_400]),
            folder("epsilon", 2, now - 500, vec![now - 2 * 86_400]),
            folder("zeta", 1, now - 600, vec![now - 2 * 86_400]),
            FolderHistory {
                path: PathBuf::from("/work/alpha/src"),
                visits: 1,
                last_visit: now - 5 * 86_400,
                events: Vec::new(),
            },
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    let shown = texts(&rt);
    for card in ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"] {
        assert!(
            rt.find(&format!("frequent-card-{card}")).is_some(),
            "{card}"
        );
    }
    assert!(rt.find("frequent-card-alpha-src").is_none());
    assert!(rt.find("frequent-chip-1").is_some());
    for expected in [
        "10 visits",
        "7 visits",
        "5 visits",
        "4 visits",
        "2 visits",
        "1 visit",
        "↑ Rising",
        "Steady",
        "↓ Cooling",
        "New this week",
    ] {
        assert!(
            shown.iter().any(|text| text == expected),
            "missing {expected:?}: {shown:?}"
        );
    }
}

#[test]
fn frequent_suggestion_can_be_dismissed_or_pinned_for_the_session() {
    let now = now_secs();
    let rising = FolderHistory {
        path: PathBuf::from("/work/rising"),
        visits: 10,
        last_visit: now - 100,
        events: vec![now - 8 * 86_400, now - 2 * 86_400, now - 86_400],
    };
    let steady = FolderHistory {
        path: PathBuf::from("/work/steady"),
        visits: 5,
        last_visit: now - 200,
        events: vec![now - 8 * 86_400, now - 2 * 86_400],
    };
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![rising.clone(), steady.clone()],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("frequent-suggestion").is_some());
    assert!(texts(&rt).iter().any(|text| text == "Pin rising"));
    click(&mut rt, "suggestion-not-now");
    assert!(rt.state.suggestion_dismissed);
    assert!(rt.find("frequent-suggestion").is_none());

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![rising, steady],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "suggestion-pin");
    assert_eq!(rt.state.pinned, vec![PathBuf::from("/work/rising")]);
    assert_eq!(rt.state.page, Page::Frequent);
    assert_eq!(rt.state.dir, PathBuf::from("/base"));
    assert!(rt.find("frequent-suggestion").is_none());
}

#[test]
fn clearing_history_keeps_pins_and_shows_the_empty_page() {
    let now = now_secs();
    let mut state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/one", 3, now - 100),
            hist("/work/two", 1, now - 200),
        ],
        Page::Recent,
    );
    state.pinned = vec![PathBuf::from("/work/one")];
    state.activity_items = std::collections::HashMap::from([(
        PathBuf::from("/work/one"),
        activity("/work/one", &["a.txt"], &[]),
    )]);
    let before = state.history_revision;
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "clear-history");
    assert!(rt.state.history.folders.is_empty());
    assert_eq!(rt.state.pinned, vec![PathBuf::from("/work/one")]);
    assert!(rt.state.history_revision > before);
    assert!(rt.state.activity_items.is_empty());
    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "No recent folders yet"),
        "{shown:?}"
    );
    assert!(a11y_disabled(&rt, "clear-history"));
    assert!(rt.find("recent-hero").is_none());
}

#[test]
fn empty_history_pages_explain_themselves() {
    let dir = PathBuf::from("/base");
    let recent = history_page_state(&dir, Vec::new(), Page::Recent);
    let mut rt = runtime_at(recent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(
        texts(&rt)
            .iter()
            .any(|text| text == "No recent folders yet")
    );
    assert!(a11y_disabled(&rt, "clear-history"));
    assert!(rt.find("clear-history").is_some());

    let frequent = history_page_state(&dir, Vec::new(), Page::Frequent);
    let mut rt = runtime_at(frequent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(
        texts(&rt)
            .iter()
            .any(|text| text == "No frequent folders yet")
    );
    assert!(a11y_disabled(&rt, "clear-history"));
}

#[test]
fn status_bar_branches_for_history_pages() {
    let now = now_secs();
    let folders = vec![
        hist("/work/one", 3, now - 100),
        hist("/work/two", 1, now - 200),
    ];
    let recent = history_page_state(&PathBuf::from("/base"), folders.clone(), Page::Recent);
    let rt = runtime_at(recent, (1120.0, 760.0));
    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "2 recent folders"),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|text| text == "\"Changed\" compares file times with your last visit"),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|text| text == "Sorted by name"));
    assert!(rt.find("status-sort").is_none());
    assert!(rt.find("status-actions").is_none());

    let frequent = history_page_state(&PathBuf::from("/base"), folders, Page::Frequent);
    let rt = runtime_at(frequent, (1120.0, 760.0));
    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "2 frequent folders"),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|text| text
                == "Ranked by visits, then most recent · chips open your usual subfolders"),
        "{shown:?}"
    );
    assert!(rt.find("status-sort").is_none());
    assert!(rt.find("status-actions").is_none());
}

#[test]
fn activity_landing_rejects_stale_revisions_and_wrong_pages() {
    let now = now_secs();
    let mut state = history_page_state(
        &PathBuf::from("/base"),
        vec![hist("/work/one", 3, now - 100)],
        Page::Recent,
    );
    state.history_revision = 7;
    let batch = ActivityBatch {
        revision: 7,
        items: vec![activity("/work/one", &["changed.rs"], &["new.rs"])],
    };
    assert!(apply_activity(&mut state, batch.clone()));
    assert!(state.activity_items.contains_key(Path::new("/work/one")));
    assert_eq!(
        state.activity_items[Path::new("/work/one")].changed,
        vec!["changed.rs".to_owned()]
    );

    let stale = ActivityBatch {
        revision: 6,
        items: vec![activity("/work/one", &["stale.rs"], &[])],
    };
    assert!(!apply_activity(&mut state, stale));
    assert_eq!(
        state.activity_items[Path::new("/work/one")].changed,
        vec!["changed.rs".to_owned()]
    );

    state.page = Page::Frequent;
    let wrong_page = ActivityBatch {
        revision: 7,
        items: vec![activity("/work/one", &["other.rs"], &[])],
    };
    assert!(!apply_activity(&mut state, wrong_page));
    assert_eq!(
        state.activity_items[Path::new("/work/one")].changed,
        vec!["changed.rs".to_owned()]
    );
}

#[test]
fn history_pages_gate_folder_actions_and_keep_page_actions() {
    let dir = PathBuf::from("/corrodex/a");
    let now = now_secs();
    let mut state = history_page_state(
        &dir,
        vec![
            hist("/work/one", 3, now - 100),
            hist("/work/two", 1, now - 200),
        ],
        Page::Recent,
    );
    state.entries = vec![entry(&dir, "a.txt")];
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    press(&mut rt, Key::Command('n'));
    assert!(rt.state.prompt.is_none());
    rt.key(KeyEvent {
        key: Key::Command('n'),
        mods: Mods {
            shift: true,
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    });
    rt.frame(0.0);
    assert!(rt.state.prompt.is_none());
    press(&mut rt, Key::Function(2));
    assert!(rt.state.prompt.is_none());
    press(&mut rt, Key::Delete);
    assert!(rt.state.prompt.is_none());
    press(&mut rt, Key::Command('x'));
    assert!(rt.state.clip.is_none());
    assert_eq!(rt.state.selected.paths(), &[dir.join("a.txt")]);
    press(&mut rt, Key::Command('a'));
    assert_eq!(rt.state.selected.paths(), &[dir.join("a.txt")]);
    press(&mut rt, Key::Text("a".into()));
    assert!(rt.state.typeahead.is_none());

    right_click_at(&mut rt, 500.0, 300.0);
    assert!(rt.state.menu.is_none());
    let dir_before = rt.state.dir.clone();
    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.dir, dir_before);
    assert_eq!(rt.state.page, Page::Recent);

    press(&mut rt, Key::Command('f'));
    assert!(rt.state.search.focused);
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Command('r'));
    assert_eq!(rt.state.page, Page::Recent);
    press_alt(&mut rt, 'b');
    assert!(!rt.state.sidebar_prefers_full);

    press(&mut rt, Key::Command(','));
    assert!(rt.state.settings.is_some());
    rt.state.settings = None;
    rt.frame(0.0);
    press_shift(&mut rt, Key::Text("?".into()));
    assert!(rt.state.help_open);
    rt.state.help_open = false;
    rt.frame(0.0);

    press(&mut rt, Key::Command('l'));
    assert_eq!(rt.state.page, Page::Folder);
    assert!(rt.state.address.focused);
}

#[test]
fn folder_actions_still_work_in_folder_mode() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    rt.key(KeyEvent {
        key: Key::Command('n'),
        mods: Mods {
            shift: true,
            cmd: true,
            ctrl: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    });
    rt.frame(0.0);
    assert!(matches!(rt.state.prompt, Some(Prompt::NewFolder(_))));
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Delete);
    assert!(matches!(rt.state.prompt, Some(Prompt::Delete(_))));
    press(&mut rt, Key::Escape);
    right_click_at(&mut rt, 400.0, 400.0);
    assert!(rt.state.menu.is_some());
}

#[test]
fn toolbar_hides_folder_only_actions_on_history_pages() {
    let now = now_secs();
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![hist("/work/one", 3, now - 100)],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    let elements = rt.elements();
    let labels: Vec<&str> = elements.iter().filter_map(|e| e.label.as_deref()).collect();
    for hidden in [
        "New folder",
        "Open terminal here",
        "Show hidden",
        "Hide hidden",
    ] {
        assert!(!labels.contains(&hidden), "toolbar still offers {hidden}");
    }
    assert!(labels.contains(&"Refresh"));
    assert!(labels.contains(&"Settings"));
    assert!(rt.find("address-field").is_some());
    assert!(rt.find("address").is_none());
    assert!(rt.find("search").is_some());
    assert_interactive_roles_have_help(&rt, "recent page");
}

#[test]
fn history_pages_keep_the_minimum_window_contained_and_respond_to_width() {
    let now = now_secs();
    let folders = vec![
        hist("/work/alpha-with-a-long-folder-name", 10, now - 100),
        hist("/work/beta", 7, now - 200),
        hist("/work/gamma", 5, now - 300),
        hist("/work/delta", 4, now - 400),
        hist("/work/epsilon", 2, now - 500),
        hist("/work/zeta", 1, now - 600),
        hist(
            "/work/alpha-with-a-long-folder-name/very-long-subfolder-name/another-level",
            1,
            now - 700,
        ),
    ];
    for page in [Page::Recent, Page::Frequent] {
        for (size_w, size_h) in [
            (520.0, 400.0),
            (760.0, 520.0),
            (800.0, 600.0),
            (260.0, 200.0),
        ] {
            let mut state = history_page_state(&PathBuf::from("/base"), folders.clone(), page);
            state.activity_items = std::collections::HashMap::from([(
                PathBuf::from("/work/alpha-with-a-long-folder-name"),
                activity(
                    "/work/alpha-with-a-long-folder-name",
                    &["a-very-long-file-name-that-should-clip.rs", "b.rs", "c.rs"],
                    &["d.rs"],
                ),
            )]);
            let mut rt = runtime_at(state, (size_w, size_h));
            rt.settle_all();
            rt.frame(0.0);
            for element in rt.elements() {
                let [x, _, w, _] = element.rect;
                assert!(
                    x >= -0.5 && x + w <= size_w + 0.5,
                    "{page:?} {size_w}x{size_h} {} {:?} overflows horizontally: {:?}",
                    element.path,
                    element.key,
                    element.rect
                );
            }
            assert!(rt.find("page-recent").is_some() || rt.find("page-frequent").is_some());
            assert_interactive_roles_have_help(&rt, "history page narrow");
        }
    }

    let frequent = history_page_state(&PathBuf::from("/base"), folders.clone(), Page::Frequent);
    let mut rt = runtime_at(frequent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    let card_rect = |name: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(name))
            .expect(name)
            .rect
    };
    let a = card_rect("frequent-card-alpha-with-a-long-folder-name");
    let b = card_rect("frequent-card-beta");
    let c = card_rect("frequent-card-gamma");
    let d = card_rect("frequent-card-delta");
    assert!((a[1] - b[1]).abs() < 0.5 && (b[1] - c[1]).abs() < 0.5);
    assert!(d[1] > a[1], "the fourth card wraps to a second row");
    assert!(a[2] > 150.0 && b[2] > 150.0 && c[2] > 150.0);
}

#[test]
fn scenes_seed_recent_and_frequent_pages() {
    let mut state = Fnav::default();
    crate::scenes::scene_recent(&mut state);
    assert_eq!(state.page, Page::Recent);
    assert_eq!(state.history.folders.len(), 6);
    assert_eq!(state.pinned.len(), 2);
    assert!(!state.activity_items.is_empty());
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("recent-page").is_some());
    assert!(rt.find("recent-hero").is_some());

    let mut state = Fnav::default();
    crate::scenes::scene_frequent(&mut state);
    assert_eq!(state.page, Page::Frequent);
    assert_eq!(state.history.folders.len(), 6);
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("frequent-page").is_some());
    assert!(rt.find("frequent-suggestion").is_some());
}

#[test]
fn history_changes_make_the_settings_dirty() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = history_page_state(&dir, vec![hist("/work/one", 3, 100)], Page::Folder);
    state.ui_percent = 100;
    state.restore_session = true;
    let saved = persist_state(&state);
    apply_settings(&mut state, &saved);
    assert!(!settings_dirty(&state));
    record_visit(&mut state, &dir);
    assert!(settings_dirty(&state), "a visit changes history");
    let saved = persist_state(&state);
    apply_settings(&mut state, &saved);
    assert!(!settings_dirty(&state));
    clear_history(&mut state);
    assert!(settings_dirty(&state), "clearing history changes it");
    assert_eq!(state.history.folders.len(), 0);
}

#[test]
fn visiting_a_folder_puts_it_on_both_history_pages() {
    let dir = PathBuf::from("/corrodex/a");
    let target = PathBuf::from("/corrodex/b");
    let mut state = fnav(dir.clone(), Vec::new());
    navigate(&mut state, target.clone());
    open_page(&mut state, Page::Recent);
    let recent = crate::navigation::recent_entries(&state);
    assert!(recent.iter().any(|folder| folder.path == target));
    open_page(&mut state, Page::Frequent);
    let frequent = crate::navigation::frequent_entries(&state);
    assert!(frequent.iter().any(|folder| folder.path == target));
    assert_eq!(
        state.history.get(&target).map(|folder| folder.visits),
        Some(1)
    );
}

#[test]
fn search_also_filters_the_recent_page() {
    let now = now_secs();
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/beta", 5, now - 10),
            hist("/work/alpha", 3, now - 20),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Command('f'));
    press(&mut rt, Key::Text("alpha".into()));
    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == "alpha"), "{shown:?}");
    assert!(!shown.iter().any(|text| text == "beta"), "{shown:?}");
    assert!(rt.find("recent-hero").is_some());
}

#[test]
fn recent_activity_requests_cover_the_displayed_recent_folders() {
    let now = now_secs();
    let mut folders: Vec<FolderHistory> = (0..8)
        .map(|index| hist(&format!("/work/f{index}"), 1, now - 10 * (index as u64 + 1)))
        .collect();
    folders.push(hist("/work/legacy", 1, 0));
    let mut state = history_page_state(&PathBuf::from("/base"), folders, Page::Folder);
    let requests = activity_requests(&state);
    assert_eq!(requests.len(), 6);
    assert_eq!(requests[0], (PathBuf::from("/work/f0"), now - 10));
    assert_eq!(requests[5], (PathBuf::from("/work/f5"), now - 60));

    state.search.text = "f7".into();
    assert_eq!(
        activity_requests(&state),
        vec![(PathBuf::from("/work/f7"), now - 80)]
    );
    state.search.text.clear();

    open_page(&mut state, Page::Recent);
    leave_page(&mut state);
    assert!(!state.activity.is_pending());
    assert!(state.activity.take().is_none());

    state.page = Page::Recent;
    refresh(&mut state);
    leave_page(&mut state);
    assert!(state.activity.take().is_none());

    state.page = Page::Recent;
    record_visit(&mut state, &PathBuf::from("/work/new"));
    leave_page(&mut state);
    assert!(state.activity.take().is_none());
}

#[test]
fn startup_records_the_initial_folder() {
    let state = crate::app::init();
    let initial = state.dir.clone();
    assert_eq!(
        state.history.get(&initial).map(|folder| folder.visits),
        Some(1)
    );
    assert!(
        state
            .history
            .get(&initial)
            .is_some_and(|folder| folder.last_visit > 0)
    );
}
