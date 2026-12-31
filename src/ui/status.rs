//! The bottom bar: the item count and selection, and the selected item's actions.

use std::time::Duration;

use rune::{El, Span, el, icon, rich, row, text};

use crate::actions::{
    copy_selected, delete_selected, is_pinned, open_op_log, pin_selected, rename_selected,
};
use crate::app::{Fnav, cancel_op, toggle_properties};
use crate::files::{OpProgress, SortDir};
use crate::keymap::Action;
use crate::navigation::Page;
use crate::ui::icons;
use crate::ui::list::human_size;
use crate::ui::theme::{CANCEL_BORDER, META, MUTED, SECONDARY, STATUS_HEIGHT, TEXT, Width, theme};
use crate::ui::widgets::{clipboard_pill, icon_button, shortcut_help};

pub(crate) fn status_bar(s: &Fnav, width: Width) -> El {
    let (line, spans) = if s.op_pending || s.page == Page::Folder {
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
    if s.op_pending {
        return bar.child(cancel_button(s).ml(12.0));
    }
    if let Some(clip) = &s.clip {
        bar = bar.child(
            clipboard_pill(&icons::CLIPBOARD_PASTE, clip.status_summary())
                .key("clipboard-status")
                .ml(12.0),
        );
    }
    if !s.op_log.is_empty() {
        bar = bar.child(op_log_button(s).mr(8.0));
    }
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

fn cancel_button(s: &Fnav) -> El {
    let label = if s.op_cancelling {
        "Cancelling…"
    } else {
        "Cancel"
    };
    let button = el()
        .key("op-cancel")
        .h(28.0)
        .px(12.0)
        .radius(7.0)
        .center()
        .border(1.0, CANCEL_BORDER)
        .hover(theme().hover)
        .press(theme().press)
        .press_scale(0.97)
        .role("button")
        .label(label)
        .help(label)
        .child(
            text(label)
                .font(META)
                .color(if s.op_cancelling { MUTED } else { TEXT }),
        );
    if s.op_cancelling {
        button.disabled(true).dim(0.45)
    } else {
        button.on_press(|s: &mut Fnav| cancel_op(s))
    }
}

fn op_log_button(s: &Fnav) -> El {
    let count = s.op_log.len();
    let help = if count == 1 {
        "Operation log (1 error)".to_owned()
    } else {
        format!("Operation log ({count} errors)")
    };
    icon_button(
        "Operation log",
        &icons::TRIANGLE_ALERT,
        16.0,
        SECONDARY,
        |s, _| open_op_log(s),
    )
    .key("op-log")
    .help(help)
}

pub(crate) fn progress_text(progress: &OpProgress, cancelling: bool) -> String {
    let mut line = format!(
        "{} {}/{} items",
        progress.kind.label(),
        progress.items_done,
        progress.items_total
    );
    if progress.bytes_total > 0 {
        line.push_str(&format!(
            " · {} of {}",
            human_size(progress.bytes_done.min(progress.bytes_total), 1),
            human_size(progress.bytes_total, 1)
        ));
    }
    if let Some(percent) = progress_percent(progress) {
        line.push_str(&format!(" · {percent}%"));
        if let Some(eta) = progress_eta(progress) {
            line.push_str(&format!(" · {} left", format_eta(eta)));
        }
    }
    if cancelling {
        line.push_str(" · Cancelling…");
    }
    line
}

fn progress_percent(progress: &OpProgress) -> Option<u32> {
    let (done, total) = if progress.items_total > 0 {
        (progress.items_done, progress.items_total)
    } else if progress.bytes_total > 0 {
        (progress.bytes_done, progress.bytes_total)
    } else {
        return None;
    };
    Some((done.min(total) as u128 * 100 / total as u128) as u32)
}

fn progress_eta(progress: &OpProgress) -> Option<Duration> {
    if progress.elapsed.is_zero() {
        return None;
    }
    let (done, total) = if progress.bytes_total > 0 && progress.bytes_done > 0 {
        (progress.bytes_done, progress.bytes_total)
    } else if progress.items_total > 0 {
        (progress.items_done, progress.items_total)
    } else {
        return None;
    };
    if done == 0 || done >= total {
        return None;
    }
    let remaining = (total - done) as f64 / done as f64 * progress.elapsed.as_secs_f64();
    Some(Duration::from_secs_f64(remaining))
}

fn format_eta(duration: Duration) -> String {
    let secs = duration.as_secs_f64().ceil() as u64;
    if secs >= 3600 {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m {}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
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
    let properties_active = s
        .properties
        .as_ref()
        .is_some_and(|panel| panel.path == entry.path);
    actions = actions.child(
        icon_button(
            "Properties",
            &icons::INFO,
            16.0,
            if properties_active { TEXT } else { SECONDARY },
            |s, tx| {
                toggle_properties(s);
                tx.instant();
            },
        )
        .key("status-properties")
        .help("Properties · Hold Alt to toggle"),
    );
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
    if let Some(error) = s.active_error() {
        return (error.to_owned(), Vec::new());
    }
    if s.op_pending {
        let line = match &s.op_progress {
            Some(progress) => progress_text(progress, s.op_cancelling),
            None if s.op_cancelling => "Cancelling…".into(),
            None => "Working…".into(),
        };
        return (line, Vec::new());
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
