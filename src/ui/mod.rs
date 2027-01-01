//! The view layer, split by surface: chrome, list, menu and modal.

pub(crate) mod dialog;
mod frequent;
mod help;
mod history;
pub(crate) mod icons;
pub(crate) mod list;
mod menu;
pub(crate) mod properties;
mod recent;
mod settings;
mod sidebar;
pub(crate) mod status;
mod theme;
mod toolbar;
mod widgets;

use rune::tok;
use rune::{Color, Cx, El, col, el, row};

use crate::app::Fnav;
use crate::navigation::Page;

pub(crate) fn view(s: &Fnav, cx: &mut Cx<Fnav>) -> El {
    // The user's UI scale, as a browser's page zoom; 0 is the derived default, unzoomed.
    cx.zoom(if s.ui_percent == 0 {
        1.0
    } else {
        s.ui_percent as f32 / 100.0
    });
    // One width read per frame: every surface adapts to the same band, and the sidebar's
    // shape follows the real window. Until the first layout lands, assume full.
    let points = cx
        .layout_with("root", |rect| rect[2])
        .unwrap_or(theme::SIDEBAR_BREAKPOINT);
    let address_width = cx
        .layout_with("address-field", |rect| rect[2])
        .filter(|width| width.is_finite() && *width > 0.0)
        .unwrap_or(240.0);
    let width = theme::Width::of(points);
    let mode = sidebar::sidebar_mode(s.sidebar_prefers_full, points);
    let mut main = row().w_full().grow(1.0).min_h(0.0);
    if mode != sidebar::SidebarMode::Hidden {
        main = main.child(sidebar::sidebar(s, mode)).child(
            el().key("sidebar-separator")
                .w(1.0)
                .h_full()
                .fill(theme::SIDEBAR_SEPARATOR),
        );
    }
    main = main.child(match s.page {
        Page::Folder => list::body(s, width),
        Page::Recent => recent::recent_page(s, width),
        Page::Frequent => frequent::frequent_page(s, width),
    });
    if let Some(panel) = properties::panel(s) {
        main = main
            .child(
                el().key("properties-separator")
                    .w(1.0)
                    .h_full()
                    .fill(theme::SIDEBAR_SEPARATOR),
            )
            .child(panel);
    }
    col()
        .key("root")
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .hover_motion_within(tok::motion::SNAPPY, tok::motion::SNAP_EXIT)
        // Rows and other handlers win; this catches the rest of the window.
        .on_secondary_press(menu::open_background)
        .child(toolbar::toolbar(s, width))
        .child(el().h(1.0).w_full().fill(theme::SEPARATOR))
        .child(main)
        .child(el().h(1.0).w_full().fill(theme::SEPARATOR))
        .child(status::status_bar(s, width))
        .children(toolbar::address_suggestions(s, address_width))
        .children(menu::menu_anchor(s))
        .children(menu::menu_scrim(s))
        .children(menu::context_menu(s))
        .children(menu::links_submenu(s))
        .children(menu::sort_submenu(s))
        .children(settings::settings_scrim(s))
        .children(settings::settings_sheet(s))
        .children(dialog::prompt_scrim(s))
        .children(dialog::prompt_sheet(s, width))
        .children(help::help_scrim(s))
        .children(help::help_sheet(s, width))
}
