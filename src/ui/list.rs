//! The file list: the column header, the virtual-row viewport and one entry row.

use std::borrow::Cow;
use std::time::SystemTime;

use rune::tok;
use rune::{Color, El, GrowthSpec, PointerPress, ScrollSpec, Spring, Tx, col, el, icon, row, text};

use crate::actions::{focus_row, open_path, request_open_lookup, select_path};
use crate::app::{Fnav, Menu, MenuSubmenu, SizeState, ensure_sizes, is_counting, sort_by};
use crate::files::{Entry, SortDir, SortKey};
use crate::ui::icons;
use crate::ui::theme::theme;
use crate::ui::theme::{
    HEADER, HEADER_HEIGHT, LIST_NAME, META, MUTED, ROW_HEIGHT, ROW_SELECTED, SECONDARY, SEPARATOR,
    TEXT, Width,
};
use crate::ui::widgets::clipboard_pill;

pub(crate) fn body(s: &Fnav, width: Width) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(header(s, width))
        .child(el().h(1.0).w_full().fill(SEPARATOR))
        .child(if s.rows().is_empty() {
            empty(s)
        } else {
            rows(s, width)
        })
}

fn header(s: &Fnav, width: Width) -> El {
    let mut header = row()
        .w_full()
        .h(HEADER_HEIGHT)
        .pl(25.0)
        .pr(25.5)
        .pt(2.0)
        .center_y()
        .child(
            sort_cell(s, "header-name", "Name", SortKey::Name)
                .grow(1.0)
                .min_w(0.0),
        );
    if width >= Width::Medium {
        header = header
            .child(sort_cell(s, "header-modified", "Modified", SortKey::Modified).w(120.5))
            .child(row().w(108.0).justify_end().child(sort_cell(
                s,
                "header-size",
                "Size",
                SortKey::Size,
            )));
    }
    header
}

/// A column label that sorts by its column; pressing the active one flips the direction.
fn sort_cell(s: &Fnav, id: &'static str, label: &'static str, key: SortKey) -> El {
    let active = s.sort.key == key;
    let mut cell = row()
        .key(id)
        .gap(4.0)
        .center_y()
        .role("button")
        .label(format!("Sort by {label}"))
        .help(format!("Sort by {label}"))
        .on_press(move |s: &mut Fnav| sort_by(s, key))
        .child(
            text(label)
                .font(HEADER)
                .color(if active { TEXT } else { MUTED }),
        );
    if active {
        cell = cell.child(
            icon(
                if s.sort.dir == SortDir::Asc {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                12.0,
            )
            .color(SECONDARY),
        );
    }
    cell
}

fn empty(s: &Fnav) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .center()
        .child(
            text(empty_message(s))
                .font(META)
                .color(if s.active_error().is_some() {
                    TEXT
                } else {
                    SECONDARY
                }),
        )
}

/// What the list says when it has no rows to draw.
pub(crate) fn empty_message(s: &Fnav) -> String {
    if let Some(error) = s.active_error() {
        return error.to_owned();
    }
    if !s.search.text.is_empty() {
        return if s.find.is_pending() {
            format!("Searching for “{}”…", s.search.text)
        } else {
            format!("No matches for “{}”. Esc to clear.", s.search.text)
        };
    }
    if s.loading {
        "Loading…".into()
    } else {
        "This folder is empty".into()
    }
}

fn rows(s: &Fnav, width: Width) -> El {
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
                // Rows change with the listing and with the query, without the count moving.
                .virtual_rows_version((s.revision, s.search.text.as_str()))
                .virtual_rows(
                    s.rows().len(),
                    ROW_HEIGHT,
                    |s: &Fnav, i| Cow::Owned(s.key_of(&s.rows()[i])),
                    move |s: &Fnav, i| entry_row(s, &s.rows()[i], width),
                )
                .on_visible_rows(|s: &mut Fnav, range| {
                    s.visible = range;
                    let dirs = s.visible_dirs();
                    ensure_sizes(s, dirs)
                }),
        )
}

