//! The Recent and Frequent full pages, their cards, rows, and shared page header.

use std::path::{Path, PathBuf};

use rune::{Color, El, ScrollSpec, col, el, icon, row, text};

use crate::app::{
    Fnav, Page, clear_history, frequent_entries, home, navigate, now_secs, open_page,
    recent_entries, toggle_pin,
};
use crate::files::FolderActivity;
use crate::history::{FolderHistory, Trend};
use crate::ui::icons;
use crate::ui::theme::{
    BUTTON, CONTROL_BG, DIALOG_TITLE, FIELD_BG, FIELD_BORDER, KEYCAP, LIST_NAME, MENU_BG,
    MENU_BORDER, META, MUTED, SECONDARY, SECTION, SEPARATOR, TAB, TAB_ACTIVE, TEXT, Width, theme,
};

pub(crate) fn recent_page(s: &Fnav, width: Width) -> El {
    let now = now_secs();
    let entries = recent_entries(s);
    let pad = page_padding(width);
    let mut inner = col()
        .w_full()
        .min_w(0.0)
        .px(pad)
        .pt(18.0)
        .pb(24.0)
        .child(page_header(s, width));
    if entries.is_empty() {
        inner = inner.child(empty_state(s, "No recent folders yet"));
    } else {
        let hero = entries[0];
        let mut chip_index = 1usize;
        inner = inner.child(hero_card(s, hero, width, now, &mut chip_index).mt(16.0));
        let rows = &entries[1..];
        if !rows.is_empty() {
            inner = inner.child(
                text("BEFORE THAT")
                    .font(SECTION)
                    .color(MUTED)
                    .mt(20.0)
                    .mb(2.0),
            );
            for (index, folder) in rows.iter().enumerate() {
                if index > 0 {
                    inner = inner.child(el().h(1.0).w_full().fill(SEPARATOR));
                }
                inner = inner.child(recent_row(
                    s,
                    folder,
                    index + 1,
                    width,
                    now,
                    &mut chip_index,
                ));
            }
        }
    }
    col()
        .key("recent-page")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(inner)
}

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

fn page_padding(width: Width) -> f32 {
    match width {
        Width::Tiny => 14.0,
        _ => 24.0,
    }
}

fn page_header(s: &Fnav, width: Width) -> El {
    let hint = match s.page {
        Page::Recent => "Press 1–5 to jump",
        Page::Frequent => "Last 14 days · press 1–6 to jump",
        Page::Folder => "",
    };
    let hint_el = text(hint).font(META).color(SECONDARY);
    let clear = clear_button(s);
    let hint_slot = row()
        .grow(1.0)
        .min_w(0.0)
        .justify_end()
        .child(hint_el.truncate().shrink());
    if width == Width::Tiny {
        col()
            .w_full()
            .min_w(0.0)
            .gap(10.0)
            .child(page_switch(s, true))
            .child(
                row()
                    .w_full()
                    .min_w(0.0)
                    .gap(10.0)
                    .center_y()
                    .child(hint_slot)
                    .child(clear),
            )
    } else {
        row()
            .w_full()
            .min_w(0.0)
            .gap(14.0)
            .center_y()
            .child(page_switch(s, false))
            .child(hint_slot)
            .child(clear)
    }
}

fn page_switch(s: &Fnav, compact: bool) -> El {
    let mut group = row()
        .radius(9.0)
        .border(1.0, FIELD_BORDER)
        .padding(3.0)
        .gap(2.0)
        .center_y();
    for (page, label, glyph, key) in [
        (Page::Recent, "Recent", &icons::CLOCK, "page-recent"),
        (
            Page::Frequent,
            "Frequent",
            &icons::TRENDING_UP,
            "page-frequent",
        ),
    ] {
        let active = s.page == page;
        group = group.child(
            row()
                .key(key)
                .h(28.0)
                .px(if compact { 7.0 } else { 12.0 })
                .radius(7.0)
                .gap(6.0)
                .center_y()
                .fill(if active {
                    CONTROL_BG
                } else {
                    Color::TRANSPARENT
                })
                .hover(CONTROL_BG)
                .press_scale(0.97)
                .role("button")
                .label(label)
                .help(label)
                .child(icon(glyph, 14.0).color(if active { TEXT } else { SECONDARY }))
                .child(
                    text(label)
                        .font(if active { TAB_ACTIVE } else { TAB })
                        .color(if active { TEXT } else { SECONDARY }),
                )
                .on_press(move |s: &mut Fnav| open_page(s, page)),
        );
    }
    group
}

