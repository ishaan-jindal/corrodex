//! The sidebar: places, pinned folders, and the recent or frequent list.

use std::path::{Path, PathBuf};

use rune::{Color, El, Icon, PointerPress, Tx, col, icon, row, text};

use crate::app::{Fnav, SidebarTab, navigate};
use crate::ui::icons;
use crate::ui::menu;
use crate::ui::theme::{
    MUTED, SECONDARY, SECTION, SIDEBAR, SIDEBAR_BG, SIDEBAR_ROW, SIDEBAR_SELECTED, SIDEBAR_WIDTH,
    TAB, TAB_ACTIVE, TEXT, theme,
};

pub(crate) fn sidebar(s: &Fnav) -> El {
    let places = s.places.iter().fold(col().w_full(), |list, (name, path)| {
        let glyph = place_icon(name);
        list.child(sidebar_row(
            format!("place-{name}"),
            name.clone(),
            glyph,
            &s.dir == path,
            path.clone(),
        ))
    });

    let pinned = s.pinned.iter().fold(col().w_full(), |list, path| {
        let target = path.clone();
        list.child(
            sidebar_row(
                format!("pin-{}", path.display()),
                name_of(path),
                &icons::PIN,
                &s.dir == path,
                path.clone(),
            )
            .on_secondary_press(move |s: &mut Fnav, p: PointerPress, tx: &mut Tx| {
                menu::open_pin(s, &target, p, tx)
            }),
        )
    });

    col()
        .w(SIDEBAR_WIDTH)
        .h_full()
        .fill(SIDEBAR_BG)
        .pt(16.0)
        .px(11.0)
        .child(section_label("PLACES"))
        .child(places.mt(6.0))
        .child(section_label("PINNED").mt(22.0))
        .child(pinned.mt(6.0))
        .child(tabs(s).mt(22.0))
        .child(entries(s).mt(6.0))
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
    key: String,
    label: String,
    glyph: &'static Icon,
    active: bool,
    target: PathBuf,
) -> El {
    let t = theme();
    row()
        .key(key)
        .w_full()
        .h(SIDEBAR_ROW)
        .px(10.0)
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
        .child(icon(glyph, 16.0).color(if active { TEXT } else { SECONDARY }))
        .child(
            text(label)
                .pl(11.0)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(SIDEBAR)
                .color(if active { TEXT } else { SECONDARY }),
        )
        .on_press(move |s: &mut Fnav| navigate(s, target.clone()))
}

fn tabs(s: &Fnav) -> El {
    row()
        .w_full()
        .h(15.0)
        .pl(10.0)
        .gap(10.0)
        .child(tab("Recent", SidebarTab::Recent, s.sidebar_tab))
        .child(tab("Frequent", SidebarTab::Frequent, s.sidebar_tab))
}

fn tab(label: &'static str, value: SidebarTab, current: SidebarTab) -> El {
    let active = value == current;
    text(label)
        .font(if active { TAB_ACTIVE } else { TAB })
        .color(if active { TEXT } else { MUTED })
        .role("button")
        .label(label)
        .on_press(move |s: &mut Fnav| s.sidebar_tab = value)
}

fn entries(s: &Fnav) -> El {
    match s.sidebar_tab {
        SidebarTab::Recent => s
            .recent
            .iter()
            .filter(|path| path.as_path() != s.dir)
            .take(5)
            .fold(col().w_full(), |list, path| {
                list.child(list_row("recent", s, path))
            }),
        SidebarTab::Frequent => {
            let mut ranked: Vec<(&PathBuf, u32)> = s
                .visits
                .iter()
                .filter(|(path, _)| path.as_path() != s.dir)
                .map(|(path, count)| (path, *count))
                .collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            ranked
                .into_iter()
                .take(5)
                .fold(col().w_full(), |list, (path, _)| {
                    list.child(list_row("frequent", s, path))
                })
        }
    }
}

fn list_row(prefix: &str, s: &Fnav, path: &Path) -> El {
    sidebar_row(
        format!("{prefix}-{}", path.display()),
        name_of(path),
        &icons::CLOCK,
        &s.dir == path,
        path.to_path_buf(),
    )
}
