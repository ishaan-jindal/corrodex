//! The sidebar: standard folders one click away.

use rune::tok::{self, type_};
use rune::{Color, El, col, oklch, oklcha, row, text};

use crate::app::{Fnav, navigate};

pub(crate) fn sidebar(s: &Fnav, t: tok::Theme) -> El {
    let mut list = col().w_full().padding(6.0).gap(1.0);
    for place in &s.places {
        let active = s.dir == place.path;
        let target = place.path.clone();
        list = list.child(
            row()
                .key(format!("place-{}", place.name))
                .w_full()
                .h(32.0)
                .px(10.0)
                .radius(6.0)
                .center_y()
                .fill(if active {
                    oklcha(1.0, 0.0, 0.0, 0.06)
                } else {
                    Color::TRANSPARENT
                })
                .hover(t.hover)
                .press(t.press)
                .role("button")
                .label(place.name.clone())
                .child(
                    text(place.name.clone())
                        .truncate()
                        .font(type_::LABEL)
                        .color(if active { t.text } else { t.text_secondary }),
                )
                .on_press(move |s: &mut Fnav| navigate(s, target.clone())),
        );
    }
    col()
        .w(180.0)
        .h_full()
        .fill(oklch(0.14, 0.0, 0.0))
        .child(list)
}