fn entry_row(s: &Fnav, entry: &Entry, width: Width) -> El {
    let t = theme();
    let selected = s.selected.contains(&entry.path);
    let clipped = s.clip.as_ref().filter(|clip| clip.contains(&entry.path));
    let cut = clipped.is_some_and(|clip| clip.cut);
    let name = entry.name.clone();
    // A cut-off name still reads in full on hover; a search hit also says where it lives.
    let tip = if s.search.text.is_empty() {
        name.clone()
    } else {
        entry.path.display().to_string()
    };
    // A search hit can live anywhere below the folder, so its row says where.
    let parent = (!s.search.text.is_empty())
        .then(|| {
            entry
                .path
                .parent()
                .and_then(|parent| parent.strip_prefix(&s.dir).ok())
                .map(|parent| parent.display().to_string())
                .unwrap_or_default()
        })
        .filter(|parent| !parent.is_empty());
    let detail = if entry.dir {
        size_label(s.sizes.get(&entry.path), is_counting(s, &entry.path))
    } else {
        human_size(entry.size, 1)
    };
    let modified = relative_time(entry.modified, SystemTime::now());
    let press_path = entry.path.clone();
    let open = entry.path.clone();
    let menu_path = entry.path.clone();
    let file_lookup = !entry.dir;
    let glyph = if entry.dir {
        &icons::FOLDER
    } else {
        icons::file(&entry.name)
    };
    let icon_color = if cut {
        MUTED
    } else if entry.dir {
        TEXT
    } else {
        SECONDARY
    };
    let name_color = if cut { SECONDARY } else { TEXT };
    let meta_color = if cut { MUTED } else { SECONDARY };
    let detail_color = if cut {
        MUTED
    } else if selected && entry.dir {
        TEXT
    } else {
        SECONDARY
    };
    let mut label = row()
        .grow(1.0)
        .min_w(0.0)
        .pl(12.0)
        .center_y()
        .child(text(name).truncate().font(LIST_NAME).color(name_color));
    if let Some(clip) = clipped {
        label = label.child(
            clipboard_pill(
                if clip.cut {
                    &icons::SCISSORS
                } else {
                    &icons::COPY
                },
                clip.row_label(),
            )
            .ml(8.0),
        );
    }
    if let Some(parent) = parent {
        let parent = text(parent).pl(10.0).truncate().font(META).color(MUTED);
        label = label.child(if cut { parent.dim(0.6) } else { parent });
    }
    let mut columns = row()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pl(23.0)
        .pr(25.5)
        .pt(2.0)
        .center_y()
        .child(icon(glyph, 16.0).color(icon_color))
        .child(label);
    if width >= Width::Medium {
        columns = columns
            .child(
                row()
                    .w(120.5)
                    .child(text(modified).font(META).color(meta_color)),
            )
            .child(
                row()
                    .w(108.0)
                    .justify_end()
                    .child(text(detail).font(META).color(detail_color)),
            );
    }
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
        .help(tip)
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
        .child(columns)
        .on_press(move |s: &mut Fnav| select_path(s, &press_path))
        .on_double_press(move |s: &mut Fnav| open_path(s, &open))
        .on_secondary_press(move |s: &mut Fnav, p: PointerPress, tx: &mut Tx| {
            focus_row(s, &menu_path);
            if file_lookup {
                request_open_lookup(s, &menu_path);
            }
            s.menu = Some(Menu {
                target: Some(menu_path.clone()),
                pinned: false,
                submenu: MenuSubmenu::None,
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
    format!("{items} · {}", human_size(bytes, 0))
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

/// A byte count in the largest unit that fits, with `decimals` places: files keep one
/// (`1.4 MB`), a folder's total rounds the way the design does (`212 KB`, not `211.7 KB`).
pub(crate) fn human_size(bytes: u64, decimals: usize) -> String {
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
    format!("{size:.*} {}", decimals, UNITS[unit])
}
