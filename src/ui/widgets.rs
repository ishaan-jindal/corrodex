//! Small controls shared by more than one surface.

use rune::{Color, El, Icon, Tx, el, icon};

use crate::app::Fnav;
use crate::ui::theme::theme;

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
        .child(icon(glyph, size).color(color))
        .on_press_tx(f)
}
