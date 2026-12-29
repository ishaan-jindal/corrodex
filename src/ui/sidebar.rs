//! The sidebar: places, pinned folders, and the Recent/Frequent page switches.

use std::path::{Path, PathBuf};

use rune::{Color, El, Icon, PointerPress, ScrollSpec, Tx, col, icon, row, text};

use crate::app::Fnav;
use crate::navigation::{Page, navigate, open_page};
use crate::ui::icons;
use crate::ui::menu;
use crate::ui::theme::{
    MUTED, SECONDARY, SECTION, SIDEBAR, SIDEBAR_BG, SIDEBAR_BREAKPOINT, SIDEBAR_RAIL_WIDTH,
    SIDEBAR_ROW, SIDEBAR_SELECTED, SIDEBAR_WIDTH, TEXT, theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidebarMode {
    Full,
    Rail,
    Hidden,
}

pub(crate) fn sidebar_mode(prefers_full: bool, width: f32) -> SidebarMode {
    match (prefers_full, width >= SIDEBAR_BREAKPOINT) {
        (true, true) => SidebarMode::Full,
        (true, false) => SidebarMode::Rail,
        (false, true) => SidebarMode::Rail,
        (false, false) => SidebarMode::Hidden,
    }
}

pub(crate) fn sidebar(s: &Fnav, mode: SidebarMode) -> El {
    let rail = mode != SidebarMode::Full;
    let group = if rail { 10.0 } else { 6.0 };

    let places = s.places.iter().fold(col().w_full(), |list, (name, path)| {
        let glyph = place_icon(name);
        list.child(sidebar_row(
            rail,
            format!("place-{name}"),
            name.clone(),
            glyph,
            s.page == Page::Folder && &s.dir == path,
            path.clone(),
        ))
    });

    let pinned = s.pinned.iter().fold(col().w_full(), |list, path| {
        let target = path.clone();
        list.child(
            sidebar_row(
                rail,
                format!("pin-{}", path.display()),
                name_of(path),
                &icons::PIN,
                s.page == Page::Folder && &s.dir == path,
                path.clone(),
            )
            .on_secondary_press(move |s: &mut Fnav, p: PointerPress, tx: &mut Tx| {
                menu::open_pin(s, &target, p, tx)
            }),
        )
    });

    let mut panel = col()
        .key("sidebar")
        .w(if rail {
            SIDEBAR_RAIL_WIDTH
        } else {
            SIDEBAR_WIDTH
        })
        .h_full()
        .fill(SIDEBAR_BG)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .pt(16.0)
        .px(if rail { 8.0 } else { 11.0 });
    if !rail {
        panel = panel.child(section_label("PLACES"));
    }
    panel = panel.child(places.mt(group));
    if !rail {
        panel = panel.child(section_label("PINNED").mt(22.0));
    }
    panel = panel.child(pinned.mt(group));
    panel = panel.child(page_nav(s, rail).mt(18.0));
    panel
}

fn place_icon(name: &str) -> &'static Icon {
    match name {
        "Home" => &icons::HOUSE,
        "Downloads" => &icons::DOWNLOAD,
        "Documents" => &icons::FILE_TEXT,
        "Desktop" => &icons::MONITOR,
        "Root" => &icons::HARD_DRIVE,
        _ => &icons::FOLDER,
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn section_label(label: &'static str) -> El {
    text(label).h(14.0).pl(10.0).font(SECTION).color(MUTED)
}

fn sidebar_row(
    rail: bool,
    key: String,
    label: String,
    glyph: &'static Icon,
    active: bool,
    target: PathBuf,
) -> El {
    let t = theme();
    let mut item = row()
        .key(key)
        .w_full()
        .h(SIDEBAR_ROW)
        .radius(8.0)
        .center_y()
        .fill(if active {
            SIDEBAR_SELECTED
        } else {
            Color::TRANSPARENT
        })
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(label.clone())
        .help(label.clone())
        .child(icon(glyph, 16.0).color(if active { TEXT } else { SECONDARY }));
    item = if rail {
        item.justify_center()
    } else {
        item.px(10.0).child(
            text(label)
                .pl(11.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(SIDEBAR)
                .color(if active { TEXT } else { SECONDARY }),
        )
    };
    item.on_press(move |s: &mut Fnav| navigate(s, target.clone()))
}

fn page_nav(s: &Fnav, rail: bool) -> El {
    if rail {
        col()
            .w_full()
            .gap(4.0)
            .child(page_nav_button(
                true,
                "rail-recent",
                "Recent",
                &icons::CLOCK,
                s.page == Page::Recent,
                Page::Recent,
            ))
            .child(page_nav_button(
                true,
                "rail-frequent",
                "Frequent",
                &icons::TRENDING_UP,
                s.page == Page::Frequent,
                Page::Frequent,
            ))
    } else {
        col()
            .w_full()
            .gap(2.0)
            .child(page_nav_button(
                false,
                "nav-recent",
                "Recent",
                &icons::CLOCK,
                s.page == Page::Recent,
                Page::Recent,
            ))
            .child(page_nav_button(
                false,
                "nav-frequent",
                "Frequent",
                &icons::TRENDING_UP,
                s.page == Page::Frequent,
                Page::Frequent,
            ))
    }
}

fn page_nav_button(
    rail: bool,
    key: &'static str,
    label: &'static str,
    glyph: &'static Icon,
    active: bool,
    page: Page,
) -> El {
    let t = theme();
    let mut item = row()
        .key(key)
        .w_full()
        .h(SIDEBAR_ROW)
        .radius(8.0)
        .center_y()
        .fill(if active {
            SIDEBAR_SELECTED
        } else {
            Color::TRANSPARENT
        })
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(label)
        .help(label)
        .child(icon(glyph, 16.0).color(if active { TEXT } else { SECONDARY }));
    item = if rail {
        item.justify_center()
    } else {
        item.px(10.0).child(
            text(label)
                .pl(11.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(SIDEBAR)
                .color(if active { TEXT } else { SECONDARY }),
        )
    };
    item.on_press(move |s: &mut Fnav| open_page(s, page))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebar_mode_follows_the_window_width() {
        let cases = [
            (true, 1120.0, SidebarMode::Full),
            (true, 800.0, SidebarMode::Full),
            (true, 799.0, SidebarMode::Rail),
            (true, 520.0, SidebarMode::Rail),
            (false, 1120.0, SidebarMode::Rail),
            (false, 800.0, SidebarMode::Rail),
            (false, 799.0, SidebarMode::Hidden),
            (false, 520.0, SidebarMode::Hidden),
        ];
        for (prefers_full, width, want) in cases {
            assert_eq!(
                sidebar_mode(prefers_full, width),
                want,
                "prefers_full={prefers_full} width={width}"
            );
        }
    }
}
