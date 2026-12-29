//! The context menu, its pointer anchor, and the click-away scrim.

use std::path::Path;

use rune::{
    Align, Color, El, Icon, PointerPress, Side, Transition, Tx, Vec2, col, el, icon, row, text,
};

use crate::actions::{
    copy_selected, copy_selected_path, create_link, delete_selected, is_pinned, new_folder,
    open_label, open_path, open_settings, open_terminal, open_with, paste, rename_selected,
    toggle_hidden,
};
use crate::app::{Fnav, Menu, MenuSubmenu, refresh, sort_by, toggle_folders_first, toggle_pin};
use crate::files::{LinkKind, SortDir, SortKey};
use crate::keymap::Action;
use crate::navigation::Page;
use crate::ui::icons;
use crate::ui::theme::{
    FIELD_BORDER, MENU, MENU_BG, MENU_BORDER, MENU_HOVER, MENU_ICON, MUTED, SHORTCUT, TEXT, theme,
};

/// Open the menu for a secondary press that no row or control claimed.
pub(crate) fn open_background(s: &mut Fnav, p: PointerPress, tx: &mut Tx) {
    if s.page != Page::Folder {
        return;
    }
    s.menu = Some(Menu {
        target: None,
        pinned: false,
        submenu: MenuSubmenu::None,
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
        submenu: MenuSubmenu::None,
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
            .on_background_press(|s: &mut Fnav| s.menu = None)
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
                true,
                move |s, _| toggle_pin(s, &target),
            ));
        }
        Some(path) => {
            let entry = s.rows().iter().find(|e| &e.path == path)?;
            let dir = entry.dir;
            let target = entry.path.clone();
            let open_with_target = target.clone();
            let open_text = if dir {
                "Open".to_owned()
            } else {
                open_label(s, &target)
            };
            let pinned = is_pinned(s, &target);
            let pin_target = target.clone();
            panel = panel
                .child(menu_item(
                    "menu-open",
                    open_text,
                    &icons::FOLDER,
                    shortcut(s, Action::Open),
                    true,
                    move |s, _| open_path(s, &target),
                ))
                .children((!dir).then(|| {
                    menu_item(
                        "menu-open-with",
                        "Open with…",
                        &icons::APP_WINDOW,
                        None,
                        true,
                        move |s, _| open_with(s, &open_with_target),
                    )
                }))
                .child(menu_item(
                    "menu-pin",
                    if pinned {
                        "Unpin from sidebar"
                    } else {
                        "Pin to sidebar"
                    },
                    &icons::PIN,
                    shortcut(s, Action::Pin),
                    dir,
                    move |s, _| toggle_pin(s, &pin_target),
                ))
                .child(separator())
                .child(menu_item(
                    "menu-rename",
                    "Rename",
                    &icons::PENCIL,
                    shortcut(s, Action::Rename),
                    true,
                    |s, _| rename_selected(s),
                ))
                .child(separator())
                .child(menu_item(
                    "menu-cut",
                    "Cut",
                    &icons::SCISSORS,
                    shortcut(s, Action::Cut),
                    true,
                    |s, _| copy_selected(s, true),
                ))
                .child(menu_item(
                    "menu-copy",
                    "Copy",
                    &icons::COPY,
                    shortcut(s, Action::Copy),
                    true,
                    |s, _| copy_selected(s, false),
                ))
                .child(menu_item(
                    "menu-copy-path",
                    "Copy path",
                    &icons::COPY,
                    shortcut(s, Action::CopyPath),
                    true,
                    |s, tx| copy_selected_path(s, tx),
                ))
                .child(submenu_item(
                    "menu-links",
                    "Links",
                    &icons::LINK,
                    menu.submenu == MenuSubmenu::Links,
                    MenuSubmenu::Links,
                ))
                .child(separator())
                .child(menu_item(
                    "menu-delete",
                    "Delete",
                    &icons::TRASH,
                    shortcut(s, Action::Delete),
                    true,
                    |s, _| delete_selected(s),
                ));
        }
        None => {
            panel = panel
                .child(menu_item(
                    "menu-new-folder",
                    "New folder",
                    &icons::FOLDER_PLUS,
                    shortcut(s, Action::NewFolder),
                    true,
                    |s, _| new_folder(s),
                ))
                .child(menu_item(
                    "menu-paste",
                    "Paste",
                    &icons::CLIPBOARD_PASTE,
                    shortcut(s, Action::Paste),
                    s.clip.is_some(),
                    |s, _| paste(s),
                ))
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
                    shortcut(s, Action::ToggleHidden),
                    true,
                    |s, _| toggle_hidden(s),
                ))
                .child(menu_item(
                    "menu-refresh",
                    "Refresh",
                    &icons::ROTATE_CW,
                    shortcut(s, Action::Refresh),
                    true,
                    |s, _| refresh(s),
                ))
                .child(menu_item(
                    "menu-terminal",
                    "Open terminal here",
                    &icons::TERMINAL,
                    None,
                    true,
                    |s, _| open_terminal(s),
                ))
                .child(separator())
                .child(submenu_item(
                    "menu-sort",
                    "Sort by",
                    &icons::SORT,
                    menu.submenu == MenuSubmenu::Sort,
                    MenuSubmenu::Sort,
                ));
        }
    }

    panel = panel.child(separator()).child(menu_item(
        "menu-settings",
        "Settings",
        &icons::SETTINGS,
        shortcut(s, Action::Settings),
        true,
        |s, _| open_settings(s),
    ));

    Some(panel)
}

