// Exhaustive round-trip probe for corrodex's src/settings.rs:
// for every generated Settings value, parse(render(s)) must equal s.
// The check script includes the real file as module `settings`.

mod settings {
    include!("settings_body.rs");
}

use settings::{Settings, Window};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn round_trip(what: &str, s: &Settings, failures: &mut u32) {
    let text = s.render();
    let (read, warnings) = Settings::parse(&text);
    if !warnings.is_empty() {
        println!("FAIL {what}: warnings {warnings:?}");
        *failures += 1;
    } else if &read != s {
        println!("FAIL {what}: read back {read:?} != {s:?}");
        *failures += 1;
    }
}

fn main() {
    // Every string up to length 3 over the characters the file format treats
    // specially, plus a control character, a non-ASCII letter and a digit.
    let alphabet = [
        'a', '"', '\\', '\n', '\t', '\r', '#', ',', '[', ']', '=', ' ', '\u{1}', 'é', '0',
    ];
    let mut strings: Vec<String> = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for s in &layer {
            for c in alphabet {
                let mut t = s.clone();
                t.push(c);
                next.push(t);
            }
        }
        strings.extend(next.iter().cloned());
        layer = next;
    }
    println!("{} generated strings", strings.len());

    let mut failures = 0;
    for text in &strings {
        let path = PathBuf::from(text);

        let mut s = Settings::default();
        s.pinned = vec![path.clone()];
        round_trip("pinned", &s, &mut failures);

        let mut s = Settings::default();
        s.pinned = vec![path.clone(), PathBuf::from("/x"), path.clone()];
        round_trip("pinned list", &s, &mut failures);

        let mut s = Settings::default();
        s.last_dir = Some(path.clone());
        round_trip("last_dir", &s, &mut failures);

        let mut s = Settings::default();
        s.visits = vec![(path.clone(), 7), (PathBuf::from("/y"), 0)];
        round_trip("visits", &s, &mut failures);

        let mut s = Settings::default();
        s.keys = BTreeMap::from([
            ("copy".to_owned(), vec![text.clone(), "mod+k".to_owned()]),
            ("paste".to_owned(), Vec::new()),
        ]);
        round_trip("keys", &s, &mut failures);
    }

    // The values the app actually holds for its enum-like fields and ranges.
    for percent in [80u32, 81, 100, 150, 200] {
        let mut s = Settings::default();
        s.ui_percent = percent;
        round_trip("ui_percent", &s, &mut failures);
    }
    let mut s = Settings::default();
    s.show_hidden = true;
    s.single_click = true;
    s.sort_by = "created".into();
    s.sort_descending = true;
    s.folders_first = false;
    s.restore_session = false;
    s.sidebar_tab = "frequent".into();
    s.window = Some(Window {
        x: -3,
        y: 4,
        width: 800,
        height: 600,
    });
    round_trip("every field", &s, &mut failures);

    // Non-UTF-8 paths, as a folder name can be on Unix.
    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        for bytes in [vec![0x66, 0x80], vec![0xff], vec![0x61, 0xfe, 0x62]] {
            let path = PathBuf::from(OsString::from_vec(bytes));
            let mut s = Settings::default();
            s.pinned = vec![path];
            round_trip("non-UTF-8 pinned", &s, &mut failures);
        }
    }

    println!("failures: {failures}");
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
