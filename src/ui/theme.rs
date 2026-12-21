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
/// The icon-only rail the sidebar folds into below [`SIDEBAR_BREAKPOINT`].
pub(crate) const SIDEBAR_RAIL_WIDTH: f32 = 48.0;
/// The window width below which the sidebar shows as the rail instead of the full panel.
pub(crate) const SIDEBAR_BREAKPOINT: f32 = 800.0;
/// Pitch of a sidebar row.
pub(crate) const SIDEBAR_ROW: f32 = 32.0;

/// How much layout width the window gives the chrome, banded so a surface adapts to a band
/// instead of raw points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Width {
    /// Below [`COMPACT_BREAKPOINT`]: the tightest chrome.
    Compact,
    /// The desktop layout.
    Regular,
}

/// The width below which the chrome compacts: the toolbar drops its action group, the list
/// its Modified and Size columns, and the status bar its sort and actions.
pub(crate) const COMPACT_BREAKPOINT: f32 = 640.0;

impl Width {
    pub(crate) fn of(points: f32) -> Self {
        if points < COMPACT_BREAKPOINT {
            Self::Compact
        } else {
            Self::Regular
        }
    }

    pub(crate) fn compact(self) -> bool {
        self == Self::Compact
    }
}

// The greys, as authored in the design: every surface is neutral, no hue.
const fn grey(v: f32) -> Color {
    Color {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

pub(crate) const TEXT: Color = grey(0.887923);
pub(crate) const SECONDARY: Color = grey(0.262251);
pub(crate) const MUTED: Color = grey(0.181164);
pub(crate) const SEPARATOR: Color = grey(0.006995);
/// The one-pixel rule between the sidebar and the list; lighter than the horizontal rules.
pub(crate) const SIDEBAR_SEPARATOR: Color = grey(0.009134);
pub(crate) const FIELD_BG: Color = grey(0.003677);
pub(crate) const FIELD_BORDER: Color = grey(0.013702);
pub(crate) const SIDEBAR_BG: Color = grey(0.001518);
pub(crate) const SIDEBAR_SELECTED: Color = grey(0.009134);
pub(crate) const ROW_SELECTED: Color = grey(0.006995);
pub(crate) const MENU_BG: Color = grey(0.003035);
pub(crate) const MENU_BORDER: Color = grey(0.015996);
pub(crate) const MENU_HOVER: Color = grey(0.012286);
pub(crate) const MENU_ICON: Color = grey(0.434154);
pub(crate) const CANCEL_BORDER: Color = grey(0.020289);

/// The only hue in the app: amber, for warnings and shortcut conflicts. Its sRGB source
/// (#e2b96a) converted to linear.
pub(crate) const WARNING: Color = Color {
    r: 0.7605,
    g: 0.4851,
    b: 0.1442,
    a: 1.0,
};
/// The filled option of a segmented control, and a switch's on track.
pub(crate) const CONTROL_BG: Color = grey(0.025);
pub(crate) const TRACK_OFF: Color = grey(0.03);
pub(crate) const TRACK_ON: Color = grey(0.10);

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_width_bands_at_its_breakpoint() {
        assert_eq!(Width::of(520.0), Width::Compact);
        assert_eq!(Width::of(COMPACT_BREAKPOINT - 1.0), Width::Compact);
        assert_eq!(Width::of(COMPACT_BREAKPOINT), Width::Regular);
        assert_eq!(Width::of(1120.0), Width::Regular);
    }
}
