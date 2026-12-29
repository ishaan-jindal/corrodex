// Exhaustive round-trip probe for corrodex's src/settings.rs:
// for every generated Settings value, parse(render(s)) must equal s.
// The check script includes the real files as modules `history` and `settings`.

mod history {
    include!("history_body.rs");
}

mod settings {
    include!("settings_body.rs");
}

use history::{FolderHistory, History};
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
        s.history = History {
            folders: vec![FolderHistory {
                path: path.clone(),
                visits: 7,
                last_visit: 1_700_000_000,
                events: vec![1_699_999_999, 1_700_000_000],
            }],
        };
        round_trip("history", &s, &mut failures);

        let mut s = Settings::default();
        s.history = History {
            folders: vec![
                FolderHistory {
                    path: path.clone(),
                    visits: 2,
                    last_visit: 100,
                    events: vec![50, 100],
                },
                FolderHistory {
                    path: PathBuf::from("/y"),
                    visits: 0,
                    last_visit: 0,
                    events: Vec::new(),
                },
            ],
        };
        round_trip("history list", &s, &mut failures);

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
    s.sidebar_expanded = false;
    s.pinned = vec![PathBuf::from("/pinned")];
    s.history = History {
        folders: vec![FolderHistory {
            path: PathBuf::from("/visited"),
            visits: 3,
            last_visit: 1_700_000_000,
            events: vec![1_699_999_999, 1_700_000_000],
        }],
    };
    s.last_dir = Some(PathBuf::from("/last"));
    s.restore_session = false;
    s.window = Some(Window {
        x: -3,
        y: 4,
        width: 800,
        height: 600,
    });
    s.keys = BTreeMap::from([("copy".to_owned(), vec!["mod+k".to_owned()])]);
    round_trip("every field", &s, &mut failures);

    check_legacy(&mut failures);
    check_file_io(&mut failures);

    // Non-UTF-8 paths, as a folder name can be on Unix.
    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        for bytes in [vec![0x66, 0x80], vec![0xff], vec![0x61, 0xfe, 0x62]] {
            let path = PathBuf::from(OsString::from_vec(bytes));
            let mut s = Settings::default();
            s.pinned = vec![path.clone()];
            round_trip("non-UTF-8 pinned", &s, &mut failures);

            let mut s = Settings::default();
            s.history = History {
                folders: vec![FolderHistory {
                    path: path.clone(),
                    visits: 1,
                    last_visit: 1,
                    events: vec![1],
                }],
            };
            round_trip("non-UTF-8 history", &s, &mut failures);

            let mut s = Settings::default();
            s.last_dir = Some(path);
            round_trip("non-UTF-8 last_dir", &s, &mut failures);
        }
    }

    println!("failures: {failures}");
    std::process::exit(if failures == 0 { 0 } else { 1 });
}

fn check_legacy(failures: &mut u32) {
    let text = "[sidebar]\nrecent = [\"/b\", \"/a\"]\nfrequent = [\"/a\", \"/c\"]\nfrequent_counts = [4, 2]\n";
    let (read, warnings) = Settings::parse(text);
    let expected = History {
        folders: vec![
            FolderHistory {
                path: PathBuf::from("/b"),
                visits: 1,
                last_visit: 0,
                events: Vec::new(),
            },
            FolderHistory {
                path: PathBuf::from("/a"),
                visits: 4,
                last_visit: 0,
                events: Vec::new(),
            },
            FolderHistory {
                path: PathBuf::from("/c"),
                visits: 2,
                last_visit: 0,
                events: Vec::new(),
            },
        ],
    };
    if !warnings.is_empty() || read.history != expected {
        println!(
            "FAIL legacy migration: warnings {warnings:?} history {:?}",
            read.history
        );
        *failures += 1;
    }

    let (bad, warnings) = Settings::parse(
        "[sidebar]\nrecent = [\"/b\", \"/a\"]\nfrequent = [\"/a\", \"/c\"]\nfrequent_counts = [4]\n",
    );
    if warnings.len() != 1 || bad.history.folders.len() != 2 {
        println!(
            "FAIL legacy count mismatch: warnings {warnings:?} history {:?}",
            bad.history
        );
        *failures += 1;
    }
}

fn check_file_io(failures: &mut u32) {
    let base = std::env::temp_dir().join(format!("corrodex-settings-probe-{}", std::process::id()));
    let path = base.join("nested/settings.toml");
    let mut settings = Settings::default();
    settings.show_hidden = true;
    settings.history = History {
        folders: vec![FolderHistory {
            path: PathBuf::from("/visited"),
            visits: 2,
            last_visit: 100,
            events: vec![50, 100],
        }],
    };
    settings.pinned = vec![PathBuf::from("/pinned")];
    if settings::save_to(&path, &settings).is_err() {
        println!("FAIL save_to returned an error");
        *failures += 1;
    }
    if path.with_extension("toml.tmp").exists() {
        println!("FAIL save_to left a temp file");
        *failures += 1;
    }
    let (read, warnings) = settings::load_from(&path);
    if !warnings.is_empty() || read != settings {
        println!("FAIL load_from: warnings {warnings:?} read {read:?}");
        *failures += 1;
    }
    let (missing, warnings) = settings::load_from(&base.join("missing.toml"));
    if !warnings.is_empty() || missing != Settings::default() {
        println!("FAIL load_from missing path: warnings {warnings:?}");
        *failures += 1;
    }
    let bad_path = base.join("bad.toml");
    let _ = std::fs::write(&bad_path, "[general]\nshow_hidden = maybe\n");
    let (bad, warnings) = settings::load_from(&bad_path);
    if warnings.len() != 1 || bad != Settings::default() {
        println!("FAIL load_from malformed file: warnings {warnings:?}");
        *failures += 1;
    }
    let _ = std::fs::remove_dir_all(base);
}
