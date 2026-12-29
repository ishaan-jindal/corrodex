use super::*;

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
