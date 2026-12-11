//! The app's design tokens: pure black chrome, one grey ramp and the two row pitches.

use rune::tok::{self, TextStyle};
use rune::{Color, oklcha};

/// Row pitch of the file list, shared by the row builder and the virtual list's estimate.
pub(crate) const ROW_HEIGHT: f32 = 41.0;
/// The column-header band above the list, its hairline excluded.
pub(crate) const HEADER_HEIGHT: f32 = 32.0;
pub(crate) const TOOLBAR_HEIGHT: f32 = 56.0;
pub(crate) const STATUS_HEIGHT: f32 = 44.0;
pub(crate) const SIDEBAR_WIDTH: f32 = 216.0;
/// Pitch of a sidebar row.
pub(crate) const SIDEBAR_ROW: f32 = 32.0;

// The greys, as authored in the design: every surface is neutral, no hue.
pub(crate) const TEXT: Color = Color {
    r: 0.887923,
    g: 0.887923,
    b: 0.887923,
    a: 1.0,
};
pub(crate) const SECONDARY: Color = Color {
    r: 0.262251,
    g: 0.262251,
    b: 0.262251,
    a: 1.0,
};
pub(crate) const MUTED: Color = Color {
    r: 0.181164,
    g: 0.181164,
    b: 0.181164,
    a: 1.0,
};
pub(crate) const SEPARATOR: Color = Color {
    r: 0.006995,
    g: 0.006995,
    b: 0.006995,
    a: 1.0,
};
/// The one-pixel rule between the sidebar and the list; lighter than the horizontal rules.
pub(crate) const SIDEBAR_SEPARATOR: Color = Color {
    r: 0.009134,
    g: 0.009134,
    b: 0.009134,
    a: 1.0,
};
pub(crate) const FIELD_BG: Color = Color {
    r: 0.003677,
    g: 0.003677,
    b: 0.003677,
    a: 1.0,
};
pub(crate) const FIELD_BORDER: Color = Color {
    r: 0.013702,
    g: 0.013702,
    b: 0.013702,
    a: 1.0,
};
pub(crate) const SIDEBAR_BG: Color = Color {
    r: 0.001518,
    g: 0.001518,
    b: 0.001518,
    a: 1.0,
};
pub(crate) const SIDEBAR_SELECTED: Color = Color {
    r: 0.009134,
    g: 0.009134,
    b: 0.009134,
    a: 1.0,
};
pub(crate) const ROW_SELECTED: Color = Color {
    r: 0.006995,
    g: 0.006995,
    b: 0.006995,
    a: 1.0,
};
pub(crate) const MENU_BG: Color = Color {
    r: 0.003035,
    g: 0.003035,
    b: 0.003035,
    a: 1.0,
};
pub(crate) const MENU_BORDER: Color = Color {
    r: 0.015996,
    g: 0.015996,
    b: 0.015996,
    a: 1.0,
};
pub(crate) const MENU_HOVER: Color = Color {
    r: 0.012286,
    g: 0.012286,
    b: 0.012286,
    a: 1.0,
};
pub(crate) const MENU_ICON: Color = Color {
    r: 0.434154,
    g: 0.434154,
    b: 0.434154,
    a: 1.0,
};
pub(crate) const CANCEL_BORDER: Color = Color {
    r: 0.020289,
    g: 0.020289,
    b: 0.020289,
    a: 1.0,
};

pub(crate) const LIST_NAME: TextStyle = TextStyle::new(14.0, 400.0);
pub(crate) const META: TextStyle = TextStyle::new(13.0, 400.0);
pub(crate) const SIDEBAR: TextStyle = TextStyle::new(13.0, 400.0);
pub(crate) const HEADER: TextStyle = TextStyle::new(12.0, 500.0);
pub(crate) const SECTION: TextStyle = TextStyle::new(11.5, 600.0).tracking(0.5);
pub(crate) const TAB_ACTIVE: TextStyle = TextStyle::new(12.0, 600.0);
pub(crate) const TAB: TextStyle = TextStyle::new(12.0, 400.0);
pub(crate) const DIALOG_TITLE: TextStyle = TextStyle::new(15.0, 600.0);
pub(crate) const DIALOG_BODY: TextStyle = TextStyle::new(13.0, 400.0).lh(19.0);
pub(crate) const BUTTON: TextStyle = TextStyle::new(13.0, 500.0);
pub(crate) const MENU: TextStyle = TextStyle::new(13.0, 400.0);
pub(crate) const SHORTCUT: TextStyle = TextStyle::new(12.0, 400.0);
pub(crate) const KEYCAP: TextStyle = TextStyle::new(11.0, 500.0);

/// Pure black and monochrome: white overlays on black, hairline separators, no hue.
pub(crate) fn theme() -> tok::Theme {
    let mut t = tok::theme(true);
    t.bg = Color::BLACK;
    t.card = MENU_BG;
    t.card_border = MENU_BORDER;
    t.text = TEXT;
    t.text_secondary = SECONDARY;
    t.separator = SEPARATOR;
    t.hover = oklcha(1.0, 0.0, 0.0, 0.04);
    t.press = oklcha(1.0, 0.0, 0.0, 0.07);
    t.shadow = oklcha(0.0, 0.0, 0.0, 0.55);
    t
}
