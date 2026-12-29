use super::*;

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
fn folder_icons_are_solid_monochrome_while_files_stay_outlined() {
    assert!(icons::FOLDER.body.contains(r#"fill="currentColor""#));
    assert!(!icons::FOLDER.body.contains("stroke="));
    assert!(icons::FILE.body.contains(r#"fill="none""#));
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
