//! The top bar: history, the address field, the filter, and folder actions.

use rune::{
    Align, Color, El, Key, KeyEvent, ScrollSpec, Side, Tx, col, el, icon, row, text, text_input,
};

use crate::actions::{
    accept_address_candidate, address_key, clear_search, copy_current_path, new_folder,
    open_settings, open_terminal, request_address_completion, submit_address, toggle_hidden,
    toggle_sidebar, up,
};
use crate::app::{Fnav, refresh, request_find};
use crate::files::AddressCandidate;
use crate::keymap::Action;
use crate::navigation::{Page, back, forward};
use crate::ui::icons;
use crate::ui::theme::{
    FIELD_BG, FIELD_BORDER, KEYCAP, MENU, MENU_BG, MENU_BORDER, MENU_HOVER, MENU_ICON, META, MUTED,
    ROW_SELECTED, SECONDARY, TEXT, TOOLBAR_HEIGHT, Width, theme,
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
                .child(if s.page == Page::Folder {
                    icon_button("Up", &icons::UP, 18.0, SECONDARY, |s, _| up(s))
                        .help(shortcut_help(s, "Up", Action::Parent))
                } else {
                    el().size(26.0, 26.0)
                        .center()
                        .dim(0.4)
                        .disabled(true)
                        .role("button")
                        .label("Up")
                        .help(shortcut_help(s, "Up", Action::Parent))
                        .child(icon(&icons::UP, 18.0).color(SECONDARY))
                }),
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
            .child({
                let mut actions = row().key("toolbar-actions").gap(12.0).center_y();
                if s.page == Page::Folder {
                    actions = actions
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
                        );
                }
                actions = actions.child(
                    icon_button("Refresh", &icons::ROTATE_CW, 16.0, SECONDARY, |s, _| {
                        refresh(s)
                    })
                    .help(shortcut_help(s, "Refresh", Action::Refresh)),
                );
                if s.page == Page::Folder {
                    actions = actions.child(
                        icon_button(
                            "Open terminal here",
                            &icons::TERMINAL,
                            16.0,
                            SECONDARY,
                            |s, _| open_terminal(s),
                        )
                        .help("Open terminal here"),
                    );
                }
                actions.child(
                    icon_button("Settings", &icons::SETTINGS, 16.0, SECONDARY, |s, _| {
                        open_settings(s)
                    })
                    .help(shortcut_help(s, "Settings", Action::Settings)),
                )
            });
    }
    bar
}

/// The editable path: the field chrome, the copy glyph at its right edge. On a history page
/// the same keyed box shows the page name read-only.
fn address_field(s: &Fnav, width: Width) -> El {
    if s.page != Page::Folder {
        let (label, glyph) = match s.page {
            Page::Recent => ("Recent", &icons::CLOCK),
            Page::Frequent => ("Frequent", &icons::TRENDING_UP),
            Page::Folder => unreachable!(),
        };
        return row()
            .key("address-field")
            .grow(1.0)
            .min_w(0.0)
            .h(34.0)
            .px(12.0)
            .gap(9.0)
            .center_y()
            .radius(8.0)
            .fill(FIELD_BG)
            .border(1.0, FIELD_BORDER)
            .child(icon(glyph, 16.0).color(SECONDARY))
            .child(
                text(label)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .font(crate::ui::theme::TAB_ACTIVE)
                    .color(crate::ui::theme::TEXT),
            );
    }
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
                .help("Address")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .color(crate::ui::theme::TEXT)
                .on_edit(|s: &mut Fnav| &mut s.address)
                .on_input_change(|s: &mut Fnav, _: &mut Tx| request_address_completion(s))
                .on_input_key(address_key)
                .on_submit(|s: &mut Fnav, _| submit_address(s)),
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

const ADDRESS_SUGGESTIONS_HEIGHT: f32 = 280.0;

pub(crate) fn address_suggestions(s: &Fnav, width: f32) -> Option<El> {
    if s.page != Page::Folder || !s.address.focused {
        return None;
    }
    let menu = s.address_menu.as_ref()?;
    if menu.candidates.is_empty() {
        return None;
    }
    let width = if width.is_finite() && width > 0.0 {
        width
    } else {
        240.0
    };
    let t = theme();
    let mut rows = col().key("address-suggestions-rows").w_full();
    for (index, candidate) in menu.candidates.iter().enumerate() {
        rows = rows.child(address_suggestion(candidate, index == menu.selected));
    }
    let list = col()
        .key("address-suggestions-list")
        .w_full()
        .shrink()
        .min_h(0.0)
        .max_h(ADDRESS_SUGGESTIONS_HEIGHT)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows);
    Some(
        col()
            .key("address-suggestions")
            .w(width)
            .padding(6.0)
            .radius(12.0)
            .fill(MENU_BG)
            .border(1.0, MENU_BORDER)
            .shadow(8.0, 24.0, t.shadow)
            .role("listbox")
            .label("Path suggestions")
            .preserve_focus_on_press(true)
            .anchored_fit("address-field", Side::Bottom, Align::Start, 6.0)
            .child(list),
    )
}

fn address_suggestion(candidate: &AddressCandidate, selected: bool) -> El {
    let t = theme();
    let name = candidate.name.clone();
    let glyph = if candidate.dir {
        &icons::FOLDER
    } else {
        icons::file(&candidate.name)
    };
    let chosen = candidate.clone();
    row()
        .key(format!("address-suggestion-{}", candidate.name))
        .w_full()
        .h(32.0)
        .px(10.0)
        .radius(8.0)
        .center_y()
        .fill(if selected {
            ROW_SELECTED
        } else {
            Color::TRANSPARENT
        })
        .hover(MENU_HOVER)
        .press(t.press)
        .role("option")
        .label(name.clone())
        .help(name.clone())
        .child(
            icon(glyph, 16.0)
                .mr(10.0)
                .color(if candidate.dir { TEXT } else { MENU_ICON }),
        )
        .child(
            text(name)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(MENU)
                .color(TEXT),
        )
        .on_press(move |s: &mut Fnav| accept_address_candidate(s, &chosen))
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
                .help("Search")
                .placeholder(
                    if s.page == Page::Folder {
                        "Search files…"
                    } else {
                        "Search folders…"
                    },
                    MUTED,
                )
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
