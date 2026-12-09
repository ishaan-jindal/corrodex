//! The top bar: navigation, the current path, and folder actions.

use rune::tok::{self, type_};
use rune::{El, row, text};

use crate::actions::{go_home, new_folder, toggle_hidden, up};
use crate::app::{Fnav, refresh};
use crate::ui::widgets::tool_button;

pub(crate) fn toolbar(s: &Fnav, t: tok::Theme) -> El {
    let hidden = tool_button(
        if s.show_hidden {
            "Hide hidden"
        } else {
            "Show hidden"
        },
        toggle_hidden,
    );
    row()
        .w_full()
        .h(46.0)
        .px(14.0)
        .gap(6.0)
        .center_y()
        .child(tool_button("Up", up))
        .child(tool_button("Home", go_home))
        .child(
            text(s.dir.display().to_string())
                .grow(1.0)
                .min_w(0.0)
                .truncate_head()
                .pl(6.0)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
        .child(tool_button("New folder", new_folder))
        .child(hidden)
        .child(tool_button("Refresh", refresh))
}
