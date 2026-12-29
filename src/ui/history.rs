//! Shared pieces of the Recent and Frequent pages: the page header, change rows, and helpers.

use std::path::{Path, PathBuf};

use rune::{Color, El, col, el, icon, row, text};

use crate::app::{Fnav, home, toggle_pin};
use crate::files::FolderActivity;
use crate::navigation::{Page, clear_history, open_page};
use crate::ui::icons;
use crate::ui::theme::{
    CONTROL_BG, FIELD_BORDER, KEYCAP, META, MUTED, SECONDARY, TAB, TAB_ACTIVE, TEXT, Width, theme,
};

pub(super) fn page_padding(width: Width) -> f32 {
    match width {
        Width::Tiny => 14.0,
        _ => 24.0,
    }
}

pub(super) fn page_header(s: &Fnav, width: Width) -> El {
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

pub(super) fn empty_state(s: &Fnav, empty: &str) -> El {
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

pub(super) fn change_row(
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

pub(super) fn rank_box(rank: usize) -> El {
    el().size(22.0, 22.0)
        .shrink()
        .radius(5.0)
        .border(1.0, FIELD_BORDER)
        .center()
        .child(text(rank.to_string()).font(KEYCAP).color(SECONDARY))
}

pub(super) fn pin_button(key: String, pinned: bool, path: PathBuf) -> El {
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

fn file_chip(key: String, name: &str) -> El {
    el().key(key)
        .h(24.0)
        .px(8.0)
        .radius(5.0)
        .border(1.0, FIELD_BORDER)
        .center()
        .child(text(name.to_owned()).font(KEYCAP).color(SECONDARY))
}

pub(super) fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

pub(super) fn display_path(path: &Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(relative) if relative.as_os_str().is_empty() => "~".into(),
        Ok(relative) => format!("~/{}", relative.display()),
        Err(_) => path.display().to_string(),
    }
}

pub(super) fn clip(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Short row time: `3m`, `1h`, `Yesterday`, `4d`. Zero means a legacy visit with no time.
pub(super) fn age_short(last_visit: u64, now: u64) -> String {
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

pub(super) fn age_with_ago(last_visit: u64, now: u64) -> String {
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
