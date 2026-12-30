use super::*;

fn batch_fixture(tag: &str, names: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("corrodex-batch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in names {
        std::fs::write(dir.join(name), name.as_bytes()).unwrap();
    }
    dir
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
fn f2_with_a_multi_selection_opens_batch_rename_in_row_order() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            entry(&dir, "b.txt"),
            entry(&dir, "c.txt"),
        ],
    );
    state
        .selected
        .replace(vec![dir.join("c.txt"), dir.join("a.txt")]);
    let mut rt = runtime(state);

    press(&mut rt, Key::Function(2));
    let prompt = rt.state.prompt.as_ref().expect("a batch rename prompt");
    let Prompt::BatchRename { edit, targets } = prompt else {
        panic!("a batch rename prompt")
    };
    assert!(edit.text.is_empty());
    assert!(edit.focused);
    let names: Vec<&str> = targets.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["a.txt", "c.txt"]);
    assert_eq!(targets[0].path, dir.join("a.txt"));
    assert_eq!(targets[1].path, dir.join("c.txt"));
}

#[test]
fn batch_rename_preview_shows_old_and_new_names_and_updates_with_the_pattern() {
    let dir = batch_fixture("preview", &["a.txt", "b.txt"]);
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state
        .selected
        .replace(vec![dir.join("a.txt"), dir.join("b.txt")]);
    let mut rt = runtime(state);
    press(&mut rt, Key::Function(2));
    rt.settle_all();
    rt.frame(0.0);

    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == "Batch rename"), "{shown:?}");
    assert!(
        shown
            .iter()
            .any(|text| text.contains("{n}") && text.contains("{name}") && text.contains("{ext}")),
        "placeholder hint: {shown:?}"
    );
    assert!(
        texts_under(&rt, "batch-rename-error")
            .iter()
            .any(|text| text == "Enter a pattern"),
        "{:?}",
        texts_under(&rt, "batch-rename-error")
    );
    assert!(a11y_disabled(&rt, "batch-rename-confirm"));

    rt.update(|s, _| {
        if let Some(Prompt::BatchRename { edit, .. }) = s.prompt.as_mut() {
            edit.text = "{n}-{name}.{ext}".into();
        }
    });
    rt.frame(0.0);
    let preview = texts_under(&rt, "batch-rename-preview");
    for expected in ["a.txt", "b.txt", "1-a.txt", "2-b.txt", "→"] {
        assert!(
            preview.iter().any(|text| text == expected),
            "{expected}: {preview:?}"
        );
    }
    assert!(!a11y_disabled(&rt, "batch-rename-confirm"));

    rt.update(|s, _| {
        if let Some(Prompt::BatchRename { edit, .. }) = s.prompt.as_mut() {
            edit.text = "x-{name}".into();
        }
    });
    rt.frame(0.0);
    let preview = texts_under(&rt, "batch-rename-preview");
    assert!(preview.iter().any(|text| text == "x-a"), "{preview:?}");
    assert!(preview.iter().any(|text| text == "x-b"), "{preview:?}");
    assert!(!preview.iter().any(|text| text == "1-a.txt"), "{preview:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn batch_rename_prompt_fits_the_minimum_window() {
    let dir = batch_fixture("fit", &["a.txt", "b.txt", "taken.txt", "2.txt"]);
    let mut state = fnav(
        dir.clone(),
        vec![
            entry(&dir, "a.txt"),
            entry(&dir, "b.txt"),
            entry(&dir, "taken.txt"),
        ],
    );
    state.selected.replace(vec![
        dir.join("a.txt"),
        dir.join("b.txt"),
        dir.join("taken.txt"),
    ]);
    let mut rt = runtime_at(state, (520.0, 400.0));
    press(&mut rt, Key::Function(2));
    rt.update(|s, _| {
        if let Some(Prompt::BatchRename { edit, .. }) = s.prompt.as_mut() {
            edit.text = "{n}.txt".into();
        }
    });
    rt.settle_all();
    rt.frame(0.0);

    assert!(rt.find("batch-rename-pattern").is_some());
    assert!(rt.find("batch-rename-confirm").is_some());
    assert!(a11y_disabled(&rt, "batch-rename-confirm"));
    assert_inside(&rt, 520.0, 400.0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn batch_rename_refuses_an_existing_target_and_submit_starts_nothing() {
    let dir = batch_fixture("exists", &["a.txt", "b.txt", "2.txt"]);
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state
        .selected
        .replace(vec![dir.join("a.txt"), dir.join("b.txt")]);
    let mut rt = runtime(state);
    press(&mut rt, Key::Function(2));
    rt.update(|s, _| {
        if let Some(Prompt::BatchRename { edit, .. }) = s.prompt.as_mut() {
            edit.text = "{n}.txt".into();
        }
    });
    rt.frame(0.0);

    let error = texts_under(&rt, "batch-rename-error");
    assert!(
        error
            .iter()
            .any(|text| text.contains("2.txt") && text.contains("already exists")),
        "{error:?}"
    );
    assert!(a11y_disabled(&rt, "batch-rename-confirm"));

    press(&mut rt, Key::Enter);
    assert!(!rt.state.op_pending);
    let prompt = rt.state.prompt.as_ref().expect("the prompt stays open");
    let Prompt::BatchRename { edit, targets } = prompt else {
        panic!("the prompt stays open")
    };
    assert_eq!(edit.text, "{n}.txt");
    assert_eq!(targets.len(), 2);
    assert!(dir.join("a.txt").is_file());
    assert!(dir.join("b.txt").is_file());
    assert!(!dir.join("1.txt").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn batch_rename_valid_submit_starts_the_operation_and_clears_the_clip() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    s.selected
        .replace(vec![dir.join("a.txt"), dir.join("b.txt")]);
    s.clip = Some(Clip {
        paths: vec![dir.join("a.txt")],
        cut: false,
    });
    rename_selected(&mut s);
    let Prompt::BatchRename { edit, .. } = s.prompt.as_mut().expect("a batch rename prompt") else {
        panic!("a batch rename prompt")
    };
    edit.text = "{n}-{name}.{ext}".into();
    submit_prompt(&mut s);

    assert!(s.prompt.is_none());
    assert!(s.clip.is_none());
    assert!(s.op_pending);
    assert!(s.op_cancel.is_some());
}

#[test]
fn batch_rename_submit_with_no_changes_closes_without_starting_an_operation() {
    let dir = batch_fixture("unchanged", &["a.txt", "b.txt"]);
    let mut s = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    s.selected
        .replace(vec![dir.join("a.txt"), dir.join("b.txt")]);
    rename_selected(&mut s);
    let Prompt::BatchRename { edit, .. } = s.prompt.as_mut().expect("a batch rename prompt") else {
        panic!("a batch rename prompt")
    };
    edit.text = "{name}.{ext}".into();
    submit_prompt(&mut s);

    assert!(s.prompt.is_none());
    assert!(!s.op_pending);
    assert!(dir.join("a.txt").is_file() && dir.join("b.txt").is_file());
    std::fs::remove_dir_all(dir).unwrap();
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
fn row_menu_opens_a_link_prompt_for_the_right_clicked_file() {
    let dir = PathBuf::from("/corrodex/a");

    for (item, kind, name, title) in [
        (
            "menu-link-symbolic",
            LinkKind::Symbolic,
            "a.txt symlink",
            "New symbolic link",
        ),
        (
            "menu-link-hard",
            LinkKind::Hard,
            "a.txt hardlink",
            "New hard link",
        ),
    ] {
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
        click(&mut rt, item);

        let prompt = rt.state.prompt.as_ref().expect("a link prompt");
        let Prompt::Link {
            kind: actual_kind,
            source,
            edit,
        } = prompt
        else {
            panic!("a link prompt")
        };
        assert_eq!(*actual_kind, kind);
        assert_eq!(source, &dir.join("a.txt"));
        assert_eq!(edit.text, name);
        assert_eq!((edit.anchor, edit.focus), (0, edit.text.len()));
        assert!(edit.focused);
        let texts: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        assert!(texts.iter().any(|text| text == title), "{texts:?}");
    }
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
        cancelled: false,
        issues: Vec::new(),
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
        cancelled: false,
        issues: Vec::new(),
    };
    apply_op_done(&mut s, done);
    assert!(s.clip.is_some());
    assert_eq!(s.error.as_deref(), Some("Can't paste"));
    assert!(s.select_after.is_empty());
    assert!(!s.op_pending);
}

#[test]
fn operation_error_survives_refresh_and_listing() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    apply_op_done(
        &mut s,
        OpDone {
            cut: false,
            error: Some("Can't copy a.txt".into()),
            select: Vec::new(),
            conflicts: Vec::new(),
            cancelled: false,
            issues: Vec::new(),
        },
    );
    refresh(&mut s);
    assert_eq!(s.error.as_deref(), Some("Can't copy a.txt"));
    assert!(apply_listing(
        &mut s,
        Listing {
            dir: dir.clone(),
            entries: vec![entry(&dir, "a.txt")],
            error: None,
            order: SortOrder::from_worker(Sort::default()),
        },
    ));
    assert_eq!(s.active_error(), Some("Can't copy a.txt"));
    assert!(s.scan_error.is_none());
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
        cancelled: false,
        issues: Vec::new(),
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
        cancelled: false,
        issues: Vec::new(),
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
        cancelled: false,
        issues: Vec::new(),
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
fn invalid_name_keeps_the_prompt_open() {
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
    assert_eq!(
        s.error.as_deref(),
        Some("Names can't be empty or contain / or \\")
    );
    assert!(!s.op_pending);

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
            Prompt::BatchRename {
                edit: name(""),
                targets: vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
            },
            "Batch rename",
            "Rename",
        ),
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
        (Prompt::OpLog, "Operation log", "Close"),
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
        let is_log = matches!(prompt, Prompt::OpLog);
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
        if is_log {
            assert!(
                !buttons.iter().any(|label| label == "Cancel"),
                "{buttons:?}"
            );
        } else {
            assert!(buttons.iter().any(|label| label == "Cancel"), "{buttons:?}");
        }
    }
}

#[test]
fn progress_state_and_done_clear_the_operation_and_log_issues() {
    let dir = PathBuf::from("/corrodex/a");
    let fresh = dir.join("fresh.txt");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.op_pending = true;
    s.op_cancelling = true;
    let (_tx, rx) = std::sync::mpsc::channel();
    s.op_rx = Some(rx);
    s.op_cancel = Some(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
        false,
    )));

    let progress = OpProgress {
        kind: OpKind::Copy,
        items_done: 2,
        items_total: 10,
        bytes_done: 20,
        bytes_total: 100,
        elapsed: Duration::from_secs(2),
    };
    assert!(apply_op_progress(&mut s, progress.clone()));
    assert_eq!(s.op_progress, Some(progress));

    let issue = OpIssue {
        path: dir.join("a.txt"),
        reason: "Permission denied".into(),
    };
    let done = OpDone {
        cut: false,
        error: Some("Can't copy a.txt".into()),
        select: vec![fresh.clone()],
        conflicts: Vec::new(),
        cancelled: false,
        issues: vec![issue.clone()],
    };
    apply_op_done(&mut s, done);
    assert!(!s.op_pending);
    assert!(!s.op_cancelling);
    assert!(s.op_progress.is_none());
    assert!(s.op_rx.is_none());
    assert!(s.op_cancel.is_none());
    assert_eq!(s.op_log, vec![issue]);
    assert_eq!(s.select_after, vec![fresh]);
    assert_eq!(s.error.as_deref(), Some("Can't copy a.txt"));

    let batch: Vec<OpIssue> = (0..OP_LOG_LIMIT + 2)
        .map(|index| OpIssue {
            path: dir.join(format!("p{index}")),
            reason: format!("r{index}"),
        })
        .collect();
    let done = OpDone {
        cut: false,
        error: None,
        select: Vec::new(),
        conflicts: Vec::new(),
        cancelled: false,
        issues: batch,
    };
    apply_op_done(&mut s, done);
    assert_eq!(s.op_log.len(), OP_LOG_LIMIT);
    assert_eq!(s.op_log.first().unwrap().path, dir.join("p2"));
    assert_eq!(
        s.op_log.last().unwrap().path,
        dir.join(format!("p{}", OP_LOG_LIMIT + 1))
    );
}

