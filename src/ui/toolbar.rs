//! The top bar: navigation, the address field, and folder actions.

use rune::tok::{self, type_};
use rune::{El, Key, KeyEvent, Tx, el, row, text_input};

use crate::actions::{copy_current_path, new_folder, submit_address, toggle_hidden, up};
use crate::app::{Fnav, refresh};
use crate::ui::icons;
use crate::ui::widgets::icon_button;

pub(crate) fn toolbar(s: &Fnav, t: tok::Theme) -> El {
    let hidden = icon_button(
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
        t.text_secondary,
        |s, _| toggle_hidden(s),
    );
    row()
        .w_full()
        .h(50.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .child(icon_button("Up", &icons::UP, t.text_secondary, |s, _| {
            up(s)
        }))
        .child(address_field(s, t))
        .child(el().w(1.0).h(30.0).fill(t.separator))
        .child(icon_button(
            "New folder",
            &icons::NEW_FOLDER,
            t.text_secondary,
            |s, _| new_folder(s),
        ))
        .child(hidden)
        .child(icon_button(
            "Refresh",
            &icons::REFRESH,
            t.text_secondary,
            |s, _| refresh(s),
        ))
}

/// The editable path: the row carries the field chrome, the copy glyph sits at its right edge.
fn address_field(s: &Fnav, t: tok::Theme) -> El {
    row()
        .key("address-field")
        .grow(1.0)
        .min_w(0.0)
        .h(30.0)
        .px(12.0)
        .gap(4.0)
        .center_y()
        .radius(7.0)
        .fill(t.bg)
        .border(1.0, t.card_border)
        .child(
            text_input(&s.address, type_::BODY)
                .key("address")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .h(24.0)
                .color(t.text)
                .on_edit(|s: &mut Fnav| &mut s.address)
                .on_submit(|s: &mut Fnav, _| submit_address(s))
                // Escape puts the folder back; the field then drops focus itself.
                .on_input_key(|s: &mut Fnav, ev: &KeyEvent, _: &mut Tx| {
                    if ev.key == Key::Escape {
                        s.address.text = s.dir.display().to_string();
                    }
                    false
                }),
        )
        .child(icon_button(
            "Copy path",
            &icons::COPY,
            t.text_secondary,
            |s, tx| copy_current_path(s, tx),
        ))
}
