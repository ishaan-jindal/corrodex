//! The top bar: navigation, the current path, and folder actions.

use rune::tok::{self, type_};
use rune::{El, row, text};

use crate::actions::{new_folder, toggle_hidden, up};
use crate::app::{Fnav, refresh};
use crate::ui::icons;
use crate::ui::widgets::icon_button;

pub(crate) fn toolbar(s: &Fnav, t: tok::Theme) -> El {
    let hidden = icon_button(
        if s.show_hidden {
            "Hide hidden"
        } else {
            "Show hidden"
        },
        if s.show_hidden {
            &icons::EYE_OFF
        } else {
            &icons::EYE
        },
        t.text,
        |s, _| toggle_hidden(s),
    );
    row()
        .w_full()
        .h(46.0)
        .px(14.0)
        .gap(6.0)
        .center_y()
        .child(icon_button("Up", &icons::UP, t.text, |s, _| up(s)))
        .child(
            text(s.dir.display().to_string())
                .grow(1.0)
                .min_w(0.0)
                .truncate_head()
                .pl(6.0)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
        .child(icon_button(
            "New folder",
            &icons::NEW_FOLDER,
            t.text,
            |s, _| new_folder(s),
        ))
        .child(hidden)
        .child(icon_button("Refresh", &icons::REFRESH, t.text, |s, _| {
            refresh(s)
        }))
}