#[test]
fn a_cancelled_operation_sets_the_cancelled_status_and_keeps_the_clipboard() {
    let dir = PathBuf::from("/corrodex/a");
    let path = dir.join("a.txt");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.op_pending = true;
    s.op_cancelling = true;
    s.clip = Some(Clip {
        paths: vec![path.clone()],
        cut: true,
    });

    let done = OpDone {
        cut: true,
        error: None,
        select: vec![path.clone()],
        conflicts: Vec::new(),
        cancelled: true,
        issues: Vec::new(),
    };
    apply_op_done(&mut s, done);
    assert!(!s.op_pending);
    assert!(!s.op_cancelling);
    assert!(s.clip.is_some());
    assert_eq!(s.select_after, vec![path]);
    assert!(
        s.error
            .as_deref()
            .is_some_and(|error| error.contains("cancelled")),
        "{:?}",
        s.error
    );
}

#[test]
fn cancel_op_flips_the_atomic_flag_and_marks_cancelling_once() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let dir = PathBuf::from("/corrodex/a");
    let cancel = Arc::new(AtomicBool::new(false));
    let mut s = fnav(dir.clone(), Vec::new());
    s.op_pending = true;
    s.op_cancel = Some(Arc::clone(&cancel));

    cancel_op(&mut s);
    assert!(cancel.load(Ordering::Relaxed));
    assert!(s.op_cancelling);

    let idle = Arc::new(AtomicBool::new(false));
    let mut idle_state = fnav(dir, Vec::new());
    idle_state.op_cancel = Some(Arc::clone(&idle));
    cancel_op(&mut idle_state);
    assert!(!idle.load(Ordering::Relaxed));
    assert!(!idle_state.op_cancelling);
}

