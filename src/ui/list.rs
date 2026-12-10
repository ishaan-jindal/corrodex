//! The file list: the virtual-row viewport and one entry row.

use std::borrow::Cow;

use rune::tok::{self, type_};
use rune::{
    Color, El, GrowthSpec, PointerPress, ScrollSpec, Spring, Tx, col, el, icon, oklcha, row, text,
};

use crate::actions::{open_path, select_path};
use crate::app::{Fnav, Menu, row_key};
use crate::ui::icons;
use crate::ui::theme::{FOLDER, ROW_HEIGHT};

pub(crate) fn body(s: &Fnav, t: tok::Theme) -> El {
    if s.entries.is_empty() {
        let message = match (&s.error, s.loading) {
            (Some(error), _) => error.clone(),
            (None, true) => "Loading…".into(),
            (None, false) => "This folder is empty".into(),
        };
        col()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .center()
            .child(text(message).font(type_::BODY).color(t.text_secondary))
    } else {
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
                    .virtual_rows_version(s.revision)
                    .virtual_rows(
                        s.entries.len(),
                        ROW_HEIGHT,
                        |s: &Fnav, i| Cow::Owned(row_key(&s.entries[i].name)),
                        move |s: &Fnav, i| entry_row(s, i, t),
                    ),
            )
    }
}

fn entry_row(s: &Fnav, i: usize, t: tok::Theme) -> El {
    let entry = &s.entries[i];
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
