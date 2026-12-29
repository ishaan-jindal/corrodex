use super::*;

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

    press(&mut rt, Key::Command('f'));
    assert!(rt.state.search.focused);
    press_shift(&mut rt, Key::Text("?".into()));
    assert!(!rt.state.help_open);
    assert_eq!(rt.state.search.text, "?");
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
