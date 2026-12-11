//! The bottom bar: the item count and selection, and the selected item's actions.

use rune::{El, Span, rich, row};

use crate::actions::{
    copy_selected, delete_selected, is_pinned, pin_selected, rename_selected, selected_entry,
};
use crate::app::Fnav;
use crate::ui::icons;
use crate::ui::theme::{META, SECONDARY, STATUS_HEIGHT, TEXT};
use crate::ui::widgets::icon_button;

pub(crate) fn status_bar(s: &Fnav) -> El {
    let mut actions = row().gap(8.0).center_y();
    if !s.op_pending {
        if let Some(entry) = selected_entry(s) {
            actions = actions
                .child(icon_button(
                    "Rename",
                    &icons::PENCIL,
                    16.0,
                    SECONDARY,
                    |s, _| rename_selected(s),
                ))
                .child(icon_button(
                    "Copy",
                    &icons::COPY,
                    16.0,
                    SECONDARY,
                    |s, _| copy_selected(s, false),
                ))
                .child(icon_button(
                    "Cut",
                    &icons::SCISSORS,
                    16.0,
                    SECONDARY,
                    |s, _| copy_selected(s, true),
                ));
            if entry.dir {
                let pinned = is_pinned(s, &entry.path);
                actions = actions.child(icon_button(
                    if pinned {
                        "Unpin from sidebar"
                    } else {
                        "Pin to sidebar"
                    },
                    &icons::PIN,
                    16.0,
                    if pinned { TEXT } else { SECONDARY },
                    |s, _| pin_selected(s),
                ));
            }
            actions = actions.child(icon_button(
                "Delete",
                &icons::TRASH,
                16.0,
                SECONDARY,
                |s, _| delete_selected(s),
            ));
        }
    }

    let (line, spans) = status_text(s);
    row()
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
        )
        .child(actions)
}

/// The status line: the visible count, and the selection with its name picked out.
fn status_text(s: &Fnav) -> (String, Vec<Span>) {
    if let Some(error) = &s.error {
        return (error.clone(), Vec::new());
    }
    if s.op_pending {
        return ("Working…".into(), Vec::new());
    }
    if s.loading {
        return ("Loading…".into(), Vec::new());
    }
    let count = s.visible_indices().len();
    let mut line = if count == 1 {
        "1 item".to_owned()
    } else {
        format!("{count} items")
    };
    let mut spans = Vec::new();
    if let Some(entry) = selected_entry(s) {
        line.push_str(" · ");
        let start = line.len();
        line.push_str(&entry.name);
        spans.push(Span::new(start, line.len()).color(TEXT).weight(500.0));
        line.push_str(" selected");
    }
    (line, spans)
}
