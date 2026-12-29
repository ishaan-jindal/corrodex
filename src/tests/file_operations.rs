use super::*;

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
