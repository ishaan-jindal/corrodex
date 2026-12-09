//! The bottom bar: item count or status, and the selected item's actions.

use rune::tok::{self, type_};
use rune::{El, Tx, el, row, text};

use crate::actions::{
    copy_selected, copy_selected_path, delete_selected, paste, rename_selected, selected_entry,
};
use crate::app::Fnav;
use crate::ui::theme::theme;

fn action_button(label: &'static str, f: impl Fn(&mut Fnav, &mut Tx) + 'static) -> El {
    let t = theme();
    el().h(22.0)
        .px(6.0)
        .radius(4.0)
        .center()
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(label)
        .child(text(label).font(type_::LABEL).color(t.text_secondary))
        .on_press_tx(f)
}

pub(crate) fn status_bar(s: &Fnav, t: tok::Theme) -> El {
    let left = if let Some(error) = &s.error {
        error.clone()
    } else if s.op_pending {
        "Working…".into()
    } else if s.loading {
        "Loading…".into()
    } else {
        let count = s.entries.len();
        let mut text = if count == 1 {
            "1 item".to_owned()
        } else {
            format!("{count} items")
        };
        if let Some(clip) = &s.clip {
            text.push_str(if clip.cut {
                " · 1 cut"
            } else {
                " · 1 copied"
            });
        }
        text
    };

    let mut actions = row().gap(4.0).center_y();
    if !s.op_pending {
        if selected_entry(s).is_some() {
            actions = actions
                .child(action_button("Rename", |s, _| rename_selected(s)))
                .child(action_button("Copy", |s, _| copy_selected(s, false)))
                .child(action_button("Cut", |s, _| copy_selected(s, true)))
                .child(action_button("Delete", |s, _| delete_selected(s)))
                .child(action_button("Copy path", |s, tx| {
                    copy_selected_path(s, tx)
                }));
        }
        if s.clip.is_some() {
            actions = actions.child(action_button("Paste", |s, _| paste(s)));
        }
    }

    row()
        .w_full()
        .h(26.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .child(
            text(left)
                .font(type_::LABEL)
                .color(if s.error.is_some() {
                    t.text
                } else {
                    t.text_secondary
                })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(actions)
}