pub(crate) fn links_submenu(s: &Fnav) -> Option<El> {
    let menu = s.menu.as_ref()?;
    if menu.submenu != MenuSubmenu::Links {
        return None;
    }
    let path = menu.target.as_ref()?;
    let entry = s.rows().iter().find(|entry| &entry.path == path)?;
    let dir = entry.dir;
    let target = entry.path.clone();
    let symbolic_target = target.clone();
    let panel = col()
        .key("context-links")
        .w(220.0)
        .padding(6.0)
        .radius(12.0)
        .fill(MENU_BG)
        .border(1.0, MENU_BORDER)
        .shadow(8.0, 24.0, theme().shadow)
        .role("menu")
        .label("Links")
        .anchored("menu-links", Side::Right, Align::Start, 4.0)
        .on_secondary_press(|_: &mut Fnav, _, _: &mut Tx| {})
        .transition(Transition::none())
        .child(menu_item(
            "menu-link-symbolic",
            "Create symbolic link",
            &icons::LINK,
            None,
            true,
            move |s, _| create_link(s, &symbolic_target, LinkKind::Symbolic),
        ))
        .child(menu_item(
            "menu-link-hard",
            "Create hard link",
            &icons::LINK_2,
            None,
            !dir,
            move |s, _| create_link(s, &target, LinkKind::Hard),
        ));
    Some(panel)
}

pub(crate) fn sort_submenu(s: &Fnav) -> Option<El> {
    let menu = s.menu.as_ref()?;
    if menu.submenu != MenuSubmenu::Sort || menu.target.is_some() {
        return None;
    }
    let panel = col()
        .key("context-sort")
        .w(220.0)
        .padding(6.0)
        .radius(12.0)
        .fill(MENU_BG)
        .border(1.0, MENU_BORDER)
        .shadow(8.0, 24.0, theme().shadow)
        .role("menu")
        .label("Sort by")
        .anchored("menu-sort", Side::Right, Align::Start, 4.0)
        .on_secondary_press(|_: &mut Fnav, _, _: &mut Tx| {})
        .transition(Transition::none())
        .child(choice_item(
            "menu-sort-name",
            "Name",
            s.sort.key == SortKey::Name,
            sort_state(s, SortKey::Name),
            |s, _| sort_by(s, SortKey::Name),
        ))
        .child(choice_item(
            "menu-sort-modified",
            "Modified",
            s.sort.key == SortKey::Modified,
            sort_state(s, SortKey::Modified),
            |s, _| sort_by(s, SortKey::Modified),
        ))
        .child(choice_item(
            "menu-sort-size",
            "Size",
            s.sort.key == SortKey::Size,
            sort_state(s, SortKey::Size),
            |s, _| sort_by(s, SortKey::Size),
        ))
        .child(choice_item(
            "menu-sort-created",
            "Created",
            s.sort.key == SortKey::Created,
            sort_state(s, SortKey::Created),
            |s, _| sort_by(s, SortKey::Created),
        ))
        .child(choice_item(
            "menu-sort-folders",
            "Folders first",
            s.sort.folders_first,
            Some(if s.sort.folders_first { "On" } else { "Off" }),
            |s, _| toggle_folders_first(s),
        ));
    Some(panel)
}

