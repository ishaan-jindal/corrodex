//! The file list: the column header, the virtual-row viewport and one entry row.

use std::borrow::Cow;
use std::time::SystemTime;

use rune::tok;
use rune::{Color, El, GrowthSpec, PointerPress, ScrollSpec, Spring, Tx, col, el, icon, row, text};

use crate::actions::{open_path, select_path};
use crate::app::{Fnav, Menu, SizeState, ensure_sizes, is_counting, row_key};
use crate::files::Entry;
use crate::ui::icons;
use crate::ui::theme::theme;
use crate::ui::theme::{
    HEADER, HEADER_HEIGHT, LIST_NAME, META, MUTED, ROW_HEIGHT, ROW_SELECTED, SECONDARY, SEPARATOR,
    TEXT,
};

pub(crate) fn body(s: &Fnav) -> El {
    let visible = s.visible_indices();
    col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(header())
        .child(el().h(1.0).w_full().fill(SEPARATOR))
        .child(if visible.is_empty() {
            empty(s)
        } else {
            rows(s, visible)
        })
}

fn header() -> El {
    row()
        .w_full()
        .h(HEADER_HEIGHT)
        .pl(25.0)
        .pr(25.5)
        .pt(2.0)
        .center_y()
        .child(text("Name").grow(1.0).min_w(0.0).font(HEADER).color(MUTED))
        .child(text("Modified").w(120.5).font(HEADER).color(MUTED))
        .child(
            row()
                .w(108.0)
                .justify_end()
                .child(text("Size").font(HEADER).color(MUTED)),
        )
}

fn empty(s: &Fnav) -> El {
    col().grow(1.0).min_w(0.0).min_h(0.0).center().child(
        text(empty_message(s))
            .font(META)
            .color(if s.error.is_some() { TEXT } else { SECONDARY }),
    )
}

/// What the list says when it has no rows to draw.
pub(crate) fn empty_message(s: &Fnav) -> String {
    match (&s.error, s.loading) {
        (Some(error), _) => error.clone(),
        (None, true) => "Loading…".into(),
        (None, false) if !s.search.text.is_empty() => {
            format!("No items match “{}”. Esc to clear.", s.search.text)
        }
        (None, false) => "This folder is empty".into(),
    }
}

fn rows(s: &Fnav, visible: Vec<usize>) -> El {
    let keys = visible.clone();
    col()
        .key("scroll")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .key("rows")
                .w_full()
                .growth(GrowthSpec::default())
                // The filter reorders rows without changing the count, and landed counts
                // change a row's text in place, so both are versioned too.
                .virtual_rows_version((s.revision, s.search.text.as_str(), s.sizes_revision))
                .virtual_rows(
                    visible.len(),
                    ROW_HEIGHT,
                    move |s: &Fnav, i| Cow::Owned(row_key(&s.entries[keys[i]].name)),
                    move |s: &Fnav, i| entry_row(s, &s.entries[visible[i]]),
                )
                // Folder counts are walked only for rows on screen; the hook runs at layout,
                // after poll, so it also starts the work itself.
                .on_visible_rows(|s: &mut Fnav, range| {
                    s.visible = range;
                    let dirs = s.visible_dirs();
                    ensure_sizes(s, dirs)
                }),
        )
}

fn entry_row(s: &Fnav, entry: &Entry) -> El {
    let t = theme();
    let selected = s.selected.as_deref() == Some(entry.path.as_path());
    let name = entry.name.clone();
    let detail = if entry.dir {
        size_label(s.sizes.get(&entry.path), is_counting(s, &entry.path))
    } else {
        human_size(entry.size)
    };
    let modified = relative_time(entry.modified, SystemTime::now());
    let press_path = entry.path.clone();
    let open = entry.path.clone();
    let menu_path = entry.path.clone();
    let glyph = if entry.dir {
        &icons::FOLDER
    } else {
        icons::file(&entry.name)
    };
    row()
        .w_full()
        .h(ROW_HEIGHT)
        .fill(if selected {
            ROW_SELECTED
        } else {
            Color::TRANSPARENT
        })
        .hover(t.hover)
        .press(t.press)
        .motion(tok::motion::SNAP)
        .role("button")
        .label(entry.name.clone())
        .child(
            // The selection cue lands at once so keyboard repeat stays legible;
            // the row fill behind it eases on the row's spring.
            el().w(2.0)
                .h_full()
                .fill(if selected {
                    Color::WHITE
                } else {
                    Color::TRANSPARENT
                })
                .motion(Spring::NONE),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .pl(23.0)
                .pr(25.5)
                .pt(2.0)
                .center_y()
                .child(icon(glyph, 16.0).color(SECONDARY))
                .child(
                    text(name)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate()
                        .pl(12.0)
                        .font(LIST_NAME)
                        .color(TEXT),
                )
                .child(
                    row()
                        .w(120.5)
                        .child(text(modified).font(META).color(SECONDARY)),
                )
                .child(
                    row()
                        .w(108.0)
                        .justify_end()
                        .child(text(detail).font(META).color(if selected && entry.dir {
                            TEXT
                        } else {
                            SECONDARY
                        })),
                ),
        )
        .on_press(move |s: &mut Fnav| select_path(s, &press_path))
        .on_double_press(move |s: &mut Fnav| open_path(s, &open))
        .on_secondary_press(move |s: &mut Fnav, p: PointerPress, tx: &mut Tx| {
            select_path(s, &menu_path);
            s.menu = Some(Menu {
                target: Some(menu_path.clone()),
                x: p.x,
                y: p.y,
            });
            tx.instant();
        })
}

/// A folder's size cell: its count once known, a dash when unreadable, an ellipsis while a
/// walk is pending, and nothing before it is asked for.
pub(crate) fn size_label(state: Option<&SizeState>, counting: bool) -> String {
    match state {
        Some(state) if state.failed => "–".into(),
        Some(state) => items_size(state.items, state.bytes),
        None if counting => "…".into(),
        None => String::new(),
    }
}

/// `14 items · 212 KB`, with the singular for one item.
pub(crate) fn items_size(items: u64, bytes: u64) -> String {
    let items = if items == 1 {
        "1 item".to_owned()
    } else {
        format!("{items} items")
    };
    format!("{items} · {}", compact_size(bytes))
}

/// A relative timestamp, short enough for the Modified column: `now`, `3m`, `2h`, `5d`, `2mo`.
pub(crate) fn relative_time(modified: Option<SystemTime>, now: SystemTime) -> String {
    let Some(modified) = modified else {
        return String::new();
    };
    let secs = now.duration_since(modified).unwrap_or_default().as_secs();
    match secs {
        0..=59 => "now".into(),
        60..=3_599 => format!("{}m", secs / 60),
        3_600..=86_399 => format!("{}h", secs / 3_600),
        86_400..=2_591_999 => format!("{}d", secs / 86_400),
        2_592_000..=31_535_999 => format!("{}mo", secs / 2_592_000),
        _ => format!("{}y", secs / 31_536_000),
    }
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

/// A folder's total, rounded the way the design rounds it: `212 KB`, not `211.7 KB`.
fn compact_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.0} {}", UNITS[unit])
}
