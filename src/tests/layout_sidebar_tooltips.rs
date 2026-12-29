use super::*;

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
fn the_page_nav_sits_above_places_in_the_sidebar() {
    let dir = PathBuf::from("/corrodex/a");
    let top = |rt: &Runtime<Fnav>, key: &str| rt.find(key).expect(key).1;

    let mut state = fnav(dir.clone(), Vec::new());
    state.places = vec![("Home".to_owned(), dir.clone())];
    let rt = runtime_at(state, (1120.0, 760.0));
    let places = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref() == Some("PLACES"))
        .expect("the PLACES label")
        .rect[1];
    let recent = top(&rt, "nav-recent");
    let frequent = top(&rt, "nav-frequent");
    let home = top(&rt, "place-Home");
    assert!(recent < frequent, "Recent {recent} vs Frequent {frequent}");
    assert!(
        frequent < places,
        "Frequent {frequent} should sit above PLACES {places}"
    );
    assert!(places < home, "PLACES {places} vs Home {home}");

    let mut state = fnav(dir.clone(), Vec::new());
    state.places = vec![("Home".to_owned(), dir.clone())];
    let rt = runtime_at(state, (520.0, 400.0));
    let recent = top(&rt, "rail-recent");
    let frequent = top(&rt, "rail-frequent");
    let home = top(&rt, "place-Home");
    assert!(recent < frequent, "Recent {recent} vs Frequent {frequent}");
    assert!(
        frequent < home,
        "Frequent {frequent} should sit above Home {home}"
    );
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
