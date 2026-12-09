//! Small controls shared by more than one surface.

use rune::tok::type_;
use rune::{El, el, text};

use crate::app::Fnav;
use crate::ui::theme::theme;

/// A ghost button: no fill at rest, white overlay on hover and press.
pub(crate) fn tool_button(label: impl Into<String>, f: impl Fn(&mut Fnav) + 'static) -> El {
    let t = theme();
    let label = label.into();
    el().h(28.0)
        .px(10.0)
        .radius(6.0)
        .center()
        .hover(t.hover)
        .press(t.press)
        .press_scale(0.97)
        .role("button")
        .label(label.clone())
        .child(text(label).font(type_::LABEL).color(t.text))
        .on_press(f)
}
