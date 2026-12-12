//! The context menu, its pointer anchor, and the click-away scrim.

use std::path::Path;

use rune::{
    Align, Color, El, Icon, PointerPress, Side, Transition, Tx, Vec2, col, el, icon, row, text,
};

use crate::actions::{
    copy_selected_path, delete_selected, is_pinned, new_folder, open_path, paste, rename_selected,
    toggle_hidden,
};
use crate::app::{Fnav, Menu, refresh, toggle_pin};
use crate::ui::icons;
use crate::ui::theme::{
    FIELD_BORDER, MENU, MENU_BG, MENU_BORDER, MENU_HOVER, MENU_ICON, MUTED, SHORTCUT, TEXT, theme,
};

/// Open the menu for a secondary press that no row or control claimed.
pub(crate) fn open_background(s: &mut Fnav, p: PointerPress, tx: &mut Tx) {
    s.menu = Some(Menu {
        target: None,
        pinned: false,
        x: p.x,
        y: p.y,
    });
    tx.instant();
}

/// Open the menu for a pinned sidebar row: it offers only unpinning.
pub(crate) fn open_pin(s: &mut Fnav, path: &Path, p: PointerPress, tx: &mut Tx) {
    s.menu = Some(Menu {
        target: Some(path.to_path_buf()),
        pinned: true,
        x: p.x,
        y: p.y,
    });
    tx.instant();
}

/// An out-of-flow zero-size element at the pointer; the menu anchors to it and Rune flips and
/// clamps the overlay to the window edges.
pub(crate) fn menu_anchor(s: &Fnav) -> Option<El> {
    let menu = s.menu.as_ref()?;
    Some(
        el().key("menu-anchor")
            .absolute(menu.x, menu.y)
            .size(0.0, 0.0)
            .a11y_hidden(),
    )
}

pub(crate) fn menu_scrim(s: &Fnav) -> Option<El> {
    s.menu.as_ref()?;
    Some(
        el().key("menu-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::TRANSPARENT)
            .a11y_hidden()
            .on_press_tx(|s: &mut Fnav, _: &mut Tx| s.menu = None)
            .on_secondary_press(|s: &mut Fnav, _, _: &mut Tx| s.menu = None),
    )
}

pub(crate) fn context_menu(s: &Fnav) -> Option<El> {
    let menu = s.menu.as_ref()?;
    let mut panel = col()
        .key("context")
        .w(220.0)
        .padding(6.0)
        .radius(12.0)
        .fill(MENU_BG)
        .border(1.0, MENU_BORDER)
        .shadow(8.0, 24.0, theme().shadow)
        .role("menu")
        .label(if menu.target.is_some() {
            "Actions"
        } else {
            "Folder actions"
        })
        .anchored("menu-anchor", Side::Bottom, Align::Start, 0.0)
        // A secondary press inside the panel must not reach the window's empty-space handler.
        .on_secondary_press(|_: &mut Fnav, _, _: &mut Tx| {})
        // Opens instantly (a press must land on it at once); closes toward its anchor.
        .transition(Transition::scale_anchor(0.96, Vec2::new(1.0, 0.0)));

    match &menu.target {
        Some(path) if menu.pinned => {
            let target = path.clone();
            panel = panel.child(menu_item(
                "menu-unpin",
                "Unpin from sidebar",
                &icons::PIN,
                None,
                move |s, _| toggle_pin(s, &target),
            ));
        }
        Some(path) => {
            let entry = s.entries.iter().find(|e| &e.path == path)?;
            let dir = entry.dir;
            let target = entry.path.clone();
            panel = panel.child(menu_item(
                "menu-open",
                "Open",
                &icons::FOLDER,
                Some("Enter"),
                move |s, _| open_path(s, &target),
            ));
            if dir {
                let target = entry.path.clone();
                let pinned = is_pinned(s, &target);
                panel = panel.child(menu_item(
                    "menu-pin",
                    if pinned {
                        "Unpin from sidebar"
                    } else {
                        "Pin to sidebar"
                    },
                    &icons::PIN,
                    None,
                    move |s, _| toggle_pin(s, &target),
                ));
            }
            panel = panel
                .child(separator())
                .child(menu_item(
                    "menu-rename",
                    "Rename",
                    &icons::PENCIL,
                    Some("F2"),
                    |s, _| rename_selected(s),
                ))
                .child(menu_item(
                    "menu-copy-path",
                    "Copy path",
                    &icons::COPY,
                    None,
                    |s, tx| copy_selected_path(s, tx),
                ))
                .child(separator())
                .child(menu_item(
                    "menu-delete",
                    "Delete",
                    &icons::TRASH,
                    Some("Del"),
                    |s, _| delete_selected(s),
                ));
        }
        None => {
            panel = panel.child(menu_item(
                "menu-new-folder",
                "New folder",
                &icons::FOLDER_PLUS,
                None,
                |s, _| new_folder(s),
            ));
            if s.clip.is_some() {
                panel = panel.child(menu_item(
                    "menu-paste",
                    "Paste",
                    &icons::CLIPBOARD_PASTE,
                    None,
                    |s, _| paste(s),
                ));
            }
            panel = panel
                .child(separator())
                .child(menu_item(
                    "menu-hidden",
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
                    None,
                    |s, _| toggle_hidden(s),
                ))
                .child(menu_item(
                    "menu-refresh",
                    "Refresh",
                    &icons::ROTATE_CW,
                    None,
                    |s, _| refresh(s),
                ));
        }
    }

    Some(panel)
}

fn separator() -> El {
    el().h(1.0).w_full().my(6.0).fill(FIELD_BORDER)
}

fn menu_item(
    key: &'static str,
    label: &'static str,
    glyph: &'static Icon,
    shortcut: Option<&'static str>,
    f: impl Fn(&mut Fnav, &mut Tx) + 'static,
) -> El {
    let t = theme();
    let mut item = row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .radius(8.0)
        .center_y()
        .fill(Color::TRANSPARENT)
        .hover(MENU_HOVER)
        .press(t.press)
        .role("menuitem")
        .label(label)
        .child(icon(glyph, 16.0).mr(10.0).color(MENU_ICON))
        .child(
            text(label)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(MENU)
                .color(TEXT),
        );
    if let Some(shortcut) = shortcut {
        item = item.child(text(shortcut).font(SHORTCUT).color(MUTED));
    }
    // No tx.instant(): the menu's exit scale/fade plays on close.
    item.on_press_tx(move |s: &mut Fnav, tx: &mut Tx| {
        s.menu = None;
        f(s, tx);
    })
}