fn clear_button(s: &Fnav) -> El {
    let t = theme();
    let enabled = !s.history.folders.is_empty();
    let button = el()
        .key("clear-history")
        .h(30.0)
        .px(10.0)
        .radius(6.0)
        .center()
        .role("button")
        .label("Clear history")
        .help("Clear history")
        .child(
            text("Clear history")
                .font(META)
                .color(if enabled { SECONDARY } else { MUTED }),
        );
    if enabled {
        button
            .hover(t.hover)
            .press(t.press)
            .press_scale(0.97)
            .on_press(|s: &mut Fnav| clear_history(s))
    } else {
        button.disabled(true).dim(0.5)
    }
}

fn empty_state(s: &Fnav, empty: &str) -> El {
    let message = if s.search.text.trim().is_empty() {
        empty.to_owned()
    } else {
        format!("No folders match “{}”.", s.search.text.trim())
    };
    col()
        .w_full()
        .min_w(0.0)
        .py(72.0)
        .center()
        .child(text(message).font(META).color(SECONDARY))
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

fn hero_card(
    s: &Fnav,
    folder: &FolderHistory,
    width: Width,
    now: u64,
    chip_index: &mut usize,
) -> El {
    let t = theme();
    let path = folder.path.clone();
    let name = folder_name(&path);
    let navigate_path = path.clone();
    let resume_path = path.clone();
    let nested = last_nested(s, &path);
    let activity = s.activity_items.get(&path);
    let caption = format!(
        "Pick up where you left off · {}",
        age_with_ago(folder.last_visit, now)
    );
    let mut body = col().w_full().min_w(0.0).gap(10.0).child(
        text(caption)
            .w_full()
            .min_w(0.0)
            .truncate()
            .font(META)
            .color(SECONDARY),
    );
    let name_and_path = col().grow(1.0).min_w(0.0).gap(3.0).child(
        row()
            .w_full()
            .min_w(0.0)
            .gap(9.0)
            .items_center()
            .child(icon(&icons::FOLDER, 18.0).color(SECONDARY))
            .child(text(name.clone()).truncate().font(DIALOG_TITLE).color(TEXT))
            .child(
                text(display_path(&path))
                    .truncate()
                    .shrink()
                    .font(META)
                    .color(SECONDARY),
            ),
    );
    if width == Width::Tiny {
        body = body.child(
            col()
                .w_full()
                .min_w(0.0)
                .gap(10.0)
                .child(name_and_path)
                .child(resume_button(resume_path)),
        );
    } else {
        body = body.child(
            row()
                .w_full()
                .min_w(0.0)
                .gap(10.0)
                .items_center()
                .child(name_and_path)
                .child(resume_button(resume_path)),
        );
    }
    body = body.child(el().h(1.0).w_full().fill(SEPARATOR).my(4.0));
    body = body.child(change_row(
        activity,
        nested.as_deref(),
        3,
        "recent-chip",
        chip_index,
        width == Width::Tiny,
    ));
    col()
        .key("recent-hero")
        .w_full()
        .min_w(0.0)
        .radius(12.0)
        .fill(FIELD_BG)
        .border(1.0, MENU_BORDER)
        .padding(18.0)
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(name)
        .help(display_path(&path))
        .on_press(move |s: &mut Fnav| navigate(s, navigate_path.clone()))
        .child(body)
}

fn resume_button(path: PathBuf) -> El {
    el().key("recent-resume")
        .h(34.0)
        .px(14.0)
        .radius(8.0)
        .gap(8.0)
        .center_y()
        .fill(TEXT)
        .press_scale(0.97)
        .role("button")
        .label("Resume")
        .help("Resume")
        .child(text("Resume").font(BUTTON).color(Color::BLACK))
        .child(text("↵").font(BUTTON).color(Color::BLACK))
        .on_press(move |s: &mut Fnav| navigate(s, path.clone()))
}

fn recent_row(
    s: &Fnav,
    folder: &FolderHistory,
    rank: usize,
    width: Width,
    now: u64,
    chip_index: &mut usize,
) -> El {
    let t = theme();
    let path = folder.path.clone();
    let name = folder_name(&path);
    let pinned = s.pinned.iter().any(|pinned| pinned == &path);
    let navigate_path = path.clone();
    let pin_path = path.clone();
    let activity = s.activity_items.get(&path);
    let time = age_short(folder.last_visit, now);
    let pin_key = format!("recent-pin-{name}");
    let title_row = row()
        .w_full()
        .min_w(0.0)
        .gap(9.0)
        .items_center()
        .child(icon(&icons::FOLDER, 16.0).color(SECONDARY))
        .child(
            text(name.clone())
                .truncate()
                .shrink()
                .font(LIST_NAME)
                .color(TEXT),
        )
        .child(
            text(display_path(&path))
                .truncate()
                .shrink()
                .font(META)
                .color(SECONDARY),
        );
    let compact = width == Width::Tiny;
    let change = change_row(activity, None, 3, "recent-chip", chip_index, compact);
    let key = format!("recent-row-{name}");
    let help = display_path(&path);
    if compact {
        let top = row()
            .w_full()
            .min_w(0.0)
            .gap(8.0)
            .items_center()
            .child(text(time).truncate().shrink().font(META).color(SECONDARY))
            .child(rank_box(rank))
            .child(title_row.grow(1.0).min_w(0.0))
            .child(pin_button(pin_key, pinned, pin_path));
        return col()
            .key(key)
            .w_full()
            .min_w(0.0)
            .py(12.0)
            .gap(6.0)
            .hover(t.hover)
            .press(t.press)
            .role("button")
            .label(name)
            .help(help)
            .on_press(move |s: &mut Fnav| navigate(s, navigate_path.clone()))
            .child(top)
            .child(change);
    }
    let content = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .child(title_row)
        .child(change);
    row()
        .key(key)
        .w_full()
        .min_w(0.0)
        .py(12.0)
        .gap(10.0)
        .items_center()
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(name)
        .help(help)
        .on_press(move |s: &mut Fnav| navigate(s, navigate_path.clone()))
        .child(
            row()
                .w(52.0)
                .shrink()
                .child(text(time).font(META).color(SECONDARY)),
        )
        .child(rank_box(rank))
        .child(content)
        .child(pin_button(pin_key, pinned, pin_path))
}

fn change_row(
    activity: Option<&FolderActivity>,
    prefix: Option<&str>,
    limit: usize,
    chip_prefix: &str,
    chip_index: &mut usize,
    compact: bool,
) -> El {
    let summary = activity_text(activity);
    let (chips, extra, has_changes) = activity_files(activity, limit);
    let summary_color = if has_changes { TEXT } else { MUTED };
    if compact {
        let mut block = col().w_full().min_w(0.0).gap(4.0);
        if let Some(nested) = prefix {
            block = block.child(
                text(format!("You were on {nested}"))
                    .w_full()
                    .min_w(0.0)
                    .truncate()
                    .font(META)
                    .color(SECONDARY),
            );
        }
        let mut summary_line = row().w_full().min_w(0.0).gap(6.0).items_center();
        if prefix.is_some() || has_changes {
            summary_line = summary_line.child(text("•").font(META).color(MUTED));
        }
        summary_line = summary_line.child(
            text(summary)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(META)
                .color(summary_color),
        );
        block = block.child(summary_line);
        let has_chips = !chips.is_empty() || extra > 0;
        let mut chip_row = row().w_full().min_w(0.0).flex_wrap().gap(6.0);
        for chip in chips {
            let key = format!("{chip_prefix}-{}", *chip_index);
            *chip_index += 1;
            chip_row = chip_row.child(file_chip(key, &chip));
        }
        if extra > 0 {
            chip_row = chip_row.child(text(format!("+{extra}")).font(META).color(SECONDARY));
        }
        if has_chips {
            block = block.child(chip_row);
        }
        return block;
    }
    let mut line = row()
        .w_full()
        .min_w(0.0)
        .flex_wrap()
        .gap(6.0)
        .items_center();
    if let Some(nested) = prefix {
        line = line
            .child(
                text(format!("You were on {nested}"))
                    .truncate()
                    .shrink()
                    .font(META)
                    .color(SECONDARY),
            )
            .child(text("•").font(META).color(MUTED));
    } else if has_changes {
        line = line.child(text("•").font(META).color(MUTED));
    }
    line = line.child(
        text(summary)
            .truncate()
            .shrink()
            .font(META)
            .color(summary_color),
    );
    for chip in chips {
        let key = format!("{chip_prefix}-{}", *chip_index);
        *chip_index += 1;
        line = line.child(file_chip(key, &chip));
    }
    if extra > 0 {
        line = line.child(text(format!("+{extra}")).font(META).color(SECONDARY));
    }
    line
}

fn activity_text(activity: Option<&FolderActivity>) -> String {
    let Some(item) = activity else {
        return "Checking for changes…".into();
    };
    if item.error.is_some() {
        return "Couldn't check for changes".into();
    }
    let mut parts = Vec::new();
    if !item.changed.is_empty() {
        parts.push(format!("{} changed", item.changed.len()));
    }
    if !item.new.is_empty() {
        parts.push(format!("{} new", item.new.len()));
    }
    if parts.is_empty() {
        "No changes since you left".into()
    } else {
        parts.join(" · ")
    }
}

fn activity_files(activity: Option<&FolderActivity>, limit: usize) -> (Vec<String>, usize, bool) {
    let Some(item) = activity else {
        return (Vec::new(), 0, false);
    };
    if item.error.is_some() {
        return (Vec::new(), 0, false);
    }
    let files: Vec<&String> = item.changed.iter().chain(item.new.iter()).collect();
    let has_changes = !files.is_empty();
    let shown = files
        .iter()
        .take(limit)
        .map(|name| clip(name, 26))
        .collect();
    let extra = files.len().saturating_sub(limit);
    (shown, extra, has_changes)
}

fn last_nested(s: &Fnav, folder: &Path) -> Option<String> {
    for entry in s.history.recent() {
        let Ok(relative) = entry.path.strip_prefix(folder) else {
            continue;
        };
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .filter(|part| !part.is_empty())
            .collect();
        if !parts.is_empty() {
            return Some(format!("{}/", parts.join("/")));
        }
    }
    None
}

fn rank_box(rank: usize) -> El {
    el().size(22.0, 22.0)
        .shrink()
        .radius(5.0)
        .border(1.0, FIELD_BORDER)
        .center()
        .child(text(rank.to_string()).font(KEYCAP).color(SECONDARY))
}

fn pin_button(key: String, pinned: bool, path: PathBuf) -> El {
    let t = theme();
    let label = if pinned {
        "Unpin from sidebar"
    } else {
        "Pin to sidebar"
    };
    el().key(key)
        .size(26.0, 26.0)
        .shrink()
        .radius(6.0)
        .center()
        .fill(Color::TRANSPARENT)
        .hover(t.hover)
        .press(t.press)
        .press_scale(0.94)
        .role("button")
        .label(label)
        .help(label)
        .child(icon(&icons::PIN, 14.0).color(if pinned { TEXT } else { SECONDARY }))
        .on_press(move |s: &mut Fnav| toggle_pin(s, &path))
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

fn file_chip(key: String, name: &str) -> El {
    el().key(key)
        .h(24.0)
        .px(8.0)
        .radius(5.0)
        .border(1.0, FIELD_BORDER)
        .center()
        .child(text(name.to_owned()).font(KEYCAP).color(SECONDARY))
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

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

fn display_path(path: &Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(relative) if relative.as_os_str().is_empty() => "~".into(),
        Ok(relative) => format!("~/{}", relative.display()),
        Err(_) => path.display().to_string(),
    }
}

fn clip(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Short row time: `3m`, `1h`, `Yesterday`, `4d`. Zero means a legacy visit with no time.
pub(crate) fn age_short(last_visit: u64, now: u64) -> String {
    if last_visit == 0 {
        return "Earlier".into();
    }
    let secs = now.saturating_sub(last_visit);
    match secs {
        0..=59 => "now".into(),
        60..=3_599 => format!("{}m", (secs / 60).max(1)),
        3_600..=86_399 => format!("{}h", secs / 3_600),
        86_400..=172_799 => "Yesterday".into(),
        172_800..=2_591_999 => format!("{}d", secs / 86_400),
        2_592_000..=31_535_999 => format!("{}mo", secs / 2_592_000),
        _ => format!("{}y", secs / 31_536_000),
    }
}

fn age_with_ago(last_visit: u64, now: u64) -> String {
    if last_visit == 0 {
        return "Earlier".into();
    }
    let secs = now.saturating_sub(last_visit);
    if secs < 60 {
        return "just now".into();
    }
    let short = age_short(last_visit, now);
    if short == "Yesterday" {
        short
    } else {
        format!("{short} ago")
    }
}
