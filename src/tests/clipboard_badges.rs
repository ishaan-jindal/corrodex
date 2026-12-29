use super::*;

use rune::{Color, ElementInfo};

fn row_elements(rt: &Runtime<Fnav>, name: &str) -> Vec<ElementInfo> {
    let elements = rt.elements();
    let Some(row_path) = elements
        .iter()
        .find(|e| e.role == "button" && e.label.as_deref() == Some(name))
        .map(|e| e.path.clone())
    else {
        return Vec::new();
    };
    let prefix = format!("{row_path}/");
    elements
        .into_iter()
        .filter(|e| !e.exiting && (e.path == row_path || e.path.starts_with(&prefix)))
        .collect()
}

fn row_texts(rt: &Runtime<Fnav>, name: &str) -> Vec<String> {
    row_elements(rt, name)
        .into_iter()
        .filter_map(|e| e.text)
        .collect()
}

fn row_badge(rt: &Runtime<Fnav>, name: &str) -> Option<String> {
    row_texts(rt, name)
        .into_iter()
        .find(|text| matches!(text.as_str(), "Copied" | "Cut"))
}

fn text_color(rt: &Runtime<Fnav>, name: &str, text: &str) -> Option<Color> {
    row_elements(rt, name)
        .into_iter()
        .find(|e| e.text.as_deref() == Some(text))
        .and_then(|e| e.text_color)
}

fn row_icon_color(rt: &Runtime<Fnav>, name: &str) -> Option<Color> {
    row_elements(rt, name)
        .into_iter()
        .find(|e| e.role == "icon")
        .and_then(|e| e.text_color)
}

#[test]
fn copying_one_item_badges_only_that_row_and_keeps_selection_independent() {
    let dir = PathBuf::from("/corrodex/a");
    let stamp = Some(SystemTime::now() - Duration::from_secs(7_200));
    let file = |name: &str, size: u64| Entry {
        size,
        modified: stamp,
        ..entry(&dir, name)
    };
    let mut state = fnav(
        dir.clone(),
        vec![
            file("a.txt", 2048),
            file("b.txt", 4096),
            file("c.txt", 8192),
        ],
    );
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime_at(state, (1120.0, 760.0));

    press(&mut rt, Key::Command('c'));

    assert_eq!(row_badge(&rt, "a.txt").as_deref(), Some("Copied"));
    assert_eq!(row_badge(&rt, "b.txt"), None);
    assert_eq!(row_badge(&rt, "c.txt"), None);
    assert!(
        texts_under(&rt, "clipboard-status")
            .iter()
            .any(|text| text == "1 item copied")
    );

    rt.update(|s, _| s.held = Mods::default());
    rt.frame(0.0);
    click(&mut rt, "entry-b.txt");
    assert_eq!(rt.state.selected.paths(), &[dir.join("b.txt")]);
    assert_eq!(row_badge(&rt, "a.txt").as_deref(), Some("Copied"));
    assert_eq!(row_badge(&rt, "b.txt"), None);

    assert_eq!(
        text_color(&rt, "a.txt", "a.txt"),
        text_color(&rt, "c.txt", "c.txt")
    );
    assert_eq!(row_icon_color(&rt, "a.txt"), row_icon_color(&rt, "c.txt"));
    assert_eq!(
        text_color(&rt, "a.txt", "2h"),
        text_color(&rt, "c.txt", "2h")
    );
}

#[test]
fn cutting_multiple_items_badges_each_and_dims_the_cut_rows() {
    let dir = PathBuf::from("/corrodex/a");
    let stamp = Some(SystemTime::now() - Duration::from_secs(7_200));
    let file = |name: &str, size: u64| Entry {
        size,
        modified: stamp,
        ..entry(&dir, name)
    };
    let mut state = fnav(
        dir.clone(),
        vec![
            file("a.txt", 2048),
            file("b.txt", 4096),
            file("c.txt", 8192),
        ],
    );
    state
        .selected
        .replace(vec![dir.join("a.txt"), dir.join("b.txt")]);
    let mut rt = runtime_at(state, (1120.0, 760.0));

    press(&mut rt, Key::Command('x'));

    assert_eq!(row_badge(&rt, "a.txt").as_deref(), Some("Cut"));
    assert_eq!(row_badge(&rt, "b.txt").as_deref(), Some("Cut"));
    assert_eq!(row_badge(&rt, "c.txt"), None);
    assert!(
        texts_under(&rt, "clipboard-status")
            .iter()
            .any(|text| text == "2 items cut")
    );

    assert_ne!(
        text_color(&rt, "a.txt", "a.txt"),
        text_color(&rt, "c.txt", "c.txt")
    );
    assert_ne!(row_icon_color(&rt, "a.txt"), row_icon_color(&rt, "c.txt"));
    assert_ne!(
        text_color(&rt, "a.txt", "2h"),
        text_color(&rt, "c.txt", "2h")
    );
    assert_ne!(
        text_color(&rt, "a.txt", "2.0 KB"),
        text_color(&rt, "c.txt", "8.0 KB")
    );
}