#[test]
fn start_op_wires_the_progress_channel_and_cancel_flag() {
    use std::sync::atomic::Ordering;

    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    s.error = Some("old error".into());
    s.op_progress = Some(OpProgress {
        kind: OpKind::Delete,
        items_done: 1,
        items_total: 2,
        bytes_done: 0,
        bytes_total: 0,
        elapsed: Duration::ZERO,
    });
    s.op_cancelling = true;

    start_op(
        &mut s,
        Op::Delete {
            paths: vec![dir.join("missing.txt")],
        },
    );
    assert!(s.op_pending);
    assert!(!s.op_cancelling);
    assert!(s.op_progress.is_none());
    assert!(s.error.is_none());
    assert!(s.op_rx.is_some());
    let cancel = s.op_cancel.clone().expect("a cancel flag");
    assert!(!cancel.load(Ordering::Relaxed));

    cancel_op(&mut s);
    assert!(cancel.load(Ordering::Relaxed));
    assert!(s.op_cancelling);
}

#[test]
fn progress_text_formats_items_bytes_eta_and_cancelling() {
    use crate::ui::status::progress_text;

    let items = OpProgress {
        kind: OpKind::Copy,
        items_done: 5,
        items_total: 20,
        bytes_done: 0,
        bytes_total: 0,
        elapsed: Duration::from_secs(3),
    };
    assert_eq!(
        progress_text(&items, false),
        "Copying 5/20 items · 25% · 9s left"
    );

    let bytes = OpProgress {
        kind: OpKind::Move,
        items_done: 1,
        items_total: 4,
        bytes_done: 512,
        bytes_total: 2048,
        elapsed: Duration::ZERO,
    };
    assert_eq!(
        progress_text(&bytes, false),
        "Moving 1/4 items · 512 B of 2.0 KB · 25%"
    );

    let deleting = OpProgress {
        kind: OpKind::Delete,
        items_done: 2,
        items_total: 10,
        bytes_done: 0,
        bytes_total: 0,
        elapsed: Duration::ZERO,
    };
    assert_eq!(
        progress_text(&deleting, true),
        "Deleting 2/10 items · 20% · Cancelling…"
    );
}

