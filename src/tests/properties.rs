use super::*;

use std::sync::atomic::Ordering;
use std::time::UNIX_EPOCH;

use crate::app::{
    ALT_TOGGLE_DELAY, FolderContents, PropertiesPanel, close_properties, on_modifiers,
    show_properties,
};
use crate::files::{DirProgress, EntryKind, FileProperties};
use crate::ui::properties::format_utc;

fn fixture(tag: &str) -> PathBuf {
    let base =
        std::env::temp_dir().join(format!("corrodex-properties-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

fn properties_for(
    path: PathBuf,
    name: &str,
    kind: EntryKind,
    size: u64,
    mode: Option<u32>,
) -> FileProperties {
    let stamp = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    FileProperties {
        path,
        name: name.into(),
        kind,
        size,
        mode,
        permissions: mode.map(|mode| format!("mode {mode:o}")),
        owner: Some("alice".into()),
        group: Some("staff".into()),
        created: None,
        modified: Some(stamp),
        accessed: Some(stamp),
    }
}

fn selected_file_state(base: &Path, name: &str) -> Fnav {
    let path = base.join(name);
    let mut row = entry(base, name);
    row.size = std::fs::metadata(&path).map_or(0, |meta| meta.len());
    let mut state = fnav_cached(base.to_path_buf(), vec![row]);
    state.selected.select(path);
    state
}

fn panel_for(state: &Fnav) -> &PropertiesPanel {
    state.properties.as_ref().expect("a properties panel")
}

#[test]
fn holding_alt_opens_the_docked_panel_after_the_toggle_delay_and_release_keeps_it_open() {
    let base = fixture("alt-open");
    let file = base.join("notes.md");
    std::fs::write(&file, b"hello").unwrap();
    let mut rt = runtime(selected_file_state(&base, "notes.md"));

    rt.update(|s, tx| {
        on_modifiers(
            s,
            Mods {
                alt: true,
                ..Mods::default()
            },
            tx,
        );
    });
    assert!(rt.state.alt_held);
    let due = rt.state.alt_toggle_due.expect("a toggle deadline");
    assert!(due >= ALT_TOGGLE_DELAY.as_secs_f64());
    rt.frame(0.0);
    assert!(rt.state.properties.is_none());
    assert!(rt.find("properties-panel").is_none());

    rt.frame(0.30);
    assert!(rt.state.properties.is_none(), "too early");

    rt.frame(0.10);
    assert!(rt.state.alt_toggle_due.is_none());
    let panel = panel_for(&rt.state);
    assert_eq!(panel.path, file);
    assert!(rt.find("properties-panel").is_some());

    rt.update(|s, tx| on_modifiers(s, Mods::default(), tx));
    assert!(!rt.state.alt_held);
    assert!(rt.state.alt_toggle_due.is_none());
    rt.frame(0.0);
    assert_eq!(panel_for(&rt.state).path, file);
    assert!(rt.find("properties-panel").is_some());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_second_alt_hold_after_the_delay_closes_the_panel() {
    let base = fixture("alt-close");
    let file = base.join("notes.md");
    std::fs::write(&file, b"hello").unwrap();
    let mut rt = runtime(selected_file_state(&base, "notes.md"));
    rt.update(|s, _| show_properties(s, &file));
    rt.frame(0.0);
    assert!(rt.find("properties-panel").is_some());

    rt.update(|s, tx| {
        on_modifiers(
            s,
            Mods {
                alt: true,
                ..Mods::default()
            },
            tx,
        );
    });
    let due = rt.state.alt_toggle_due.expect("a toggle deadline");
    assert!(due >= ALT_TOGGLE_DELAY.as_secs_f64());
    rt.frame(0.30);
    assert!(rt.state.properties.is_some(), "too early");
    assert!(rt.state.alt_toggle_due.is_some());

    rt.frame(0.10);
    assert!(rt.state.alt_toggle_due.is_none());
    assert!(rt.state.properties.is_none());
    rt.frame(0.0);
    assert!(rt.find("properties-panel").is_none());

    rt.update(|s, tx| on_modifiers(s, Mods::default(), tx));
    rt.frame(0.0);
    assert!(rt.state.properties.is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_short_alt_press_never_toggles_the_panel_either_way() {
    let base = fixture("short-alt");
    let file = base.join("notes.md");
    std::fs::write(&file, b"hello").unwrap();
    let mut rt = runtime(selected_file_state(&base, "notes.md"));

    rt.update(|s, tx| {
        on_modifiers(
            s,
            Mods {
                alt: true,
                ..Mods::default()
            },
            tx,
        );
    });
    rt.frame(0.10);
    assert!(rt.state.properties.is_none());

    rt.update(|s, tx| on_modifiers(s, Mods::default(), tx));
    assert!(rt.state.alt_toggle_due.is_none());
    rt.frame(0.30);
    rt.frame(0.50);
    assert!(rt.state.properties.is_none());
    assert!(rt.find("properties-panel").is_none());

    rt.update(|s, _| show_properties(s, &file));
    rt.frame(0.0);
    assert!(rt.find("properties-panel").is_some());

    rt.update(|s, tx| {
        on_modifiers(
            s,
            Mods {
                alt: true,
                ..Mods::default()
            },
            tx,
        );
    });
    assert!(rt.state.alt_toggle_due.is_some());
    rt.frame(0.10);
    assert!(
        rt.state.properties.is_some(),
        "a short hold never closes the panel"
    );
    rt.update(|s, tx| on_modifiers(s, Mods::default(), tx));
    assert!(rt.state.alt_toggle_due.is_none());
    rt.frame(0.30);
    rt.frame(0.50);
    assert_eq!(panel_for(&rt.state).path, file);
    assert!(rt.find("properties-panel").is_some());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn context_menu_properties_opens_a_panel_with_real_metadata_and_x_closes_it() {
    let base = fixture("menu");
    let file = base.join("alpha.txt");
    std::fs::write(&file, vec![b'x'; 1536]).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    }
    let modified = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();

    let mut row = entry(&base, "alpha.txt");
    row.size = 1536;
    let mut rt = runtime(fnav_cached(base.clone(), vec![row]));

    right_click(&mut rt, "entry-alpha.txt");
    let item = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("menu-properties"))
        .expect("the properties item");
    assert_eq!(item.label.as_deref(), Some("Properties"));

    click(&mut rt, "menu-properties");
    assert!(rt.state.menu.is_none());
    assert!(rt.state.prompt.is_none(), "no modal prompt");
    let panel = panel_for(&rt.state);
    assert_eq!(panel.path, file);
    let Ok(props) = panel.properties.as_ref() else {
        panic!("real fixture metadata");
    };
    assert_eq!(props.path, file);
    assert_eq!(props.name, "alpha.txt");
    assert_eq!(props.kind, EntryKind::File);
    assert_eq!(props.size, 1536);

    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == "Properties"), "{shown:?}");
    assert!(
        shown.iter().any(|text| text == "Text document"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "1.5 KB 1,536 bytes"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text == "2023-11-14 22:13:20 UTC"),
        "{shown:?}"
    );
    assert!(rt.find("properties-close").is_some());

    click(&mut rt, "properties-close");
    assert!(rt.state.properties.is_none());
    assert!(rt.find("properties-panel").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_file_panel_shows_identity_size_location_dates_permissions_and_actions() {
    let home = crate::app::home();
    let path = home.join("Documents").join("notes.md");
    let mut state = fnav(PathBuf::from("/corrodex/a"), Vec::new());
    state.entries = vec![Entry {
        name: "notes.md".into(),
        path: path.clone(),
        dir: false,
        size: 1536,
        modified: None,
        created: None,
    }];
    state.selected.select(path.clone());
    state.properties = Some(PropertiesPanel {
        path: path.clone(),
        properties: Ok(properties_for(
            path.clone(),
            "notes.md",
            EntryKind::File,
            1536,
            Some(0o640),
        )),
        contents: None,
    });
    let rt = runtime(state);

    let shown = texts(&rt);
    for expected in [
        "Properties",
        "notes.md",
        "Markdown document",
        "Size",
        "1.5 KB 1,536 bytes",
        "Location",
        &format!("~{}{}", std::path::MAIN_SEPARATOR, "Documents/notes.md"),
        "DATES",
        "Modified",
        "Accessed",
        "Created",
        "PERMISSIONS · 640",
        "Owner",
        "Group",
        "alice",
        "staff",
    ] {
        assert!(
            shown.iter().any(|text| text == expected),
            "missing {expected:?}: {shown:?}"
        );
    }
    assert!(
        shown.iter().any(|text| text == "2023-11-14 22:13:20 UTC"),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|text| text.ends_with(" ago")),
        "relative date text: {shown:?}"
    );
    assert!(shown.iter().any(|text| text == "Unknown"), "{shown:?}");

    let cell = |key: &str| {
        rt.elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .label
    };
    assert_eq!(cell("perm-owner-read").as_deref(), Some("Allowed"));
    assert_eq!(cell("perm-owner-write").as_deref(), Some("Allowed"));
    assert_eq!(cell("perm-owner-exec").as_deref(), Some("Not allowed"));
    assert_eq!(cell("perm-group-read").as_deref(), Some("Allowed"));
    assert_eq!(cell("perm-group-write").as_deref(), Some("Not allowed"));
    assert_eq!(cell("perm-others-read").as_deref(), Some("Not allowed"));

    for key in [
        "properties-open",
        "properties-copy-path",
        "properties-close",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    let labels: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|element| element.role == "button")
        .filter_map(|element| element.label)
        .collect();
    for label in ["Open", "Copy path", "Close properties"] {
        assert!(
            labels.iter().any(|text| text == label),
            "{label}: {labels:?}"
        );
    }
}

#[test]
fn a_panel_without_unix_mode_shows_the_permission_label_instead_of_the_matrix() {
    let base = PathBuf::from("/corrodex/a");
    let path = base.join("notes.txt");
    let mut state = fnav(base.clone(), vec![entry(&base, "notes.txt")]);
    state.selected.select(path.clone());
    let mut props = properties_for(path.clone(), "notes.txt", EntryKind::File, 10, None);
    props.permissions = Some("Read-write".into());
    state.properties = Some(PropertiesPanel {
        path,
        properties: Ok(props),
        contents: None,
    });
    let rt = runtime(state);

    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == "Read-write"), "{shown:?}");
    assert!(!shown.iter().any(|text| text.starts_with("PERMISSIONS ·")));
    assert!(rt.find("perm-owner-read").is_none());
}

#[test]
fn folder_panel_shows_calculating_progress_footnote_then_done_and_error_states() {
    let base = PathBuf::from("/corrodex/a");
    let path = base.join("alpha");
    let mut state = fnav(
        base.clone(),
        vec![Entry {
            dir: true,
            ..entry(&base, "alpha")
        }],
    );
    state.selected.select(path.clone());
    state.properties = Some(PropertiesPanel {
        path: path.clone(),
        properties: Ok(properties_for(
            path,
            "alpha",
            EntryKind::Folder,
            4096,
            Some(0o755),
        )),
        contents: Some(FolderContents::default()),
    });
    let mut rt = runtime(state);

    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == "Contents"), "{shown:?}");
    assert!(
        shown
            .iter()
            .any(|text| text == "Calculating… 0 items · 0 B so far"),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|text| text == "Closing this cancels the size count."),
        "{shown:?}"
    );

    rt.update(|s, _| {
        let contents = s
            .properties
            .as_mut()
            .and_then(|panel| panel.contents.as_mut())
            .expect("contents");
        contents.progress = DirProgress {
            items: 1_204,
            bytes: 318 * 1024 * 1024,
        };
    });
    rt.frame(0.0);
    let shown = texts(&rt);
    assert!(
        shown
            .iter()
            .any(|text| text == "Calculating… 1,204 items · 318 MB so far"),
        "{shown:?}"
    );

    rt.update(|s, _| {
        let contents = s
            .properties
            .as_mut()
            .and_then(|panel| panel.contents.as_mut())
            .expect("contents");
        contents.done = true;
    });
    rt.settle_all();
    rt.frame(0.0);
    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "1,204 items · 318 MB"),
        "{shown:?}"
    );
    assert!(
        !shown.iter().any(|text| text.starts_with("Calculating…")),
        "{shown:?}"
    );
    assert!(
        !shown
            .iter()
            .any(|text| text == "Closing this cancels the size count."),
        "{shown:?}"
    );

    rt.update(|s, _| {
        let contents = s
            .properties
            .as_mut()
            .and_then(|panel| panel.contents.as_mut())
            .expect("contents");
        contents.error = Some(std::io::ErrorKind::PermissionDenied);
    });
    rt.settle_all();
    rt.frame(0.0);
    let shown = texts(&rt);
    assert!(
        shown.iter().any(|text| text == "Couldn't read contents"),
        "{shown:?}"
    );
    assert!(
        !shown
            .iter()
            .any(|text| text == "Closing this cancels the size count."),
        "{shown:?}"
    );
}

