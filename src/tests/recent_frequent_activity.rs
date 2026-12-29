use super::*;

#[test]
fn recording_visits_keeps_them_in_canonical_frequency_order() {
    let dir = PathBuf::from("/corrodex/a");
    let mut history = History::default();

    history.record(&dir.join("a"), 10);
    history.record(&dir.join("b"), 20);
    history.record(&dir.join("b"), 30);

    let ranked: Vec<(PathBuf, u32)> = history
        .frequent()
        .into_iter()
        .map(|folder| (folder.path.clone(), folder.visits))
        .collect();
    assert_eq!(ranked, vec![(dir.join("b"), 2), (dir.join("a"), 1)]);
    assert_eq!(history.recent()[0].path, dir.join("b"));
}

#[test]
fn nested_card_pin_and_chip_clicks_do_not_fight_navigation() {
    let now = now_secs();
    let proj = PathBuf::from("/work/proj");
    let child = PathBuf::from("/work/proj/src");
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "frequent-pin-proj");
    assert_eq!(rt.state.pinned, vec![proj.clone()]);
    assert_eq!(rt.state.page, Page::Frequent);
    assert_eq!(rt.state.dir, PathBuf::from("/base"));
    click(&mut rt, "frequent-pin-proj");
    assert!(rt.state.pinned.is_empty());

    click(&mut rt, "frequent-chip-1");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, child);

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "frequent-card-proj");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, proj);
}

#[test]
fn recent_row_pin_and_resume_buttons_act_without_double_navigation() {
    let now = now_secs();
    let hero = PathBuf::from("/work/proj");
    let child = PathBuf::from("/work/proj/src");
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "recent-pin-src");
    assert_eq!(rt.state.pinned, vec![child.clone()]);
    assert_eq!(rt.state.page, Page::Recent);
    assert_eq!(rt.state.dir, PathBuf::from("/base"));

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "recent-row-src");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, child);

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/proj", 10, now - 100),
            hist("/work/proj/src", 4, now - 200),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "recent-resume");
    assert_eq!(rt.state.page, Page::Folder);
    assert_eq!(rt.state.dir, hero);
    assert_eq!(rt.state.back, vec![Location::Recent]);
}

#[test]
fn recent_page_shows_ages_nested_folder_and_activity_chips() {
    let now = now_secs();
    let repo = "/work/repo";
    let mut state = history_page_state(
        &PathBuf::from("/work/repo"),
        vec![
            hist("/work/repo", 10, now - 200),
            hist("/work/other", 5, now - 3_700),
            hist("/work/yesterday", 3, now - 26 * 3_600),
            hist("/work/old", 2, now - 4 * 86_400),
            hist("/work/repo/src", 4, now - 5 * 86_400),
        ],
        Page::Recent,
    );
    state.activity_items = std::collections::HashMap::from([
        (
            PathBuf::from(repo),
            activity(repo, &["a.rs", "b.rs", "c.rs"], &["new.txt"]),
        ),
        (
            PathBuf::from("/work/other"),
            activity("/work/other", &["x.txt", "y.txt", "z.txt", "w.txt"], &[]),
        ),
    ]);
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    let shown = texts(&rt);
    assert!(
        shown
            .iter()
            .any(|text| text == "Pick up where you left off · 3m ago"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "You were on src/"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "3 changed · 1 new"),
        "{shown:?}"
    );
    for chip in ["a.rs", "b.rs", "c.rs", "+1"] {
        assert!(
            shown.iter().any(|text| text == chip),
            "missing {chip}: {shown:?}"
        );
    }
    assert!(shown.iter().any(|text| text == "1h"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "Yesterday"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "4d"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "4 changed"), "{shown:?}");
    assert!(rt.find("recent-chip-1").is_some());
}

