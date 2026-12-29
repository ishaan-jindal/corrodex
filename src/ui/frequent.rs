//! The Frequent page: the ranked card grid and the rising-folder suggestion.

use std::path::{Path, PathBuf};

use rune::{Color, El, ScrollSpec, col, el, icon, row, text};

use super::history::{
    clip, display_path, empty_state, folder_name, page_header, page_padding, pin_button, rank_box,
};
use crate::app::{Fnav, toggle_pin};
use crate::history::{FolderHistory, Trend, now_secs};
use crate::navigation::{frequent_entries, navigate};
use crate::ui::icons;
use crate::ui::theme::{
    BUTTON, FIELD_BG, FIELD_BORDER, KEYCAP, LIST_NAME, MENU_BG, MENU_BORDER, META, MUTED,
    SECONDARY, TEXT, Width, theme,
};

pub(crate) fn frequent_page(s: &Fnav, width: Width) -> El {
    let now = now_secs();
    let entries = frequent_entries(s);
    let pad = page_padding(width);
    let mut inner = col()
        .w_full()
        .min_w(0.0)
        .px(pad)
        .pt(18.0)
        .pb(24.0)
        .child(page_header(s, width));
    if entries.is_empty() {
        inner = inner.child(empty_state(s, "No frequent folders yet"));
    } else {
        let mut chip_index = 1usize;
        inner = inner.child(frequent_grid(s, &entries, width, now, &mut chip_index));
        if let Some(folder) = rising_suggestion(s, now) {
            inner = inner.child(suggestion_banner(folder, width));
        }
    }
    col()
        .key("frequent-page")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(inner)
}

fn frequent_grid(
    s: &Fnav,
    entries: &[&FolderHistory],
    width: Width,
    now: u64,
    chip_index: &mut usize,
) -> El {
    let columns = match width {
        Width::Large | Width::Medium => 3,
        Width::Small => 2,
        Width::Tiny => 1,
    };
    let mut grid = col().w_full().min_w(0.0).gap(14.0).mt(16.0);
    for (row_index, chunk) in entries.chunks(columns).enumerate() {
        let mut grid_row = row().w_full().min_w(0.0).gap(14.0).items_stretch();
        for (column, folder) in chunk.iter().enumerate() {
            let rank = row_index * columns + column + 1;
            grid_row = grid_row.child(frequent_card(s, folder, rank, now, chip_index));
        }
        for _ in chunk.len()..columns {
            grid_row = grid_row.child(el().grow(1.0).min_w(0.0));
        }
        grid = grid.child(grid_row);
    }
    grid
}

fn frequent_card(
    s: &Fnav,
    folder: &FolderHistory,
    rank: usize,
    now: u64,
    chip_index: &mut usize,
) -> El {
    let t = theme();
    let path = folder.path.clone();
    let name = folder_name(&path);
    let pinned = s.pinned.iter().any(|pinned| pinned == &path);
    let bars = folder.daily(now);
    let trend = folder.trend(now);
    let chips = s.history.usual_subfolders(&path, 2);
    let navigate_path = path.clone();
    let pin_path = path.clone();
    let pin_key = format!("frequent-pin-{name}");
    let card = col()
        .key(format!("frequent-card-{name}"))
        .grow(1.0)
        .min_w(0.0)
        .radius(12.0)
        .fill(FIELD_BG)
        .border(1.0, MENU_BORDER)
        .padding(14.0)
        .gap(10.0)
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(name.clone())
        .help(display_path(&path))
        .on_press(move |s: &mut Fnav| navigate(s, navigate_path.clone()))
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(9.0)
                .items_center()
                .child(rank_box(rank))
                .child(icon(&icons::FOLDER, 16.0).color(SECONDARY))
                .child(
                    text(name.clone())
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate()
                        .font(LIST_NAME)
                        .color(TEXT),
                )
                .child(pin_button(pin_key, pinned, pin_path)),
        )
        .child(
            text(display_path(&path))
                .w_full()
                .min_w(0.0)
                .truncate()
                .font(META)
                .color(SECONDARY),
        )
        .child(bar_chart(&bars))
        .child(
            row()
                .w_full()
                .min_w(0.0)
                .items_center()
                .child(
                    text(visits_label(folder.visits))
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate()
                        .font(META)
                        .color(SECONDARY),
                )
                .child(
                    text(format!("{}{}", trend.arrow(), trend.label()))
                        .font(META)
                        .color(if trend == Trend::Steady {
                            SECONDARY
                        } else {
                            TEXT
                        }),
                ),
        );
    if !chips.is_empty() {
        let mut chip_row = row().w_full().min_w(0.0).flex_wrap().gap(6.0);
        for chip in chips {
            let key = format!("frequent-chip-{}", *chip_index);
            *chip_index += 1;
            let shown = clip(&chip, 18);
            chip_row = chip_row.child(subfolder_chip(
                key,
                &shown,
                &chip,
                chip_target(&path, &chip),
            ));
        }
        return card.child(chip_row);
    }
    card
}

