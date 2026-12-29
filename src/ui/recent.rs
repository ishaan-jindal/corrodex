//! The Recent page: the hero card and the recent rows below it.

use std::path::{Path, PathBuf};

use rune::{Color, El, ScrollSpec, col, el, icon, row, text};

use super::history::{
    age_short, age_with_ago, change_row, display_path, empty_state, folder_name, page_header,
    page_padding, pin_button, rank_box,
};
use crate::app::Fnav;
use crate::history::{FolderHistory, now_secs};
use crate::navigation::{navigate, recent_entries};
use crate::ui::icons;
use crate::ui::theme::{
    BUTTON, DIALOG_TITLE, FIELD_BG, LIST_NAME, MENU_BORDER, META, MUTED, SECONDARY, SECTION,
    SEPARATOR, TEXT, Width, theme,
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