#[test]
fn frequent_page_ranks_six_cards_with_charts_trends_and_chips() {
    let now = now_secs();
    let folder = |name: &str, visits: u32, last: u64, events: Vec<u64>| FolderHistory {
        path: PathBuf::from(format!("/work/{name}")),
        visits,
        last_visit: last,
        events,
    };
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            folder(
                "alpha",
                10,
                now - 100,
                vec![now - 8 * 86_400, now - 2 * 86_400, now - 86_400],
            ),
            folder(
                "beta",
                7,
                now - 200,
                vec![now - 8 * 86_400, now - 2 * 86_400],
            ),
            folder(
                "gamma",
                5,
                now - 300,
                vec![now - 9 * 86_400, now - 8 * 86_400, now - 2 * 86_400],
            ),
            folder("delta", 4, now - 400, vec![now - 2 * 86_400]),
            folder("epsilon", 2, now - 500, vec![now - 2 * 86_400]),
            folder("zeta", 1, now - 600, vec![now - 2 * 86_400]),
            FolderHistory {
                path: PathBuf::from("/work/alpha/src"),
                visits: 1,
                last_visit: now - 5 * 86_400,
                events: Vec::new(),
            },
        ],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    let shown = texts(&rt);
    for card in ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"] {
        assert!(
            rt.find(&format!("frequent-card-{card}")).is_some(),
            "{card}"
        );
    }
    assert!(rt.find("frequent-card-alpha-src").is_none());
    assert!(rt.find("frequent-chip-1").is_some());
    for expected in [
        "10 visits",
        "7 visits",
        "5 visits",
        "4 visits",
        "2 visits",
        "1 visit",
        "↑ Rising",
        "Steady",
        "↓ Cooling",
        "New this week",
    ] {
        assert!(
            shown.iter().any(|text| text == expected),
            "missing {expected:?}: {shown:?}"
        );
    }
}

#[test]
fn frequent_suggestion_can_be_dismissed_or_pinned_for_the_session() {
    let now = now_secs();
    let rising = FolderHistory {
        path: PathBuf::from("/work/rising"),
        visits: 10,
        last_visit: now - 100,
        events: vec![now - 8 * 86_400, now - 2 * 86_400, now - 86_400],
    };
    let steady = FolderHistory {
        path: PathBuf::from("/work/steady"),
        visits: 5,
        last_visit: now - 200,
        events: vec![now - 8 * 86_400, now - 2 * 86_400],
    };
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![rising.clone(), steady.clone()],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("frequent-suggestion").is_some());
    assert!(texts(&rt).iter().any(|text| text == "Pin rising"));
    click(&mut rt, "suggestion-not-now");
    assert!(rt.state.suggestion_dismissed);
    assert!(rt.find("frequent-suggestion").is_none());

    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![rising, steady],
        Page::Frequent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    click(&mut rt, "suggestion-pin");
    assert_eq!(rt.state.pinned, vec![PathBuf::from("/work/rising")]);
    assert_eq!(rt.state.page, Page::Frequent);
    assert_eq!(rt.state.dir, PathBuf::from("/base"));
    assert!(rt.find("frequent-suggestion").is_none());
}

#[test]
fn clearing_history_keeps_pins_and_shows_the_empty_page() {
    let now = now_secs();
    let mut state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/one", 3, now - 100),
            hist("/work/two", 1, now - 200),
        ],
        Page::Recent,
    );
    state.pinned = vec![PathBuf::from("/work/one")];
    state.activity_items = std::collections::HashMap::from([(
        PathBuf::from("/work/one"),
        activity("/work/one", &["a.txt"], &[]),
    )]);
    let before = state.history_revision;
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);

    click(&mut rt, "clear-history");
    assert!(rt.state.history.folders.is_empty());
    assert_eq!(rt.state.pinned, vec![PathBuf::from("/work/one")]);
    assert!(rt.state.history_revision > before);
    assert!(rt.state.activity_items.is_empty());
    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "No recent folders yet"),
        "{shown:?}"
    );
    assert!(a11y_disabled(&rt, "clear-history"));
    assert!(rt.find("recent-hero").is_none());
}