#[test]
fn folder_panel_starts_a_dedicated_contents_probe_and_closing_cancels_it() {
    let base = fixture("probe");
    let folder = base.join("sub");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.txt"), b"hello").unwrap();
    let mut state = fnav_cached(
        base.clone(),
        vec![Entry {
            dir: true,
            ..entry(&base, "sub")
        }],
    );
    state.selected.select(folder.clone());

    show_properties(&mut state, &folder);
    let panel = panel_for(&state);
    assert!(matches!(
        panel.properties.as_ref().map(|props| props.kind),
        Ok(EntryKind::Folder)
    ));
    assert!(panel.contents.is_some());
    assert!(state.contents_rx.is_some());
    let cancel = std::sync::Arc::clone(state.contents_cancel.as_ref().expect("a cancel flag"));
    assert!(!cancel.load(Ordering::Relaxed));

    close_properties(&mut state);
    assert!(state.properties.is_none());
    assert!(cancel.load(Ordering::Relaxed));
    assert!(state.contents_rx.is_none());
    assert!(state.contents_cancel.is_none());

    assert!(state.sizes.is_empty());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn a_missing_path_error_renders_in_the_panel_and_close_still_works() {
    let base = fixture("missing");
    let missing = base.join("gone.txt");
    let mut state = fnav_cached(base.clone(), vec![entry(&base, "gone.txt")]);
    state.selected.select(missing.clone());
    open_properties(&mut state, &missing);
    let Err(error) = panel_for(&state).properties.as_ref() else {
        panic!("the properties error");
    };
    assert!(
        error.starts_with(&format!(
            "Can't read properties for {}: ",
            missing.display()
        )),
        "{error}"
    );
    let error = error.clone();
    let mut rt = runtime(state);

    let shown = texts(&rt);
    assert!(shown.iter().any(|text| text == &error), "{shown:?}");
    assert!(rt.find("properties-close").is_some());

    click(&mut rt, "properties-close");
    assert!(rt.state.properties.is_none());
    assert!(rt.find("properties-panel").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn status_bar_properties_button_toggles_the_panel() {
    let base = fixture("status");
    let file = base.join("alpha.txt");
    std::fs::write(&file, b"hello").unwrap();
    let mut rt = runtime_at(selected_file_state(&base, "alpha.txt"), (900.0, 600.0));

    let button = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("status-properties"))
        .expect("the status properties button");
    let help = button.help.clone().unwrap_or_default();
    assert!(help.contains("Properties"), "{help:?}");
    assert!(help.contains("Alt"), "{help:?}");
    assert!(help.contains("toggle"), "{help:?}");

    click(&mut rt, "status-properties");
    let panel = panel_for(&rt.state);
    assert_eq!(panel.path, file);
    assert!(rt.find("properties-panel").is_some());

    click(&mut rt, "status-properties");
    assert!(rt.state.properties.is_none());
    assert!(rt.find("properties-panel").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn properties_panel_fits_the_minimum_window_and_leaves_the_list_visible() {
    let base = PathBuf::from("/corrodex/a");
    let path = base.join("notes.md");
    let mut state = fnav(base.clone(), vec![entry(&base, "notes.md")]);
    state.selected.select(path.clone());
    state.properties = Some(PropertiesPanel {
        path: path.clone(),
        properties: Ok(properties_for(
            path,
            "notes.md",
            EntryKind::File,
            1536,
            Some(0o640),
        )),
        contents: None,
    });
    let mut rt = runtime_at(state, (520.0, 400.0));
    rt.settle_all();
    rt.frame(0.0);

    let panel = rt.presented("properties-panel").expect("the panel").0;
    assert!(panel[0] >= -0.5 && panel[1] >= -0.5, "{panel:?}");
    assert!(panel[0] + panel[2] <= 520.5, "{panel:?}");
    assert!(panel[1] + panel[3] <= 400.5, "{panel:?}");
    assert!((panel[2] - 288.0).abs() <= 0.5, "{panel:?}");

    let row = rt.presented("entry-notes.md").expect("the list row").0;
    assert!(row[2] > 20.0, "{row:?}");
    assert!(row[0] + row[2] <= panel[0] + 0.5, "{row:?} vs {panel:?}");

    let close = rt.presented("properties-close").expect("close").0;
    let open = rt.presented("properties-open").expect("open").0;
    let copy = rt.presented("properties-copy-path").expect("copy").0;
    for rect in [close, open, copy] {
        assert!(
            rect[0] >= panel[0] - 0.5
                && rect[0] + rect[2] <= panel[0] + panel[2] + 0.5
                && rect[1] >= panel[1] - 0.5
                && rect[1] + rect[3] <= panel[1] + panel[3] + 0.5,
            "{rect:?} inside {panel:?}"
        );
    }
    let body = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("properties-body"))
        .expect("the scrolling body");
    assert!(body.scroll_axes[1], "the body scrolls vertically");

    for element in rt.elements() {
        if element
            .path
            .split('/')
            .any(|segment| segment == "properties-panel")
        {
            let [x, _, w, _] = element.rect;
            assert!(
                x >= panel[0] - 0.5 && x + w <= panel[0] + panel[2] + 0.5,
                "{} {:?} overflows the panel horizontally: {:?}",
                element.path,
                element.key,
                element.rect
            );
        }
    }
}

#[test]
fn an_open_panel_follows_the_selected_row_and_closes_when_selection_is_cleared() {
    let base = fixture("follow");
    let a = base.join("a.txt");
    let b = base.join("b.txt");
    std::fs::write(&a, b"a").unwrap();
    std::fs::write(&b, b"b").unwrap();
    let mut state = fnav_cached(
        base.clone(),
        vec![entry(&base, "a.txt"), entry(&base, "b.txt")],
    );
    state.selected.select(a.clone());
    show_properties(&mut state, &a);
    let mut rt = runtime(state);
    assert_eq!(panel_for(&rt.state).path, a);

    click(&mut rt, "entry-b.txt");
    let panel = panel_for(&rt.state);
    assert_eq!(panel.path, b);
    assert!(rt.find("properties-panel").is_some());

    rt.update(|s, _| s.selected.clear());
    rt.frame(0.0);
    assert!(rt.state.properties.is_none());
    assert!(rt.find("properties-panel").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn escape_closes_the_properties_panel_before_clearing_the_search() {
    let base = PathBuf::from("/corrodex/a");
    let path = base.join("a.txt");
    let mut state = fnav(base.clone(), vec![entry(&base, "a.txt")]);
    state.selected.select(path.clone());
    state.search.text = "a".into();
    state.hits = vec![entry(&base, "a.txt")];
    state.properties = Some(PropertiesPanel {
        path: path.clone(),
        properties: Ok(properties_for(
            path,
            "a.txt",
            EntryKind::File,
            1,
            Some(0o644),
        )),
        contents: None,
    });
    let mut rt = runtime(state);

    press(&mut rt, Key::Escape);
    assert!(rt.state.properties.is_none());
    assert_eq!(rt.state.search.text, "a");

    press(&mut rt, Key::Escape);
    assert!(rt.state.search.text.is_empty());
}

#[test]
fn properties_footer_opens_a_folder_and_copies_the_panel_path() {
    let base = fixture("footer");
    let folder = base.join("sub");
    std::fs::create_dir(&folder).unwrap();
    let mut state = fnav_cached(
        base.clone(),
        vec![Entry {
            dir: true,
            ..entry(&base, "sub")
        }],
    );
    state.selected.select(folder.clone());
    show_properties(&mut state, &folder);
    let mut rt = runtime(state);
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);

    click(&mut rt, "properties-copy-path");
    assert_eq!(
        clipboard.text().unwrap().as_str(),
        folder.display().to_string()
    );

    click(&mut rt, "properties-open");
    assert_eq!(rt.state.dir, folder);
    assert!(rt.state.properties.is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn utc_timestamps_format_epoch_known_dates_and_leap_days() {
    let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
    assert_eq!(format_utc(at(0)), "1970-01-01 00:00:00 UTC");
    assert_eq!(format_utc(at(1_700_000_000)), "2023-11-14 22:13:20 UTC");
    assert_eq!(format_utc(at(1_709_164_800)), "2024-02-29 00:00:00 UTC");
    assert_eq!(format_utc(at(951_782_400)), "2000-02-29 00:00:00 UTC");
}
