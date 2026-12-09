//! The app's design tokens: pure black, monochrome, and one row pitch.

use rune::tok::{self, TextStyle};
use rune::{Color, oklch, oklcha};

/// Row pitch, shared by the row builder and the virtual list's estimate.
pub(crate) const ROW_HEIGHT: f32 = 36.0;

/// Folder names carry a little more weight than file names.
pub(crate) const FOLDER: TextStyle = TextStyle::new(13.0, 500.0);

/// Pure black and monochrome: white overlays on black, hairline separators, no hue.
pub(crate) fn theme() -> tok::Theme {
    let mut t = tok::theme(true);
    t.bg = Color::BLACK;
    t.card = oklch(0.19, 0.0, 0.0);
    t.card_border = oklcha(1.0, 0.0, 0.0, 0.07);
    t.text = oklch(0.955, 0.0, 0.0);
    t.text_secondary = oklch(0.72, 0.0, 0.0);
    t.separator = oklcha(1.0, 0.0, 0.0, 0.06);
    t.hover = oklcha(1.0, 0.0, 0.0, 0.04);
    t.press = oklcha(1.0, 0.0, 0.0, 0.07);
    t
}