/// The keymap's label for an action as a menu shortcut, when it is bound.
fn shortcut(s: &Fnav, action: Action) -> Option<String> {
    let label = s.keymap.label(action);
    (!label.is_empty()).then_some(label)
}

fn separator() -> El {
    el().h(1.0).w_full().my(6.0).fill(FIELD_BORDER)
}

/// The direction shown beside the active sort key, if it is the active one.
fn sort_state(s: &Fnav, key: SortKey) -> Option<&'static str> {
    (s.sort.key == key).then(|| match s.sort.dir {
        SortDir::Asc => "Asc",
        SortDir::Desc => "Desc",
    })
}

/// A checked menu choice: a check slot, the label, and an optional state on the right.
fn choice_item(
    key: &'static str,
    label: &'static str,
    active: bool,
    state: Option<&'static str>,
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
        .role("menuitemcheckbox")
        .label(label)
        .help(label)
        .child(
            el().w(16.0)
                .mr(10.0)
                .center()
                .children(active.then(|| icon(&icons::CHECK, 14.0).color(MENU_ICON))),
        )
        .child(
            text(label)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(MENU)
                .color(TEXT),
        );
    if let Some(state) = state {
        item = item.child(text(state).font(SHORTCUT).color(MUTED));
    }
    item.on_press_tx(move |s: &mut Fnav, tx: &mut Tx| {
        s.menu = None;
        f(s, tx);
    })
}

fn submenu_item(
    key: &'static str,
    label: &'static str,
    glyph: &'static Icon,
    open: bool,
    target: MenuSubmenu,
) -> El {
    let t = theme();
    row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .radius(8.0)
        .center_y()
        .fill(if open { MENU_HOVER } else { Color::TRANSPARENT })
        .hover(MENU_HOVER)
        .press(t.press)
        .role("menuitem")
        .label(label)
        .help(label)
        .child(icon(glyph, 16.0).mr(10.0).color(MENU_ICON))
        .child(
            text(label)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(MENU)
                .color(TEXT),
        )
        .child(icon(&icons::CHEVRON_RIGHT, 14.0).color(MUTED))
        .on_hover_change(move |s: &mut Fnav, inside, tx: &mut Tx| {
            if inside {
                open_submenu(s, target, tx);
            }
        })
        .on_press_tx(move |s: &mut Fnav, tx: &mut Tx| open_submenu(s, target, tx))
}

fn open_submenu(s: &mut Fnav, target: MenuSubmenu, tx: &mut Tx) {
    if let Some(menu) = &mut s.menu
        && menu.submenu != target
    {
        menu.submenu = target;
        tx.instant();
    }
}

fn menu_item(
    key: &'static str,
    label: impl Into<String>,
    glyph: &'static Icon,
    shortcut: Option<String>,
    enabled: bool,
    f: impl Fn(&mut Fnav, &mut Tx) + 'static,
) -> El {
    let label = label.into();
    let mut item = row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .radius(8.0)
        .center_y()
        .fill(Color::TRANSPARENT)
        .role("menuitem")
        .label(label.clone())
        .help(label.clone())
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
    if enabled {
        // No tx.instant(): the menu's exit scale/fade plays on close.
        item.hover(MENU_HOVER)
            .press(theme().press)
            .on_press_tx(move |s: &mut Fnav, tx: &mut Tx| {
                s.menu = None;
                f(s, tx);
            })
    } else {
        item.disabled(true)
            .dim(0.45)
            .on_press_tx(|_: &mut Fnav, _: &mut Tx| {})
    }
}
