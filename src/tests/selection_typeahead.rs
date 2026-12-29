use super::*;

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
