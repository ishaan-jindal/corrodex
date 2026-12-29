use super::*;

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