fn bar_chart(bars: &[u32; 14]) -> El {
    let max = bars.iter().copied().max().unwrap_or(0).max(1);
    let mut chart = row().w_full().min_w(0.0).h(30.0).gap(4.0).items_end();
    for (index, &count) in bars.iter().enumerate() {
        let height = if count == 0 {
            2.0
        } else {
            2.0 + (count as f32 / max as f32) * 26.0
        };
        let color = if count == 0 {
            MUTED
        } else if index == 13 {
            TEXT
        } else {
            SECONDARY
        };
        chart = chart.child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .justify_end()
                .child(el().w_full().h(height).radius(1.5).fill(color)),
        );
    }
    chart
}

fn rising_suggestion(s: &Fnav, now: u64) -> Option<&FolderHistory> {
    if s.suggestion_dismissed {
        return None;
    }
    s.history.frequent().into_iter().find(|folder| {
        folder.trend(now) == Trend::Rising && !s.pinned.iter().any(|pinned| pinned == &folder.path)
    })
}

fn suggestion_banner(folder: &FolderHistory, width: Width) -> El {
    let name = folder_name(&folder.path);
    let pin_path = folder.path.clone();
    let message = format!("{name} is rising and isn't pinned. Add it to the sidebar?");
    let mark = icon(&icons::PIN, 15.0).color(SECONDARY);
    let text_el = text(message).font(META).color(TEXT);
    let not_now = el()
        .key("suggestion-not-now")
        .h(30.0)
        .px(10.0)
        .radius(6.0)
        .center()
        .hover(theme().hover)
        .press(theme().press)
        .press_scale(0.97)
        .role("button")
        .label("Not now")
        .help("Not now")
        .child(text("Not now").font(META).color(SECONDARY))
        .on_press(|s: &mut Fnav| s.suggestion_dismissed = true);
    let pin_label = format!("Pin {name}");
    let pin = el()
        .key("suggestion-pin")
        .h(30.0)
        .px(12.0)
        .radius(6.0)
        .center()
        .fill(TEXT)
        .press_scale(0.97)
        .role("button")
        .label(pin_label.clone())
        .help(pin_label.clone())
        .child(text(pin_label).font(BUTTON).color(Color::BLACK))
        .on_press(move |s: &mut Fnav| toggle_pin(s, &pin_path));
    if width == Width::Tiny {
        col()
            .key("frequent-suggestion")
            .w_full()
            .min_w(0.0)
            .mt(14.0)
            .radius(12.0)
            .fill(MENU_BG)
            .border(1.0, MENU_BORDER)
            .padding(14.0)
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .min_w(0.0)
                    .gap(9.0)
                    .items_center()
                    .child(mark)
                    .child(text_el.grow(1.0).min_w(0.0).truncate()),
            )
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .gap(8.0)
                    .center_y()
                    .child(not_now)
                    .child(pin),
            )
    } else {
        row()
            .key("frequent-suggestion")
            .w_full()
            .min_w(0.0)
            .mt(14.0)
            .radius(12.0)
            .fill(MENU_BG)
            .border(1.0, MENU_BORDER)
            .padding(14.0)
            .gap(10.0)
            .items_center()
            .child(mark)
            .child(text_el.grow(1.0).min_w(0.0).truncate())
            .child(not_now)
            .child(pin)
    }
}

fn subfolder_chip(key: String, label: &str, full_label: &str, target: PathBuf) -> El {
    let t = theme();
    el().key(key)
        .h(24.0)
        .px(8.0)
        .radius(5.0)
        .border(1.0, FIELD_BORDER)
        .center()
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(label)
        .help(format!("Open {full_label}"))
        .child(text(label.to_owned()).font(KEYCAP).color(SECONDARY))
        .on_press(move |s: &mut Fnav| navigate(s, target.clone()))
}

fn chip_target(base: &Path, chip: &str) -> PathBuf {
    chip.trim_end_matches('/')
        .split('/')
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

fn visits_label(visits: u32) -> String {
    if visits == 1 {
        "1 visit".into()
    } else {
        format!("{visits} visits")
    }
}
