//! The view layer, split by surface: chrome, list, menu and modal.

pub(crate) mod dialog;
pub(crate) mod icons;
pub(crate) mod list;
mod menu;
mod sidebar;
mod status;
mod theme;
mod toolbar;
mod widgets;

use rune::tok;
use rune::{Color, Cx, El, col, el, row};

use crate::app::Fnav;

pub(crate) fn view(s: &Fnav, _: &mut Cx<Fnav>) -> El {
    col()
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .hover_motion_within(tok::motion::SNAPPY, tok::motion::SNAP_EXIT)
        // Rows and other handlers win; this catches the rest of the window.
        .on_secondary_press(menu::open_background)
        .child(toolbar::toolbar(s))
        .child(el().h(1.0).w_full().fill(theme::SEPARATOR))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(sidebar::sidebar(s))
                .child(el().w(1.0).h_full().fill(theme::SIDEBAR_SEPARATOR))
                .child(list::body(s)),
        )
        .child(el().h(1.0).w_full().fill(theme::SEPARATOR))
        .child(status::status_bar(s))
        .children(menu::menu_anchor(s))
        .children(menu::menu_scrim(s))
        .children(menu::context_menu(s))
        .children(dialog::prompt_scrim(s))
        .children(dialog::prompt_sheet(s))
}
