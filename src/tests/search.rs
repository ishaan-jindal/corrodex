use super::*;

#[test]
fn a_search_clears_a_selection_it_hides() {
    let dir = PathBuf::from("/corrodex/a");
    let entries = || vec![entry(&dir, "alpha.txt"), entry(&dir, "beta.txt")];

    // The selected entry is still among the hits: the selection stays.
    let mut state = fnav(dir.clone(), entries());
    state.selected.select(dir.join("beta.txt"));
    state.search.text = "be".into();
    state.hits = vec![entry(&dir, "beta.txt")];
    let rt = runtime(state);
    assert_eq!(
        rt.state.selected.lead(),
        Some(dir.join("beta.txt").as_path())
    );

    // The query no longer matches it: the selection is dropped.
    let mut state = fnav(dir.clone(), entries());
    state.selected.select(dir.join("alpha.txt"));
    state.search.text = "be".into();
    state.hits = vec![entry(&dir, "beta.txt")];
    let rt = runtime(state);
    assert!(rt.state.selected.is_empty());
}

#[test]
fn a_landed_find_becomes_the_rows_while_the_query_is_set() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
    s.search.text = "b".into();
    assert!(s.rows().is_empty());

    assert!(land_find(&mut s, vec![entry(&dir, "sub/b.txt")]));
    assert_eq!(s.rows().len(), 1);
    assert_eq!(s.rows()[0].path, dir.join("sub/b.txt"));

    // Clearing the query brings the folder's own listing back.
    s.search.clear();
    assert_eq!(s.rows()[0].name, "a.txt");
}

#[test]
fn an_empty_query_stops_the_finder_and_drops_its_hits() {
    let dir = PathBuf::from("/corrodex/a");
    let mut s = fnav(dir.clone(), Vec::new());
    s.hits = vec![entry(&dir, "b.txt")];

    request_find(&mut s);

    assert!(s.hits.is_empty());
    assert!(!s.find.is_pending());
}

#[test]
fn escape_clears_the_search() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(dir, Vec::new());
    state.search.text = "alp".into();
    let mut rt = runtime(state);

    press(&mut rt, Key::Escape);

    assert!(rt.state.search.text.is_empty());
}

#[test]
fn cmd_f_focuses_the_search_field() {
    let dir = PathBuf::from("/corrodex/a");
    let mut rt = runtime(fnav(dir, Vec::new()));

    press(&mut rt, Key::Command('f'));

    assert!(rt.state.search.focused);
}

#[test]
fn typing_in_the_search_field_finds_and_escape_clears() {
    let dir = PathBuf::from("/corrodex/a");
    let mut state = fnav(
        dir.clone(),
        vec![entry(&dir, "alpha.txt"), entry(&dir, "beta.txt")],
    );
    state.search.focused = true;
    let mut rt = runtime(state);

    press(&mut rt, Key::Text("be".into()));

    assert_eq!(rt.state.search.text, "be");
    // While the field has text, the list shows the finder's hits, not the folder's entries.
    assert!(rt.state.rows().is_empty());

    // A landed hit renders under its path key, since names repeat across folders.
    rt.update(|s, _| {
        s.find.cancel();
        s.hits = vec![entry(&dir, "beta.txt")];
    });
    rt.frame(0.0);
    let key = format!("entry-{}", dir.join("beta.txt").display());
    assert!(rt.find(&key).is_some());
    assert!(rt.find("entry-alpha.txt").is_none());

    press(&mut rt, Key::Escape);
    assert!(rt.state.search.text.is_empty());
    assert!(!rt.state.search.focused);
    assert!(rt.find("entry-alpha.txt").is_some());
}

#[test]
fn an_empty_search_result_names_the_query_and_escape() {
    let mut s = fnav(PathBuf::from("/corrodex/a"), Vec::new());
    assert_eq!(empty_message(&s), "This folder is empty");

    s.search.text = "zzz".into();
    assert_eq!(empty_message(&s), "No matches for “zzz”. Esc to clear.");
}
