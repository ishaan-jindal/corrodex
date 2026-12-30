use super::*;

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
    assert!(rt.state.selected.is_empty());

    press(&mut rt, Key::Backspace);
    assert_eq!(rt.state.dir, dir);
    assert!(rt.state.entries.is_empty());
}

#[test]
fn navigating_starts_a_fresh_load() {
    let dir = PathBuf::from("/corrodex/a");
    let other = PathBuf::from("/corrodex/b");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.selected.select(dir.join("a.txt"));

    navigate(&mut s, other.clone());

    assert_eq!(s.dir, other);
    assert!(s.entries.is_empty());
    assert!(s.selected.is_empty());
    assert!(s.loading);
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

    open_page(&mut s, Page::Recent);
    let recent = crate::navigation::recent_entries(&s);
    assert!(recent.iter().any(|folder| folder.path == b));
    open_page(&mut s, Page::Frequent);
    let frequent = crate::navigation::frequent_entries(&s);
    assert!(frequent.iter().any(|folder| folder.path == b));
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

    let mut s = history_page_state(&a, vec![hist("/corrodex/a", 1, 100)], Page::Folder);
    open_page(&mut s, Page::Recent);
    back(&mut s);
    assert_eq!(s.page, Page::Folder);
    assert_eq!(s.history.get(&a).map(|folder| folder.visits), Some(2));
}
