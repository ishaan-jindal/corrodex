//! The top bar: history, the address field, the filter, and folder actions.

use rune::{El, Key, KeyEvent, Tx, el, icon, row, text, text_input};

use crate::actions::{
    clear_search, copy_current_path, new_folder, open_settings, open_terminal, submit_address,
    toggle_hidden, toggle_sidebar, up,
};
use crate::app::{Fnav, back, forward, refresh, request_find};
use crate::keymap::Action;
use crate::ui::icons;
use crate::ui::theme::{
    FIELD_BG, FIELD_BORDER, KEYCAP, META, MUTED, SECONDARY, TOOLBAR_HEIGHT, Width,
};
use crate::ui::widgets::{icon_button, shortcut_help};

pub(crate) fn toolbar(s: &Fnav, width: Width) -> El {
    let mut bar = row()
        .w_full()
        .h(TOOLBAR_HEIGHT)
        .pl(18.0)
        .pr(18.0)
        .center_y()
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    icon_button(
                        "Toggle sidebar",
                        &icons::PANEL_LEFT,
                        18.0,
                        SECONDARY,
                        |s, _| toggle_sidebar(s),
                    )
                    .help(shortcut_help(
                        s,
                        "Toggle sidebar",
                        Action::ToggleSidebar,
                    )),
                )
                .child(
                    icon_button("Back", &icons::CHEVRON_LEFT, 18.0, SECONDARY, |s, _| {
                        back(s)
                    })
                    .help(shortcut_help(s, "Back", Action::Back)),
                )
                .child(
                    icon_button("Forward", &icons::CHEVRON_RIGHT, 18.0, SECONDARY, |s, _| {
                        forward(s)
                    })
                    .help(shortcut_help(s, "Forward", Action::Forward)),
                )
                .child(
                    icon_button("Up", &icons::UP, 18.0, SECONDARY, |s, _| up(s))
                        .help(shortcut_help(s, "Up", Action::Parent)),
                ),
        )
        .child(address_field(s, width).ml(15.0).mr(6.0));
    if width != Width::Tiny {
        bar = bar.child(search_field(s, width));
    }
    if width == Width::Large {
        bar = bar
            .child(
                el().w(1.0)
                    .h(24.0)
                    .fill(crate::ui::theme::SEPARATOR)
                    .ml(12.0)
                    .mr(16.0),
            )
            .child(
                row()
                    .key("toolbar-actions")
                    .gap(12.0)
                    .center_y()
                    .child(
                        icon_button(
                            "New folder",
                            &icons::FOLDER_PLUS,
                            16.0,
                            SECONDARY,
                            |s, _| new_folder(s),
                        )
                        .help(shortcut_help(
                            s,
                            "New folder",
                            Action::NewFolder,
                        )),
                    )
                    .child(
                        icon_button(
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
                            16.0,
                            SECONDARY,
                            |s, _| toggle_hidden(s),
                        )
                        .help(shortcut_help(
                            s,
                            "Show hidden",
                            Action::ToggleHidden,
                        )),
                    )
                    .child(
                        icon_button("Refresh", &icons::ROTATE_CW, 16.0, SECONDARY, |s, _| {
                            refresh(s)
                        })
                        .help(shortcut_help(
                            s,
                            "Refresh",
                            Action::Refresh,
                        )),
                    )
                    .child(
                        icon_button(
                            "Open terminal here",
                            &icons::TERMINAL,
                            16.0,
                            SECONDARY,
                            |s, _| open_terminal(s),
                        )
                        .help("Open terminal here"),
                    )
                    .child(
                        icon_button("Settings", &icons::SETTINGS, 16.0, SECONDARY, |s, _| {
                            open_settings(s)
                        })
                        .help(shortcut_help(
                            s,
                            "Settings",
                            Action::Settings,
                        )),
                    ),
            );
    }
    bar
}

/// The editable path: the field chrome, the copy glyph at its right edge.
fn address_field(s: &Fnav, width: Width) -> El {
    let mut field = row()
        .key("address-field")
        .grow(1.0)
        .min_w(0.0)
        .h(34.0)
        .pl(12.0)
        .pr(6.0)
        .center_y()
        .radius(8.0)
        .fill(FIELD_BG)
        .border(1.0, FIELD_BORDER)
        .child(
            text_input(&s.address, META)
                .key("address")
                .label("Address")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .color(crate::ui::theme::TEXT)
                .on_edit(|s: &mut Fnav| &mut s.address)
                .on_submit(|s: &mut Fnav, _| submit_address(s))
                // Escape puts the folder back; the field then drops focus itself.
                .on_input_key(|s: &mut Fnav, ev: &KeyEvent, _: &mut Tx| {
                    if ev.key == Key::Escape {
                        s.address.text = s.dir.display().to_string();
                    }
                    false
                }),
        );
    if width != Width::Tiny {
        field = field.child(
            icon_button("Copy path", &icons::COPY, 16.0, SECONDARY, |s, tx| {
                copy_current_path(s, tx)
            })
            .help(shortcut_help(s, "Copy path", Action::CopyPath)),
        );
    }
    field
}

/// The search: the search glyph, the field, and the slash keycap that focuses it.
fn search_field(s: &Fnav, width: Width) -> El {
    row()
        .w(if width == Width::Large { 210.0 } else { 160.0 })
        .h(34.0)
        .pl(15.0)
        .pr(12.0)
        .gap(7.0)
        .center_y()
        .radius(8.0)
        .fill(FIELD_BG)
        .border(1.0, FIELD_BORDER)
        .child(icon(&icons::SEARCH, 16.0).color(SECONDARY))
        .child(
            text_input(&s.search, META)
                .key("search")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .color(crate::ui::theme::TEXT)
                .label("Search")
                .placeholder("Search files…", MUTED)
                .on_edit(|s: &mut Fnav| &mut s.search)
                .on_input_change(|s: &mut Fnav, _: &mut Tx| request_find(s))
                // Escape clears the text; the field's own Escape then drops focus.
                .on_input_key(|s: &mut Fnav, ev: &KeyEvent, _: &mut Tx| {
                    if ev.key == Key::Escape {
                        clear_search(s);
                    }
                    false
                }),
        )
        .child(
            el().size(18.0, 18.0)
                .radius(4.0)
                .center()
                .border(1.0, FIELD_BORDER)
                .child(text("/").font(KEYCAP).color(MUTED)),
        )
}