#[test]
fn the_status_bar_shows_progress_and_a_working_cancel_button_at_every_width() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let dir = PathBuf::from("/corrodex/a");
    let progress = OpProgress {
        kind: OpKind::Move,
        items_done: 1,
        items_total: 4,
        bytes_done: 512,
        bytes_total: 2048,
        elapsed: Duration::from_secs(2),
    };
    for (width, height) in [(520.0, 400.0), (1120.0, 760.0)] {
        let mut state = populated(&dir);
        state.op_pending = true;
        state.op_progress = Some(progress.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        state.op_cancel = Some(Arc::clone(&cancel));
        let mut rt = runtime_at(state, (width, height));
        rt.settle_all();
        rt.frame(0.0);

        assert!(rt.find("op-cancel").is_some(), "width {width}");
        assert!(!a11y_disabled(&rt, "op-cancel"));
        let shown = texts(&rt);
        assert!(
            shown
                .iter()
                .any(|text| text == "Moving 1/4 items · 512 B of 2.0 KB · 25% · 6s left"),
            "width {width}: {shown:?}"
        );
        assert_inside(&rt, width, height);

        click(&mut rt, "op-cancel");
        assert!(cancel.load(Ordering::Relaxed), "width {width}");
        assert!(rt.state.op_cancelling);
        assert!(rt.find("op-cancel").is_some());
        assert!(a11y_disabled(&rt, "op-cancel"));
        let label = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some("op-cancel"))
            .and_then(|element| element.label);
        assert_eq!(label.as_deref(), Some("Cancelling…"));
        let shown = texts(&rt);
        assert!(
            shown.iter().any(|text| text.contains("Cancelling…")),
            "width {width}: {shown:?}"
        );
    }
}

