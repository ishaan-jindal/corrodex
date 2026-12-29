//! The bottom bar: the item count and selection, and the selected item's actions.

use rune::{El, Span, icon, rich, row, text};

use crate::actions::{copy_selected, delete_selected, is_pinned, pin_selected, rename_selected};
use crate::app::Fnav;
use crate::files::SortDir;
use crate::keymap::Action;
use crate::navigation::Page;
use crate::ui::icons;
use crate::ui::list::human_size;
use crate::ui::theme::{META, MUTED, SECONDARY, STATUS_HEIGHT, TEXT, Width};
use crate::ui::widgets::{icon_button, shortcut_help};

pub(crate) fn status_bar(s: &Fnav, width: Width) -> El {
    let (line, spans) = if s.page == Page::Folder {
        status_text(s)
    } else {
        (page_status_text(s), Vec::new())
    };
    let mut bar = row()
        .w_full()
        .h(STATUS_HEIGHT)
        .pl(25.5)
        .pr(18.0)
        .center_y()
        .child(
            rich(line, spans)
                .font(META)
                .color(SECONDARY)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if s.page != Page::Folder {
        if width >= Width::Medium {
            bar = bar.child(page_hint(s).ml(12.0).truncate());
        }
        return bar;
    }
    if width >= Width::Medium {
        bar = bar.child(sort_indicator(s).mr(12.0)).child(actions(s));
    }
    bar
}

fn page_status_text(s: &Fnav) -> String {
    match s.page {
        Page::Recent => {
            let count = s.history.recent().len();
            if count == 1 {
                "1 recent folder".into()
            } else {
                format!("{count} recent folders")
            }
        }
        Page::Frequent => {
            let count = s.history.frequent().len();
            if count == 1 {
                "1 frequent folder".into()
            } else {
                format!("{count} frequent folders")
            }
        }
        Page::Folder => String::new(),
    }
}

fn page_hint(s: &Fnav) -> El {
    let hint = match s.page {
        Page::Recent => "\"Changed\" compares file times with your last visit",
        Page::Frequent => "Ranked by visits, then most recent · chips open your usual subfolders",
        Page::Folder => "",
    };
    text(hint).font(META).color(MUTED)
}

fn actions(s: &Fnav) -> El {
    let mut actions = row().key("status-actions").gap(8.0).center_y();
    if s.op_pending {
        return actions;
    }
    let Some(entry) = s.selected_entry() else {
        return actions;
    };
    actions = actions
        .child(
            icon_button("Rename", &icons::PENCIL, 16.0, SECONDARY, |s, _| {
                rename_selected(s)
            })
            .help(shortcut_help(s, "Rename", Action::Rename)),
        )
        .child(
            icon_button("Copy", &icons::COPY, 16.0, SECONDARY, |s, _| {
                copy_selected(s, false)
            })
            .help(shortcut_help(s, "Copy", Action::Copy)),
        )
        .child(
            icon_button("Cut", &icons::SCISSORS, 16.0, SECONDARY, |s, _| {
                copy_selected(s, true)
            })
            .help(shortcut_help(s, "Cut", Action::Cut)),
        );
    if entry.dir {
        let pinned = is_pinned(s, &entry.path);
        let label = if pinned {
            "Unpin from sidebar"
        } else {
            "Pin to sidebar"
        };
        actions = actions.child(
            icon_button(
                label,
                &icons::PIN,
                16.0,
                if pinned { TEXT } else { SECONDARY },
                |s, _| pin_selected(s),
            )
            .help(shortcut_help(s, label, Action::Pin)),
        );
    }
    actions.child(
        icon_button("Delete", &icons::TRASH, 16.0, SECONDARY, |s, _| {
            delete_selected(s)
        })
        .help(shortcut_help(s, "Delete", Action::Delete)),
    )
}

/// The active order, small: its key and a chevron for the direction.
fn sort_indicator(s: &Fnav) -> El {
    row()
        .key("status-sort")
        .gap(5.0)
        .center_y()
        .child(
            text(format!("Sorted by {}", s.sort.key.label()))
                .font(META)
                .color(MUTED),
        )
        .child(
            icon(
                if s.sort.dir == SortDir::Asc {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                12.0,
            )
            .color(MUTED),
        )
}

/// The status line: the visible count, and the selection with its name picked out.
fn status_text(s: &Fnav) -> (String, Vec<Span>) {
    if let Some(error) = &s.error {
        return (error.clone(), Vec::new());
    }
    if s.op_pending {
        return ("Working…".into(), Vec::new());
    }
    if s.loading && s.search.text.is_empty() {
        return ("Loading…".into(), Vec::new());
    }
    let count = s.rows().len();
    let mut line = match (count, s.search.text.is_empty()) {
        (1, false) => "1 result".to_owned(),
        (n, false) => format!("{n} results"),
        (1, true) => "1 item".to_owned(),
        (n, true) => format!("{n} items"),
    };
    let mut spans = Vec::new();
    match s.selected.len() {
        0 => {}
        1 => {
            if let Some(entry) = s.selected_entry() {
                line.push_str(" · ");
                let start = line.len();
                line.push_str(&entry.name);
                spans.push(Span::new(start, line.len()).color(TEXT).weight(500.0));
                line.push_str(" selected");
            }
        }
        count => {
            line.push_str(&format!(" · {count} items selected"));
            let bytes: u64 = s
                .selected_entries()
                .iter()
                .map(|entry| {
                    if entry.dir {
                        s.sizes.get(&entry.path).map_or(0, |state| state.bytes)
                    } else {
                        entry.size
                    }
                })
                .sum();
            if bytes > 0 {
                line.push_str(&format!(" · {}", human_size(bytes, 1)));
            }
        }
    }
    (line, spans)
}