#[test]
fn empty_history_pages_explain_themselves() {
    let dir = PathBuf::from("/base");
    let recent = history_page_state(&dir, Vec::new(), Page::Recent);
    let mut rt = runtime_at(recent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(
        texts(&rt)
            .iter()
            .any(|text| text == "No recent folders yet")
    );
    assert!(a11y_disabled(&rt, "clear-history"));
    assert!(rt.find("clear-history").is_some());

    let frequent = history_page_state(&dir, Vec::new(), Page::Frequent);
    let mut rt = runtime_at(frequent, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(
        texts(&rt)
            .iter()
            .any(|text| text == "No frequent folders yet")
    );
    assert!(a11y_disabled(&rt, "clear-history"));
}

#[test]
fn activity_landing_rejects_stale_revisions_and_wrong_pages() {
    let now = now_secs();
    let mut state = history_page_state(
        &PathBuf::from("/base"),
        vec![hist("/work/one", 3, now - 100)],
        Page::Recent,
    );
    state.history_revision = 7;
    let batch = ActivityBatch {
        revision: 7,
        items: vec![activity("/work/one", &["changed.rs"], &["new.rs"])],
    };
    assert!(apply_activity(&mut state, batch.clone()));
    assert!(state.activity_items.contains_key(Path::new("/work/one")));
    assert_eq!(
        state.activity_items[Path::new("/work/one")].changed,
        vec!["changed.rs".to_owned()]
    );

    let stale = ActivityBatch {
        revision: 6,
        items: vec![activity("/work/one", &["stale.rs"], &[])],
    };
    assert!(!apply_activity(&mut state, stale));
    assert_eq!(
        state.activity_items[Path::new("/work/one")].changed,
        vec!["changed.rs".to_owned()]
    );

    state.page = Page::Frequent;
    let wrong_page = ActivityBatch {
        revision: 7,
        items: vec![activity("/work/one", &["other.rs"], &[])],
    };
    assert!(!apply_activity(&mut state, wrong_page));
    assert_eq!(
        state.activity_items[Path::new("/work/one")].changed,
        vec!["changed.rs".to_owned()]
    );
}

#[test]
fn scenes_seed_recent_and_frequent_pages() {
    let mut state = Fnav::default();
    crate::scenes::scene_recent(&mut state);
    assert_eq!(state.page, Page::Recent);
    assert_eq!(state.history.folders.len(), 6);
    assert_eq!(state.pinned.len(), 2);
    assert!(!state.activity_items.is_empty());
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("recent-page").is_some());
    assert!(rt.find("recent-hero").is_some());

    let mut state = Fnav::default();
    crate::scenes::scene_frequent(&mut state);
    assert_eq!(state.page, Page::Frequent);
    assert_eq!(state.history.folders.len(), 6);
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("frequent-page").is_some());
    assert!(rt.find("frequent-suggestion").is_some());
}

#[test]
fn search_also_filters_the_recent_page() {
    let now = now_secs();
    let state = history_page_state(
        &PathBuf::from("/base"),
        vec![
            hist("/work/beta", 5, now - 10),
            hist("/work/alpha", 3, now - 20),
        ],
        Page::Recent,
    );
    let mut rt = runtime_at(state, (1120.0, 760.0));
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Command('f'));
    press(&mut rt, Key::Text("alpha".into()));
    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == "alpha"), "{shown:?}");
    assert!(!shown.iter().any(|text| text == "beta"), "{shown:?}");
    assert!(rt.find("recent-hero").is_some());
}

#[test]
fn recent_activity_requests_cover_the_displayed_recent_folders() {
    let now = now_secs();
    let mut folders: Vec<FolderHistory> = (0..8)
        .map(|index| hist(&format!("/work/f{index}"), 1, now - 10 * (index as u64 + 1)))
        .collect();
    folders.push(hist("/work/legacy", 1, 0));
    let mut state = history_page_state(&PathBuf::from("/base"), folders, Page::Folder);
    let requests = activity_requests(&state);
    assert_eq!(requests.len(), 6);
    assert_eq!(requests[0], (PathBuf::from("/work/f0"), now - 10));
    assert_eq!(requests[5], (PathBuf::from("/work/f5"), now - 60));

    state.search.text = "f7".into();
    assert_eq!(
        activity_requests(&state),
        vec![(PathBuf::from("/work/f7"), now - 80)]
    );
    state.search.text.clear();

    open_page(&mut state, Page::Recent);
    leave_page(&mut state);
    assert!(!state.activity.is_pending());
    assert!(state.activity.take().is_none());

    state.page = Page::Recent;
    refresh(&mut state);
    leave_page(&mut state);
    assert!(state.activity.take().is_none());

    state.page = Page::Recent;
    record_visit(&mut state, &PathBuf::from("/work/new"));
    leave_page(&mut state);
    assert!(state.activity.take().is_none());
}