#[test]
fn the_operation_log_button_opens_the_newest_first_issue_list_and_closes() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    let old = OpIssue {
        path: dir.join("old.txt"),
        reason: "old reason".into(),
    };
    let new = OpIssue {
        path: dir.join("new.txt"),
        reason: "new reason".into(),
    };
    state.op_log = vec![old, new.clone()];
    let mut rt = runtime(state);

    assert!(rt.find("op-log").is_some());
    let help = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("op-log"))
        .and_then(|element| element.help);
    assert!(
        help.as_deref()
            .is_some_and(|help| help.contains("2 errors")),
        "{help:?}"
    );
    assert!(!a11y_disabled(&rt, "op-log"));

    click(&mut rt, "op-log");
    assert!(matches!(rt.state.prompt, Some(Prompt::OpLog)));
    assert!(texts(&rt).iter().any(|text| text == "Operation log"));
    let lines = texts_under(&rt, "op-log-list");
    let new_path = new.path.display().to_string();
    let old_path = dir.join("old.txt").display().to_string();
    assert!(
        lines.iter().position(|text| text == &new_path)
            < lines.iter().position(|text| text == &old_path),
        "{lines:?}"
    );
    assert!(lines.iter().any(|text| text == "new reason"), "{lines:?}");
    assert!(lines.iter().any(|text| text == "old reason"), "{lines:?}");

    click(&mut rt, "op-log-close");
    assert!(rt.state.prompt.is_none());
    assert!(rt.find("op-log-close").is_none());
}
