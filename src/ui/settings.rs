//! The settings dialog: general preferences and the keybinding editor, as two pages of one
//! modal. Changes apply as they are made; there is no Save.

use rune::tok;
use rune::{Color, El, ScrollSpec, TextEdit, Transition, col, el, icon, row, text};

use crate::actions::toggle_hidden;
use crate::actions::{begin_capture, reset_action, reset_scale, scale_by, unbind_action};
use crate::app::{
    Fnav, Prompt, PromptKind, SettingsTab, SettingsView, SortDir, SortKey, resort, sort_by,
    toggle_folders_first,
};
use crate::keymap::Action;
use crate::ui::icons;
use crate::ui::theme::{
    DIALOG_BODY, DIALOG_TITLE, FIELD_BORDER, MENU_BG, MENU_BORDER, META, MUTED, SECONDARY,
    SEPARATOR, TEXT, WARNING, theme,
};
use crate::ui::widgets::{icon_button, keycap, outline_button, segmented, text_button, toggle};

/// The dimming layer, a sibling of the sheet so the two fades don't multiply.
pub(crate) fn settings_scrim(s: &Fnav) -> Option<El> {
    s.settings.as_ref()?;
    Some(
        el().key("settings-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.55))
            .a11y_hidden()
            .transition(Transition::opacity()),
    )
}

pub(crate) fn settings_sheet(s: &Fnav) -> Option<El> {
    let view = s.settings.as_ref()?;
    let sheet = col()
        .key("settings-sheet")
        .grow(1.0)
        .h_full()
        .max_w(720.0)
        .max_h(640.0)
        .radius(12.0)
        .fill(MENU_BG)
        .border(1.0, MENU_BORDER)
        .shadow(12.0, 32.0, theme().shadow)
        .role("dialog")
        .label("Settings")
        .modal(true, |s: &mut Fnav| s.settings = None)
        .transition(Transition::scale(0.97).springs(tok::motion::pair::GLIDE))
        .child(header(view))
        .child(rule())
        .child(body(s, view))
        .child(rule())
        .child(footer(view));
    // The margins the design draws: the sheet fills the window but for 12 points all around.
    Some(
        el().key("settings-layer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .padding(12.0)
            .justify_center()
            .center_y()
            .transition(Transition::none())
            .child(sheet),
    )
}

fn header(view: &SettingsView) -> El {
    row()
        .w_full()
        .h(60.0)
        .shrink()
        .px(20.0)
        .center_y()
        .child(text("Settings").font(DIALOG_TITLE).color(TEXT))
        .child(el().grow(1.0))
        .child(segmented(
            if view.tab == SettingsTab::General {
                0
            } else {
                1
            },
            &["General", "Keybindings"],
            set_tab,
        ))
        .child(
            icon_button("Close settings", &icons::CLOSE, 16.0, SECONDARY, |s, _| {
                s.settings = None
            })
            .ml(14.0),
        )
}

fn footer(view: &SettingsView) -> El {
    let hint = match view.tab {
        SettingsTab::General => "Changes apply immediately",
        SettingsTab::Keybindings => "Click the pencil, then press the new shortcut",
    };
    row()
        .w_full()
        .h(54.0)
        .shrink()
        .px(20.0)
        .center_y()
        .child(text(hint).font(META).color(MUTED).grow(1.0))
        .child(text_button("Reset all settings", true, confirm_reset))
}

fn body(s: &Fnav, view: &SettingsView) -> El {
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        // The fade says the page runs on under the footer.
        .scroll_edge_fade(24.0)
        .child(banners(s))
        .child(match view.tab {
            SettingsTab::General => general(s),
            SettingsTab::Keybindings => keybindings(s),
        })
}

fn banners(s: &Fnav) -> El {
    let mut block = col().w_full();
    for message in [&s.config_warning, &s.write_warning].into_iter().flatten() {
        block = block.child(banner(message));
    }
    block
}

fn banner(message: &str) -> El {
    row()
        .mx(20.0)
        .mt(12.0)
        .padding(12.0)
        .radius(8.0)
        .fill(WARNING.alpha(0.05))
        .border(1.0, WARNING.alpha(0.35))
        .child(icon(&icons::TRIANGLE_ALERT, 15.0).color(WARNING).mr(10.0))
        .child(text(message.to_owned()).font(META).color(WARNING).grow(1.0))
}

// ── General ─────────────────────────────────────────────────────────────────────────────────

fn general(s: &Fnav) -> El {
    col()
        .w_full()
        .child(setting_row(
            "Show hidden files",
            toggle("Show hidden files", s.show_hidden, toggle_hidden),
        ))
        .child(rule())
        .child(setting_row(
            "Folders first",
            toggle("Folders first", s.sort.folders_first, toggle_folders_first),
        ))
        .child(rule())
        .child(sort_row(s))
        .child(rule())
        .child(setting_row(
            "Open items with",
            segmented(
                if s.single_click { 0 } else { 1 },
                &["Single click", "Double click"],
                |s, index| s.single_click = index == 0,
            ),
        ))
        .child(rule())
        .child(scale_row(s))
        .child(rule())
        .child(setting_row(
            "Restore last session",
            toggle("Restore last session", s.restore_session, |s| {
                s.restore_session = !s.restore_session
            }),
        ))
}

fn sort_row(s: &Fnav) -> El {
    let open = s.settings.as_ref().is_some_and(|view| view.sort_open);
    let mut block = col().w_full().child(
        row()
            .w_full()
            .min_h(58.0)
            .px(20.0)
            .py(10.0)
            .center_y()
            .child(
                text("Sort by")
                    .grow(1.0)
                    .min_w(0.0)
                    .font(DIALOG_BODY)
                    .color(TEXT),
            )
            .child(
                row()
                    .gap(12.0)
                    .center_y()
                    .child(sort_select(s.sort.key, open))
                    .child(segmented(
                        if s.sort.dir == SortDir::Asc { 0 } else { 1 },
                        &["Asc", "Desc"],
                        set_sort_dir,
                    )),
            ),
    );
    if open {
        for key in [
            SortKey::Name,
            SortKey::Modified,
            SortKey::Size,
            SortKey::Created,
        ] {
            block = block.child(sort_choice(s, key));
        }
    }
    block
}

fn sort_select(key: SortKey, open: bool) -> El {
    row()
        .h(32.0)
        .px(12.0)
        .radius(8.0)
        .gap(8.0)
        .center_y()
        .border(1.0, FIELD_BORDER)
        .hover(theme().hover)
        .press_scale(0.97)
        .role("button")
        .label("Sort key")
        .child(text(title(key.label())).font(META).color(TEXT))
        .child(
            icon(
                if open {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                14.0,
            )
            .color(SECONDARY),
        )
        .on_press(|s: &mut Fnav| {
            if let Some(view) = s.settings.as_mut() {
                view.sort_open = !view.sort_open;
            }
        })
}

fn sort_choice(s: &Fnav, key: SortKey) -> El {
    let active = s.sort.key == key;
    row()
        .w_full()
        .h(36.0)
        .px(20.0)
        .center_y()
        .hover(theme().hover)
        .role("menuitemcheckbox")
        .label(key.label())
        .child(
            el().w(16.0)
                .mr(10.0)
                .center()
                .children(active.then(|| icon(&icons::CHECK, 14.0).color(SECONDARY))),
        )
        .child(text(title(key.label())).grow(1.0).font(META).color(TEXT))
        .on_press(move |s: &mut Fnav| {
            sort_by(s, key);
            if let Some(view) = s.settings.as_mut() {
                view.sort_open = false;
            }
        })
}

fn scale_row(s: &Fnav) -> El {
    setting_row(
        "UI scale",
        row()
            .gap(10.0)
            .center_y()
            .child(outline_button("Smaller", &icons::MINUS, |s| {
                scale_by(s, -10)
            }))
            .child(
                row()
                    .w(44.0)
                    .justify_center()
                    .child(text(format!("{}%", s.ui_percent)).font(META).color(TEXT)),
            )
            .child(outline_button("Larger", &icons::PLUS, |s| scale_by(s, 10)))
            .child(text_button("Reset", s.ui_percent != 100, reset_scale)),
    )
}

// ── Keybindings ─────────────────────────────────────────────────────────────────────────────

fn keybindings(s: &Fnav) -> El {
    let mut list = col().w_full();
    for (index, action) in Action::ALL.iter().enumerate() {
        if index > 0 {
            list = list.child(rule());
        }
        list = list.child(binding_row(s, *action));
    }
    list
}

fn binding_row(s: &Fnav, action: Action) -> El {
    let view = s.settings.as_ref();
    let capturing = view.is_some_and(|view| view.capture == Some(action));
    let modified = s.keymap.is_modified(action);
    let mut head = row()
        .w_full()
        .min_h(56.0)
        .px(20.0)
        .py(10.0)
        .center_y()
        .child(
            text(action.label())
                .grow(1.0)
                .min_w(0.0)
                .font(DIALOG_BODY)
                .color(TEXT),
        );
    if capturing {
        head = head.child(capture_field());
    } else {
        let mut caps = row().gap(4.0).center_y();
        let chords = s.keymap.chords(action);
        if chords.is_empty() {
            caps = caps.child(text("Unbound").font(META).color(MUTED));
        }
        for chord in chords {
            for cap in chord.keycaps_on(rune::KeyPlatform::current()) {
                caps = caps.child(keycap(cap));
            }
        }
        head = head.child(caps).child(
            icon_button("Rebind", &icons::PENCIL, 14.0, SECONDARY, move |s, _| {
                begin_capture(s, action)
            })
            .ml(8.0),
        );
        if modified {
            head = head
                .child(icon_button(
                    "Unbind",
                    &icons::CLOSE,
                    14.0,
                    SECONDARY,
                    move |s, _| unbind_action(s, action),
                ))
                .child(icon_button(
                    "Reset shortcut",
                    &icons::ROTATE_CCW,
                    14.0,
                    SECONDARY,
                    move |s, _| reset_action(s, action),
                ));
        }
    }
    let mut block = col().w_full().child(head);
    if capturing {
        if let Some(error) = view.and_then(|view| view.capture_error.as_ref()) {
            block = block.child(warning_line(error));
        }
    }
    for other in s.keymap.conflicts(action) {
        block = block.child(warning_line(&format!("Also used by {}", other.label())));
    }
    block
}

fn capture_field() -> El {
    row()
        .h(36.0)
        .px(12.0)
        .radius(8.0)
        .gap(10.0)
        .center_y()
        .border(1.0, TEXT)
        .child(text("Press a key…").font(META).color(TEXT))
        .child(text("Esc to cancel").font(META).color(MUTED))
}

fn warning_line(message: &str) -> El {
    row()
        .w_full()
        .px(20.0)
        .pb(10.0)
        .center_y()
        .child(icon(&icons::TRIANGLE_ALERT, 14.0).color(WARNING).mr(8.0))
        .child(text(message.to_owned()).font(META).color(WARNING))
}

// ── Pieces ──────────────────────────────────────────────────────────────────────────────────

fn setting_row(label: &'static str, control: El) -> El {
    row()
        .w_full()
        .min_h(58.0)
        .px(20.0)
        .py(10.0)
        .center_y()
        .child(
            text(label)
                .grow(1.0)
                .min_w(0.0)
                .font(DIALOG_BODY)
                .color(TEXT),
        )
        .child(control)
}

fn rule() -> El {
    row()
        .w_full()
        .px(20.0)
        .shrink()
        .child(el().grow(1.0).h(1.0).fill(SEPARATOR))
}

fn title(label: &str) -> String {
    let mut chars = label.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn set_tab(s: &mut Fnav, index: usize) {
    if let Some(view) = s.settings.as_mut() {
        view.tab = if index == 0 {
            SettingsTab::General
        } else {
            SettingsTab::Keybindings
        };
        view.capture = None;
        view.capture_error = None;
        view.sort_open = false;
    }
}

fn set_sort_dir(s: &mut Fnav, index: usize) {
    let dir = if index == 0 {
        SortDir::Asc
    } else {
        SortDir::Desc
    };
    if s.sort.dir != dir {
        s.sort.dir = dir;
        resort(s);
    }
}

/// The reset-all confirmation, as the prompt modal so it layers over this dialog.
fn confirm_reset(s: &mut Fnav) {
    let mut edit = TextEdit::new("");
    edit.focused = false;
    s.prompt = Some(Prompt {
        kind: PromptKind::ResetSettings,
        edit,
        targets: Vec::new(),
    });
}
