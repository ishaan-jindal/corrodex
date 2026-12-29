use super::*;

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
