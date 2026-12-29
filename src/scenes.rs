//! Snapshot scenes and the seeded demo history they use.

use std::collections::HashMap;
use std::path::PathBuf;

use rune::Chord;

use crate::app::{Fnav, SettingsTab, SettingsView, SizeState, apply_listing, home};
use crate::files::{self, FolderActivity};
use crate::history::{FolderHistory, History, now_secs};
use crate::keymap::Action;
use crate::navigation::Page;

const DEMO_DAY: u64 = 86_400;

fn demo_events(now: u64, bars: &[u32; 14]) -> Vec<u64> {
    let mut events = Vec::new();
    for (index, count) in bars.iter().enumerate() {
        let days_ago = (13 - index) as u64;
        for step in 0..*count {
            let offset = if days_ago == 0 {
                60 + step as u64 * 90
            } else {
                600 + step as u64 * 600
            };
            events.push(now.saturating_sub(days_ago * DEMO_DAY + offset));
        }
    }
    events.sort_unstable();
    if events.len() > crate::history::MAX_EVENTS {
        events.drain(..events.len() - crate::history::MAX_EVENTS);
    }
    events
}

fn demo_folder(
    now: u64,
    path: PathBuf,
    visits: u32,
    age_secs: u64,
    bars: &[u32; 14],
) -> FolderHistory {
    FolderHistory {
        path,
        visits,
        last_visit: now.saturating_sub(age_secs),
        events: demo_events(now, bars),
    }
}

fn seed_demo_history(s: &mut Fnav) {
    let now = now_secs();
    let home = home();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let downloads = home.join("Downloads");
    let dev = home.join("Dev");
    let documents = home.join("Documents");
    let desktop = home.join("Desktop");
    let nested = repo.join("src");

    let folders = vec![
        demo_folder(
            now,
            repo.clone(),
            48,
            180,
            &[1, 1, 2, 2, 2, 3, 2, 1, 2, 3, 4, 5, 6, 7],
        ),
        demo_folder(
            now,
            downloads.clone(),
            31,
            3_600,
            &[1, 2, 2, 3, 2, 3, 1, 1, 2, 2, 3, 2, 3, 1],
        ),
        demo_folder(
            now,
            dev.clone(),
            22,
            7_200,
            &[1, 2, 2, 3, 2, 2, 2, 1, 1, 1, 2, 1, 1, 1],
        ),
        demo_folder(
            now,
            documents.clone(),
            17,
            26 * 3_600,
            &[1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 2, 1, 2, 2],
        ),
        demo_folder(
            now,
            desktop.clone(),
            9,
            30 * 3_600,
            &[1, 1, 0, 0, 1, 0, 1, 1, 1, 0, 0, 1, 0, 1],
        ),
        demo_folder(
            now,
            nested.clone(),
            7,
            4 * DEMO_DAY,
            &[0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1],
        ),
    ];
    s.history = History { folders };
    s.history_revision = s.history_revision.wrapping_add(1);
    s.pinned = vec![repo.clone(), dev.clone()];
    s.suggestion_dismissed = false;

    let activity = |path: PathBuf, changed: &[&str], new: &[&str]| {
        (
            path.clone(),
            FolderActivity {
                path,
                changed: changed.iter().map(|name| (*name).to_owned()).collect(),
                new: new.iter().map(|name| (*name).to_owned()).collect(),
                error: None,
            },
        )
    };
    s.activity_items = HashMap::from([
        activity(repo, &["src/main.rs", "src/ui/theme.rs", "AGENTS.md"], &[]),
        activity(downloads, &["report.md", "model.py"], &[]),
        activity(dev, &[], &[]),
        activity(
            documents,
            &[],
            &["syllabus.pdf", "shot.png", "notes.txt", "budget.csv"],
        ),
        activity(desktop, &[], &[]),
        activity(nested, &["README.md"], &[]),
    ]);
}

fn scene_workspace(s: &mut Fnav) {
    s.dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    s.page = Page::Folder;
    s.address.text = s.dir.display().to_string();
    apply_listing(s, files::scan_sorted(s.dir.clone(), s.show_hidden, &s.sort));
    if let Some(first) = s.entries.first() {
        s.selected.select(first.path.clone());
    }

    // The snapshot's size column: one demo count, no walking; the rows still click through.
    if let Some(entry) = s.entries.iter().find(|entry| entry.dir) {
        s.sizes.insert(
            entry.path.clone(),
            SizeState {
                items: 12,
                bytes: 148 * 1024,
                failed: false,
            },
        );
    }
    seed_demo_history(s);
}

pub(crate) fn scene_files(s: &mut Fnav) {
    scene_workspace(s);
}

pub(crate) fn scene_recent(s: &mut Fnav) {
    scene_workspace(s);
    s.page = Page::Recent;
    s.search.clear();
}

pub(crate) fn scene_frequent(s: &mut Fnav) {
    scene_workspace(s);
    s.page = Page::Frequent;
    s.search.clear();
}

pub(crate) fn scene_help(s: &mut Fnav) {
    scene_files(s);
    s.help_open = true;
}

pub(crate) fn scene_settings(s: &mut Fnav) {
    scene_files(s);
    s.show_hidden = true;
    s.settings = Some(SettingsView::default());
}

pub(crate) fn scene_keybindings(s: &mut Fnav) {
    scene_files(s);
    // The mockup's conflict: two actions on the same chord, each row naming the other.
    s.keymap.set(
        Action::Pin,
        vec![Chord::parse("mod+shift+c").expect("chord")],
    );
    s.settings = Some(SettingsView {
        tab: SettingsTab::Keybindings,
        ..SettingsView::default()
    });
}
