//! The view layer, split by surface: chrome, list, menu and modal.

mod dialog;
pub(crate) mod icons;
mod list;
mod menu;
mod sidebar;
mod status;
mod theme;
mod toolbar;
mod widgets;

use rune::tok;
use rune::{Cx, El, col, el, row};

use crate::app::Fnav;

pub(crate) fn view(s: &Fnav, _: &mut Cx<Fnav>) -> El {
    let t = theme::theme();
    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .hover_motion_within(tok::motion::SNAPPY, tok::motion::SNAP_EXIT)
        // Rows and other handlers win; this catches the rest of the window.
        .on_secondary_press(menu::open_background)
        .child(toolbar::toolbar(s, t))
        .child(el().h(1.0).w_full().fill(t.separator))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(sidebar::sidebar(s, t))
                .child(el().w(1.0).h_full().fill(t.separator))
                .child(list::body(s, t)),
        )
        .child(el().h(1.0).w_full().fill(t.separator))
        .child(status::status_bar(s, t))
        .children(menu::menu_anchor(s))
        .children(menu::menu_scrim(s))
        .children(menu::context_menu(s, t))
        .children(dialog::prompt_scrim(s))
        .children(dialog::prompt_sheet(s, t))
}
