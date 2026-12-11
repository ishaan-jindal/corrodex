//! The bottom bar: item count or status, and the selected item's actions.

use rune::tok::{self, type_};
use rune::{El, Tx, row, text};

use crate::actions::{
    copy_selected, copy_selected_path, delete_selected, paste, rename_selected, selected_entry,
};
use crate::app::Fnav;
use crate::ui::icons;
use crate::ui::theme::theme;
use crate::ui::widgets::icon_button;

fn action_button(
    label: &'static str,
    glyph: &'static rune::Icon,
    f: impl Fn(&mut Fnav, &mut Tx) + 'static,
) -> El {
    icon_button(label, glyph, theme().text_secondary, f)
}

pub(crate) fn status_bar(s: &Fnav, t: tok::Theme) -> El {
    let left = if let Some(error) = &s.error {
        error.clone()
    } else if s.op_pending {
        "Working…".into()
    } else if s.loading {
        "Loading…".into()
    } else {
        let count = s.visible_indices().len();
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
                .child(action_button("Rename", &icons::RENAME, |s, _| {
                    rename_selected(s)
                }))
                .child(action_button("Copy", &icons::COPY, |s, _| {
                    copy_selected(s, false)
                }))
                .child(action_button("Cut", &icons::CUT, |s, _| {
                    copy_selected(s, true)
                }))
                .child(action_button("Delete", &icons::DELETE, |s, _| {
                    delete_selected(s)
                }))
                .child(action_button("Copy path", &icons::LINK, |s, tx| {
                    copy_selected_path(s, tx)
                }));
        }
        if s.clip.is_some() {
            actions = actions.child(action_button("Paste", &icons::PASTE, |s, _| paste(s)));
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
