//! The context menu, its pointer anchor, and the click-away scrim.

use rune::tok::{self, type_};
use rune::{Align, Color, El, PointerPress, Side, Transition, Tx, Vec2, col, el, row, text};

use crate::actions::{
    copy_selected, copy_selected_path, delete_selected, new_folder, open_path, paste,
    rename_selected, toggle_hidden,
};
use crate::app::{Fnav, Menu, refresh};
use crate::ui::theme::theme;

/// Open the menu for a secondary press that no row or control claimed.
pub(crate) fn open_background(s: &mut Fnav, p: PointerPress, tx: &mut Tx) {
    s.menu = Some(Menu {
        target: None,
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

pub(crate) fn context_menu(s: &Fnav, t: tok::Theme) -> Option<El> {
    let menu = s.menu.as_ref()?;
    let mut panel = col()
        .key("context")
        .w(190.0)
        .padding(4.0)
        .gap(1.0)
        .radius(8.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .shadow(8.0, 24.0, t.shadow)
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
        Some(path) => {
            let entry = s.entries.iter().find(|e| &e.path == path)?;
            let target = entry.path.clone();
            panel = panel
                .child(menu_item("menu-open", "Open", move |s, _| {
                    open_path(s, &target)
                }))
                .child(menu_item("menu-rename", "Rename", |s, _| {
                    rename_selected(s)
                }))
                .child(el().h(1.0).w_full().my(4.0).fill(t.separator))
                .child(menu_item("menu-copy", "Copy", |s, _| {
                    copy_selected(s, false)
                }))
                .child(menu_item("menu-cut", "Cut", |s, _| copy_selected(s, true)));
            if s.clip.is_some() {
                panel = panel.child(menu_item("menu-paste", "Paste", |s, _| paste(s)));
            }
            panel = panel
                .child(menu_item("menu-copy-path", "Copy path", |s, tx| {
                    copy_selected_path(s, tx)
                }))
                .child(el().h(1.0).w_full().my(4.0).fill(t.separator))
                .child(menu_item("menu-delete", "Delete", |s, _| {
                    delete_selected(s)
                }));
        }
        None => {
            panel = panel.child(menu_item("menu-new-folder", "New folder", |s, _| {
                new_folder(s)
            }));
            if s.clip.is_some() {
                panel = panel.child(menu_item("menu-paste", "Paste", |s, _| paste(s)));
            }
            panel = panel
                .child(el().h(1.0).w_full().my(4.0).fill(t.separator))
                .child(menu_item(
                    "menu-hidden",
                    if s.show_hidden {
                        "Hide hidden"
                    } else {
                        "Show hidden"
                    },
                    |s, _| toggle_hidden(s),
                ))
                .child(menu_item("menu-refresh", "Refresh", |s, _| refresh(s)));
        }
    }

    Some(panel)
}

fn menu_item(
    key: &'static str,
    label: &'static str,
    f: impl Fn(&mut Fnav, &mut Tx) + 'static,
) -> El {
    let t = theme();
    row()
        .key(key)
        .w_full()
        .h(28.0)
        .px(10.0)
        .radius(5.0)
        .center_y()
        .hover(t.hover)
        .press(t.press)
        .role("menuitem")
        .label(label)
        .child(text(label).font(type_::BODY).color(t.text))
        // No tx.instant(): the menu's exit scale/fade plays on close.
        .on_press_tx(move |s: &mut Fnav, tx: &mut Tx| {
            s.menu = None;
            f(s, tx);
        })
}