#[test]
fn replacing_or_clearing_the_clipboard_moves_or_removes_the_badges() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
    );
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Command('c'));
    assert_eq!(row_badge(&rt, "a.txt").as_deref(), Some("Copied"));
    assert!(rt.find("clipboard-status").is_some());

    rt.update(|s, _| s.selected.select(dir.join("b.txt")));
    rt.frame(0.0);
    press(&mut rt, Key::Command('x'));
    assert_eq!(row_badge(&rt, "a.txt"), None);
    assert_eq!(row_badge(&rt, "b.txt").as_deref(), Some("Cut"));
    assert!(
        texts_under(&rt, "clipboard-status")
            .iter()
            .any(|text| text == "1 item cut")
    );

    rt.update(|s, _| s.clip = None);
    rt.frame(0.0);
    assert_eq!(row_badge(&rt, "a.txt"), None);
    assert_eq!(row_badge(&rt, "b.txt"), None);
    assert!(rt.find("clipboard-status").is_none());
}

#[test]
fn the_clipboard_status_pill_fits_narrow_and_wide_windows() {
    let dir = PathBuf::from("/corrodex/a");
    let cases = [
        (
            520.0,
            400.0,
            Clip {
                paths: vec![dir.join("a.txt")],
                cut: false,
            },
            "1 item copied",
        ),
        (
            1120.0,
            760.0,
            Clip {
                paths: vec![dir.join("a.txt"), dir.join("b.txt"), dir.join("c.txt")],
                cut: true,
            },
            "3 items cut",
        ),
    ];
    for (width, height, clip, expected) in cases {
        let mut state = populated(&dir);
        state.clip = Some(clip);
        let mut rt = runtime_at(state, (width, height));
        rt.settle_all();
        rt.frame(0.0);

        assert!(rt.find("clipboard-status").is_some(), "width {width}");
        let shown = texts_under(&rt, "clipboard-status");
        assert!(
            shown.iter().any(|text| text == expected),
            "width {width}: {shown:?}"
        );
        assert_inside(&rt, width, height);
    }
}

#[test]
fn a_pending_operation_hides_the_clipboard_status_pill() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = populated(&dir);
    state.clip = Some(Clip {
        paths: vec![dir.join("a.txt")],
        cut: false,
    });
    state.op_pending = true;
    let rt = runtime(state);

    assert!(rt.find("clipboard-status").is_none());
}

#[test]
fn the_clipboard_status_survives_navigating_to_another_folder() {
    let dir = PathBuf::from("/corrodex/a");
    let sub = dir.join("sub");
    let mut state = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    state.selected.select(dir.join("a.txt"));
    let mut rt = runtime(state);

    press(&mut rt, Key::Command('c'));
    assert_eq!(row_badge(&rt, "a.txt").as_deref(), Some("Copied"));

    rt.update(|s, _| {
        s.dir = sub.clone();
        s.selected.clear();
        let order = SortOrder::from_worker(s.sort);
        apply_listing(
            s,
            Listing {
                dir: sub.clone(),
                entries: vec![entry(&sub, "b.txt")],
                error: None,
                order,
            },
        );
    });
    rt.frame(0.0);

    assert!(
        texts_under(&rt, "clipboard-status")
            .iter()
            .any(|text| text == "1 item copied")
    );
    assert_eq!(row_badge(&rt, "b.txt"), None);
}

#[test]
fn search_hits_show_the_same_clipboard_badge() {
    let dir = PathBuf::from("/corrodex/a");
    let hit = entry(&dir, "a.txt");
    let hit_path = hit.path.clone();
    let mut state = fnav(dir.clone(), Vec::new());
    state.search.text = "a".into();
    state.hits = vec![hit, entry(&dir, "b.txt")];
    state.clip = Some(Clip {
        paths: vec![hit_path],
        cut: true,
    });
    let rt = runtime(state);

    assert_eq!(row_badge(&rt, "a.txt").as_deref(), Some("Cut"));
    assert_eq!(row_badge(&rt, "b.txt"), None);
}
