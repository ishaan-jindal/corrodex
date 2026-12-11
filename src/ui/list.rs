//! The file list: the virtual-row viewport and one entry row.

use std::borrow::Cow;

use rune::tok::{self, type_};
use rune::{
    Color, El, GrowthSpec, Key, KeyEvent, PointerPress, ScrollSpec, Spring, Tx, col, el, icon,
    oklcha, row, text, text_input,
};

use crate::actions::{clear_search, open_path, select_path};
use crate::app::{Fnav, Menu, row_key};
use crate::files::Entry;
use crate::ui::icons;
use crate::ui::theme::{FOLDER, ROW_HEIGHT};

pub(crate) fn body(s: &Fnav, t: tok::Theme) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(search_bar(s, t))
        .child(rows(s, t))
}

fn search_bar(s: &Fnav, t: tok::Theme) -> El {
    row().w_full().h(36.0).px(10.0).center_y().child(
        text_input(&s.search, type_::BODY)
            .key("search")
            .single_line()
            .grow(1.0)
            .h(26.0)
            .padding(6.0)
            .radius(6.0)
            .fill(t.bg)
            .border(1.0, t.card_border)
            .color(t.text)
            .label("Search")
            .placeholder("Search this folder", t.text_secondary)
            .on_edit(|s: &mut Fnav| &mut s.search)
            // Escape clears the text; the field's own Escape then drops focus.
            .on_input_key(|s: &mut Fnav, ev: &KeyEvent, _: &mut Tx| {
                if ev.key == Key::Escape {
                    clear_search(s);
                }
                false
            }),
    )
}

fn rows(s: &Fnav, t: tok::Theme) -> El {
    let visible = s.visible_indices();
    if visible.is_empty() {
        let message = match (&s.error, s.loading) {
            (Some(error), _) => error.clone(),
            (None, true) => "Loading…".into(),
            (None, false) if !s.search.text.is_empty() => "No matches".into(),
            (None, false) => "This folder is empty".into(),
        };
        return col()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .center()
            .child(text(message).font(type_::BODY).color(t.text_secondary));
    }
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
                // The search text reorders rows without changing the count, so it is versioned too.
                .virtual_rows_version((s.revision, s.search.text.as_str()))
                .virtual_rows(
                    visible.len(),
                    ROW_HEIGHT,
                    move |s: &Fnav, i| Cow::Owned(row_key(&s.entries[keys[i]].name)),
                    move |s: &Fnav, i| entry_row(s, &s.entries[visible[i]], t),
                ),
        )
}

fn entry_row(s: &Fnav, entry: &Entry, t: tok::Theme) -> El {
    let selected = s.selected.as_deref() == Some(entry.path.as_path());
    let name = if entry.dir {
        format!("{}/", entry.name)
    } else {
        entry.name.clone()
    };
    let detail = if entry.dir {
        String::new()
    } else {
        human_size(entry.size)
    };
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
        .center_y()
        .fill(if selected {
            oklcha(1.0, 0.0, 0.0, 0.06)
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
        .child(icon(glyph, 14.0).ml(12.0).color(t.text_secondary))
        .child(
            text(name)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .pl(8.0)
                .font(if entry.dir { FOLDER } else { type_::BODY })
                .color(t.text),
        )
        .child(
            text(detail)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary)
                .pr(14.0),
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
