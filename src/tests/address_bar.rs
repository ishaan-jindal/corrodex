use super::*;

#[test]
fn focusing_the_address_prefills_the_current_folder() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    s.address.text = "stale".into();

    focus_address(&mut s);

    assert!(s.address.focused);
    assert_eq!(s.address.text, dir.display().to_string());
    assert_eq!(
        (s.address.anchor, s.address.focus),
        (0, s.address.text.len())
    );
}

#[test]
fn typed_addresses_expand_tilde_and_resolve_against_the_current_folder() {
    let base = PathBuf::from("/corrodex/a");
    let home = PathBuf::from("/home/me");

    assert_eq!(resolve_path("~", &base, &home), home);
    assert_eq!(
        resolve_path(" ~/Downloads ", &base, &home),
        home.join("Downloads")
    );
    assert_eq!(resolve_path("sub/dir", &base, &home), base.join("sub/dir"));
    assert_eq!(resolve_path("/etc", &base, &home), PathBuf::from("/etc"));
    // Only a bare ~ or a ~/ prefix expands; ~user is an ordinary relative name.
    assert_eq!(resolve_path("~user/x", &base, &home), base.join("~user/x"));
}

#[test]
fn submitting_the_address_navigates_or_reports_the_error() {
    let base = std::env::temp_dir().join(format!("corrodex-address-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();

    let mut s = fnav(base.clone(), Vec::new());
    s.address.text = "sub".into();
    s.address.focused = true;
    submit_address(&mut s);
    assert_eq!(s.dir, std::fs::canonicalize(base.join("sub")).unwrap());
    assert!(!s.address.focused);

    let mut s = fnav(base.clone(), Vec::new());
    s.address.text = "nope".into();
    submit_address(&mut s);
    assert_eq!(s.dir, base);
    assert!(s.error.is_some());

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn address_enter_navigates_and_escape_cancels() {
    let base = std::env::temp_dir().join(format!("corrodex-address-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();
    let mut rt = runtime(fnav(base.clone(), Vec::new()));

    press(&mut rt, Key::Command('l'));
    assert!(rt.state.address.focused);
    assert_eq!(rt.state.address.text, base.display().to_string());

    rt.update(|s, _| s.address.text = "sub".into());
    press(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("sub")).unwrap()
    );
    assert!(!rt.state.address.focused);
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());

    press(&mut rt, Key::Command('l'));
    rt.update(|s, _| s.address.text = "nope".into());
    press(&mut rt, Key::Escape);
    assert!(!rt.state.address.focused);
    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("sub")).unwrap()
    );
    // Escape puts the folder back in the field.
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn typing_in_a_focused_address_field_shows_matching_suggestions() {
    let base = address_fixture("complete-typing");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    assert!(rt.state.address.focused);

    press(&mut rt, Key::Text("al".into()));
    assert_eq!(rt.state.address.text, "al");
    land_address_completion(&mut rt);

    assert!(rt.find("address-suggestions").is_some());
    let (field, _) = rt.presented("address-field").expect("address field");
    let (panel, _) = rt.presented("address-suggestions").expect("suggestions");
    assert!((panel[2] - field[2]).abs() <= 0.5, "{panel:?} vs {field:?}");
    assert!(panel[1] >= field[1] + field[3], "{panel:?} vs {field:?}");
    let alpha = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("address-suggestion-alpha"))
        .expect("alpha suggestion");
    assert_eq!(alpha.label.as_deref(), Some("alpha"));
    assert_eq!(alpha.role, "option");
    assert!(rt.find("address-suggestion-alpine").is_some());
    assert!(rt.find("address-suggestion-alpha.txt").is_some());
    let menu = rt.state.address_menu.as_ref().expect("address menu");
    let names: Vec<&str> = menu.candidates.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["alpha", "alpine", "alpha.txt"]);
    assert!(menu.candidates[0].dir);
    assert!(menu.candidates[1].dir);
    assert!(!menu.candidates[2].dir);
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn address_arrows_select_suggestions_and_tab_accepts_a_folder() {
    let base = address_fixture("complete-keys");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    let selected = |rt: &Runtime<Fnav>| rt.state.address_menu.as_ref().map(|menu| menu.selected);
    assert_eq!(selected(&rt), Some(0));

    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(1));
    press(&mut rt, Key::Up);
    assert_eq!(selected(&rt), Some(0));
    press(&mut rt, Key::Up);
    assert_eq!(selected(&rt), Some(2));
    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(0));
    press(&mut rt, Key::Down);
    assert_eq!(selected(&rt), Some(1));
    press(&mut rt, Key::Tab);

    assert_eq!(rt.state.address.text, "alpine/");
    assert!(rt.state.address.focused);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("address") && e.focused)
    );
    assert_eq!(
        (rt.state.address.anchor, rt.state.address.focus),
        (rt.state.address.text.len(), rt.state.address.text.len())
    );
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn clicking_an_address_suggestion_accepts_it_and_keeps_focus() {
    let base = address_fixture("complete-click");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);

    click(&mut rt, "address-suggestion-alpine");

    assert_eq!(rt.state.address.text, "alpine/");
    assert!(rt.state.address.focused);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("address") && e.focused)
    );
    assert_eq!(
        (rt.state.address.anchor, rt.state.address.focus),
        (rt.state.address.text.len(), rt.state.address.text.len())
    );
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn enter_on_a_half_typed_address_opens_the_selected_folder() {
    let base = address_fixture("complete-enter");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);

    press(&mut rt, Key::Down);
    press(&mut rt, Key::Enter);

    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("alpine")).unwrap()
    );
    assert!(!rt.state.address.focused);
    assert!(rt.state.address_menu.is_none());
    assert!(rt.state.error.is_none());
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn enter_on_a_selected_file_reports_not_a_folder() {
    let base = address_fixture("complete-file");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("alpha.".into()));
    land_address_completion(&mut rt);
    assert!(
        rt.state
            .address_menu
            .as_ref()
            .is_some_and(|menu| !menu.candidates[0].dir)
    );

    press(&mut rt, Key::Enter);

    assert_eq!(rt.state.dir, base);
    let error = rt.state.error.as_deref().expect("the error");
    assert!(error.contains("not a folder"), "{error}");
    assert!(
        error.contains(&base.join("alpha.txt").display().to_string()),
        "{error}"
    );
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn entering_an_exact_folder_path_still_navigates() {
    let base = address_fixture("complete-exact");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("beta".into()));
    land_address_completion(&mut rt);
    assert!(rt.state.address_menu.is_some());

    press(&mut rt, Key::Enter);

    assert_eq!(
        rt.state.dir,
        std::fs::canonicalize(base.join("beta")).unwrap()
    );
    assert!(!rt.state.address.focused);
    assert_eq!(rt.state.address.text, rt.state.dir.display().to_string());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn escape_restores_the_folder_path_and_clears_address_suggestions() {
    let base = address_fixture("complete-escape");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestions").is_some());

    press(&mut rt, Key::Escape);

    assert!(!rt.state.address.focused);
    assert_eq!(rt.state.address.text, base.display().to_string());
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn unfocusing_the_address_field_clears_suggestions() {
    let base = address_fixture("complete-unfocused");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestions").is_some());

    rt.update(|s, _| s.address.focused = false);
    rt.frame(0.0);

    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn changing_or_whitespace_address_input_leaves_no_stale_suggestions() {
    let base = address_fixture("complete-stale");
    let mut rt = runtime(fnav(base.clone(), Vec::new()));
    press(&mut rt, Key::Command('l'));
    press(&mut rt, Key::Text("al".into()));
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestion-alpha").is_some());

    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("be".into()));
    assert!(
        !rt.state
            .address_menu
            .as_ref()
            .is_some_and(|menu| menu.candidates.iter().any(|c| c.name == "alpha"))
    );
    land_address_completion(&mut rt);
    assert!(rt.find("address-suggestion-beta").is_some());
    assert!(rt.find("address-suggestion-alpha").is_none());

    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("   ".into()));
    land_address_completion(&mut rt);
    assert!(rt.state.address_menu.is_none());
    assert!(rt.find("address-suggestions").is_none());
    std::fs::remove_dir_all(base).unwrap();
}
