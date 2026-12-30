//! Small controls shared by more than one surface.

use rune::{Color, El, Icon, Transition, Tx, el, icon, row, text};

use crate::app::Fnav;
use crate::keymap::Action;
use crate::ui::theme::{
    CONTROL_BG, FIELD_BORDER, KEYCAP, META, MUTED, SECONDARY, SEPARATOR, TEXT, TRACK_OFF, TRACK_ON,
    theme,
};

pub(crate) fn scrim(key: &'static str) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.55))
        .a11y_hidden()
        .transition(Transition::opacity())
}

pub(crate) fn rule() -> El {
    row()
        .w_full()
        .px(20.0)
        .shrink()
        .child(el().grow(1.0).h(1.0).fill(SEPARATOR))
}

pub(crate) fn shortcut_help(s: &Fnav, label: &str, action: Action) -> String {
    let key = s.keymap.label(action);
    if key.is_empty() {
        label.to_owned()
    } else {
        format!("{label}  {key}")
    }
}

/// A ghost icon button: no fill at rest, white overlay on hover and press. The label is for
/// assistive tech; the glyph is the only visible content.
pub(crate) fn icon_button(
    label: &'static str,
    glyph: &'static Icon,
    size: f32,
    color: Color,
    f: impl Fn(&mut Fnav, &mut Tx) + 'static,
) -> El {
    let t = theme();
    el().size(26.0, 26.0)
        .radius(6.0)
        .center()
        .fill(Color::TRANSPARENT)
        .hover(t.hover)
        .press(t.press)
        .press_scale(0.94)
        .role("button")
        .label(label)
        .help(label)
        .child(icon(glyph, size).color(color))
        .on_press(f)
}

/// A hairline-bordered square icon button, for a stepper or a row's controls.
pub(crate) fn outline_button(label: &'static str, glyph: &'static Icon, f: fn(&mut Fnav)) -> El {
    let t = theme();
    el().size(28.0, 28.0)
        .radius(6.0)
        .center()
        .fill(Color::TRANSPARENT)
        .border(1.0, FIELD_BORDER)
        .hover(t.hover)
        .press(t.press)
        .press_scale(0.94)
        .role("button")
        .label(label)
        .help(label)
        .child(icon(glyph, 14.0).color(SECONDARY))
        .on_press(f)
}

/// A borderless text button, for a row's quiet reset.
pub(crate) fn text_button(label: &'static str, enabled: bool, f: fn(&mut Fnav)) -> El {
    el().h(28.0)
        .px(8.0)
        .radius(6.0)
        .center()
        .hover(theme().hover)
        .press_scale(0.97)
        .role("button")
        .label(label)
        .help(label)
        .child(
            text(label)
                .font(META)
                .color(if enabled { SECONDARY } else { MUTED }),
        )
        .on_press(f)
}

/// A switch: a track whose knob sits right when on. The label names the setting it changes.
pub(crate) fn toggle(label: impl Into<String> + Clone, on: bool, f: fn(&mut Fnav)) -> El {
    let label = label.into();
    let mut track = row()
        .w(38.0)
        .h(22.0)
        .radius(11.0)
        .padding(3.0)
        .center_y()
        .fill(if on { TRACK_ON } else { TRACK_OFF })
        .press_scale(0.96)
        .role("switch")
        .label(label.clone())
        .help(label)
        .checked(on)
        .on_press(f);
    if on {
        track = track.justify_end();
    }
    track.child(el().size(16.0, 16.0).radius(8.0).fill(TEXT))
}

/// A segmented control: one bordered pill with the active option filled.
pub(crate) fn segmented(active: usize, options: &[&'static str], f: fn(&mut Fnav, usize)) -> El {
    let mut group = row()
        .radius(9.0)
        .border(1.0, FIELD_BORDER)
        .padding(3.0)
        .gap(2.0)
        .center_y();
    for (index, label) in options.iter().enumerate() {
        let on = index == active;
        group = group.child(
            el().h(28.0)
                .px(14.0)
                .radius(7.0)
                .center()
                .fill(if on { CONTROL_BG } else { Color::TRANSPARENT })
                .hover(CONTROL_BG)
                .press_scale(0.97)
                .role("button")
                .label(*label)
                .help(*label)
                .child(
                    text(*label)
                        .font(META)
                        .color(if on { TEXT } else { SECONDARY }),
                )
                .on_press(move |s: &mut Fnav| f(s, index)),
        );
    }
    group
}

pub(crate) fn clipboard_pill(glyph: &'static Icon, label: impl rune::IntoTextStr) -> El {
    row()
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .radius(10.0)
        .center_y()
        .fill(CONTROL_BG)
        .border(1.0, FIELD_BORDER)
        .child(icon(glyph, 11.0).color(SECONDARY))
        .child(text(label).font(KEYCAP).color(SECONDARY))
}

/// One shortcut key as a cap: "Ctrl", "Shift", "C".
pub(crate) fn keycap(label: String) -> El {
    row()
        .h(24.0)
        .min_w(24.0)
        .px(6.0)
        .radius(5.0)
        .center()
        .border(1.0, FIELD_BORDER)
        .child(text(label).font(KEYCAP).color(TEXT))
}
