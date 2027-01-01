use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{Color, El, ScrollSpec, col, el, icon, oklch, row, text};

use crate::actions::{copy_properties_path, open_path};
use crate::app::{Fnav, FolderContents, PropertiesPanel, close_properties, home};
use crate::files::{EntryKind, FileProperties};
use crate::navigation::Page;
use crate::ui::icons;
use crate::ui::list::human_size;
use crate::ui::theme::{
    BUTTON, CANCEL_BORDER, DIALOG_BODY, DIALOG_TITLE, LIST_NAME, META, MUTED, SECONDARY, SECTION,
    SEPARATOR, SIDEBAR_BG, TEXT, WARNING, theme,
};
use crate::ui::widgets::icon_button;

const PANEL_WIDTH: f32 = 288.0;

pub(crate) fn panel(s: &Fnav) -> Option<El> {
    if s.page != Page::Folder {
        return None;
    }
    let properties = s.properties.as_ref()?;
    Some(panel_view(properties))
}

fn panel_view(panel: &PropertiesPanel) -> El {
    col()
        .key("properties-panel")
        .w(PANEL_WIDTH)
        .h_full()
        .min_h(0.0)
        .fill(SIDEBAR_BG)
        .child(header())
        .child(el().h(1.0).w_full().fill(SEPARATOR))
        .child(body(panel))
        .child(el().h(1.0).w_full().fill(SEPARATOR))
        .child(footer(panel.path.clone()))
}

fn header() -> El {
    row()
        .key("properties-header")
        .w_full()
        .h(48.0)
        .shrink()
        .pl(16.0)
        .pr(10.0)
        .center_y()
        .child(
            text("Properties")
                .grow(1.0)
                .min_w(0.0)
                .font(DIALOG_TITLE)
                .color(TEXT)
                .truncate(),
        )
        .child(
            icon_button(
                "Close properties",
                &icons::CLOSE,
                16.0,
                SECONDARY,
                |s, tx| {
                    close_properties(s);
                    tx.instant();
                },
            )
            .key("properties-close"),
        )
}

fn body(panel: &PropertiesPanel) -> El {
    let mut body = col()
        .key("properties-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    match &panel.properties {
        Ok(properties) => {
            body = body
                .child(identity(properties))
                .child(details(panel, properties))
                .child(dates_section(properties))
                .child(permissions_section(properties));
        }
        Err(error) => {
            body = body.child(
                text(error.clone())
                    .key("properties-error")
                    .px(16.0)
                    .py(14.0)
                    .wrap()
                    .font(DIALOG_BODY)
                    .color(WARNING),
            );
        }
    }
    body
}

fn identity(properties: &FileProperties) -> El {
    let glyph = match properties.kind {
        EntryKind::Folder => &icons::FOLDER,
        _ => icons::file(&properties.name),
    };
    row()
        .key("properties-identity")
        .w_full()
        .px(16.0)
        .pt(14.0)
        .gap(10.0)
        .center_y()
        .child(
            icon(glyph, 22.0).color(if properties.kind == EntryKind::Folder {
                TEXT
            } else {
                SECONDARY
            }),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text(properties.name.clone())
                        .font(LIST_NAME)
                        .color(TEXT)
                        .truncate(),
                )
                .child(
                    text(type_description(properties))
                        .font(META)
                        .color(SECONDARY)
                        .truncate(),
                ),
        )
}

fn details(panel: &PropertiesPanel, properties: &FileProperties) -> El {
    let mut section = col().w_full().px(16.0).pt(14.0).gap(10.0);
    if properties.kind == EntryKind::Folder {
        let (value, note) = contents_text(panel.contents.as_ref());
        section = section.child(property_row("Contents", value));
        if let Some(note) = note {
            section = section.child(
                text(note)
                    .key("properties-contents-note")
                    .wrap()
                    .font(META)
                    .color(MUTED),
            );
        }
    } else {
        let size = format!(
            "{} {} bytes",
            human_size(properties.size, 1),
            group_digits(properties.size)
        );
        section = section.child(property_row("Size", size));
    }
    section.child(property_row(
        "Location",
        abbreviate_home(&properties.path, &home()),
    ))
}

fn contents_text(contents: Option<&FolderContents>) -> (String, Option<&'static str>) {
    let Some(contents) = contents else {
        return (
            "Calculating…".to_owned(),
            Some("Closing this cancels the size count."),
        );
    };
    if contents.error.is_some() {
        return ("Couldn't read contents".to_owned(), None);
    }
    let items = items_count(contents.progress.items);
    let bytes = human_size(contents.progress.bytes, 0);
    if contents.done {
        (format!("{items} · {bytes}"), None)
    } else {
        (
            format!("Calculating… {items} · {bytes} so far"),
            Some("Closing this cancels the size count."),
        )
    }
}

fn dates_section(properties: &FileProperties) -> El {
    let now = SystemTime::now();
    col()
        .w_full()
        .px(16.0)
        .pt(18.0)
        .gap(10.0)
        .child(section_label("DATES"))
        .child(date_row("Modified", properties.modified, now))
        .child(date_row("Accessed", properties.accessed, now))
        .child(date_row("Created", properties.created, now))
}

fn date_row(label: &'static str, time: Option<SystemTime>, now: SystemTime) -> El {
    let mut row = row()
        .key(format!("property-{}", label.to_ascii_lowercase()))
        .w_full()
        .gap(8.0)
        .child(text(label).w(62.0).font(META).color(SECONDARY));
    match time {
        Some(time) => {
            row = row.child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        text(relative_date(time, now))
                            .wrap()
                            .font(DIALOG_BODY)
                            .color(TEXT),
                    )
                    .child(text(format_utc(time)).wrap().font(META).color(MUTED)),
            );
        }
        None => {
            row = row.child(text("Unknown").font(DIALOG_BODY).color(SECONDARY));
        }
    }
    row
}

fn permissions_section(properties: &FileProperties) -> El {
    let Some(mode) = properties.mode else {
        let label = properties
            .permissions
            .clone()
            .unwrap_or_else(|| "Unavailable".to_owned());
        return col()
            .key("permissions")
            .w_full()
            .px(16.0)
            .pt(18.0)
            .gap(8.0)
            .child(section_label("PERMISSIONS"))
            .child(text(label).wrap().font(DIALOG_BODY).color(TEXT));
    };
    let owner = properties
        .owner
        .clone()
        .unwrap_or_else(|| "Unavailable".to_owned());
    let group = properties
        .group
        .clone()
        .unwrap_or_else(|| "Unavailable".to_owned());
    col()
        .key("permissions")
        .w_full()
        .px(16.0)
        .pt(18.0)
        .gap(8.0)
        .child(section_label(format!(
            "PERMISSIONS · {:03o}",
            mode & 0o7777
        )))
        .child(property_row("Owner", owner))
        .child(property_row("Group", group))
        .child(permission_matrix(mode))
}

fn permission_matrix(mode: u32) -> El {
    let mut matrix = col().key("perm-matrix").w_full().gap(4.0);
    matrix = matrix.child(
        row()
            .w_full()
            .center_y()
            .child(el().w(70.0))
            .child(matrix_cell(text("Read").font(META).color(MUTED)))
            .child(matrix_cell(text("Write").font(META).color(MUTED)))
            .child(matrix_cell(text("Run").font(META).color(MUTED))),
    );
    for (label, shift) in [("Owner", 6), ("Group", 3), ("Others", 0)] {
        let mut line = row()
            .key(format!("perm-{}-row", label.to_ascii_lowercase()))
            .w_full()
            .center_y()
            .child(text(label).w(70.0).font(META).color(SECONDARY));
        for (slug, bit) in [("read", 2), ("write", 1), ("exec", 0)] {
            let allowed = mode & (1 << (shift + bit)) != 0;
            let glyph = if allowed {
                &icons::CHECK
            } else {
                &icons::MINUS
            };
            let cell = icon(glyph, 14.0)
                .key(format!("perm-{}-{slug}", label.to_ascii_lowercase()))
                .label(if allowed { "Allowed" } else { "Not allowed" })
                .color(if allowed { TEXT } else { MUTED });
            line = line.child(matrix_cell(cell));
        }
        matrix = matrix.child(line);
    }
    matrix
}

fn matrix_cell(content: El) -> El {
    row().w(46.0).justify_center().child(content)
}

fn property_row(label: &'static str, value: String) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(text(label).w(62.0).font(META).color(SECONDARY))
        .child(
            text(value)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .font(DIALOG_BODY)
                .color(TEXT),
        )
}

fn section_label(label: impl Into<String>) -> El {
    text(label.into()).font(SECTION).color(MUTED)
}

fn footer(path: PathBuf) -> El {
    row()
        .key("properties-footer")
        .w_full()
        .h(54.0)
        .shrink()
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(primary_button(
            "properties-open",
            "Open",
            move |s: &mut Fnav| open_path(s, &path),
        ))
        .child(outline_button(
            "properties-copy-path",
            "Copy path",
            |s, tx| copy_properties_path(s, tx),
        ))
}

fn primary_button(key: &'static str, label: &'static str, f: impl Fn(&mut Fnav) + 'static) -> El {
    el().key(key)
        .h(34.0)
        .px(14.0)
        .grow(1.0)
        .radius(8.0)
        .center()
        .fill(Color::WHITE)
        .hover(oklch(0.9, 0.0, 0.0))
        .press(oklch(0.8, 0.0, 0.0))
        .press_scale(0.97)
        .role("button")
        .label(label)
        .help(label)
        .child(text(label).font(BUTTON).color(Color::BLACK))
        .on_press(f)
}

fn outline_button(
    key: &'static str,
    label: &'static str,
    f: impl Fn(&mut Fnav, &mut rune::Tx) + 'static,
) -> El {
    el().key(key)
        .h(34.0)
        .px(14.0)
        .grow(1.0)
        .radius(8.0)
        .center()
        .border(1.0, CANCEL_BORDER)
        .hover(theme().hover)
        .press(theme().press)
        .press_scale(0.97)
        .role("button")
        .label(label)
        .help(label)
        .child(text(label).font(BUTTON).color(TEXT))
        .on_press(f)
}

fn type_description(properties: &FileProperties) -> String {
    match properties.kind {
        EntryKind::Folder => properties.kind.label().to_owned(),
        EntryKind::Other => properties.kind.label().to_owned(),
        EntryKind::File => {
            let extension = properties
                .path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.to_ascii_lowercase());
            match extension.as_deref() {
                Some("md" | "markdown") => "Markdown document",
                Some("txt" | "text" | "log") => "Text document",
                Some("pdf") => "PDF document",
                Some(
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tif"
                    | "tiff" | "avif" | "heic",
                ) => "Image",
                Some("mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus") => "Audio",
                Some("mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v") => "Video",
                Some("zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst") => {
                    "Archive"
                }
                Some("rs") => "Rust source",
                Some("py") => "Python source",
                Some("json") => "JSON file",
                Some("toml") => "TOML file",
                Some("yaml" | "yml") => "YAML file",
                _ => "File",
            }
            .to_owned()
        }
    }
}

fn abbreviate_home(path: &Path, home: &Path) -> String {
    let Ok(relative) = path.strip_prefix(home) else {
        return path.display().to_string();
    };
    if relative.as_os_str().is_empty() {
        return "~".to_owned();
    }
    format!("~{}{}", std::path::MAIN_SEPARATOR, relative.display())
}

fn items_count(items: u64) -> String {
    if items == 1 {
        "1 item".to_owned()
    } else {
        format!("{} items", group_digits(items))
    }
}

fn group_digits(value: u64) -> String {
    let raw = value.to_string();
    let mut grouped = String::with_capacity(raw.len() + raw.len() / 3);
    for (index, ch) in raw.chars().enumerate() {
        if index > 0 && (raw.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    grouped
}

fn relative_date(time: SystemTime, now: SystemTime) -> String {
    let seconds = now.duration_since(time).unwrap_or(Duration::ZERO).as_secs();
    match seconds {
        0..=44 => "just now".to_owned(),
        45..=89 => "1 minute ago".to_owned(),
        90..=3_599 => format!("{} minutes ago", seconds / 60),
        3_600..=7_199 => "1 hour ago".to_owned(),
        7_200..=86_399 => format!("{} hours ago", seconds / 3_600),
        86_400..=172_799 => "1 day ago".to_owned(),
        172_800..=2_591_999 => format!("{} days ago", seconds / 86_400),
        2_592_000..=5_183_999 => "1 month ago".to_owned(),
        5_184_000..=31_535_999 => format!("{} months ago", seconds / 2_592_000),
        31_536_000..=63_071_999 => "1 year ago".to_owned(),
        _ => format!("{} years ago", seconds / 31_536_000),
    }
}

pub(crate) fn format_utc(time: SystemTime) -> String {
    let seconds = unix_seconds(time);
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = of_day / 3_600;
    let minute = (of_day % 3_600) / 60;
    let second = of_day % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn unix_seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() as i64,
        Err(error) => {
            let duration = error.duration();
            let seconds = duration.as_secs() as i64;
            if duration.subsec_nanos() > 0 {
                -seconds - 1
            } else {
                -seconds
            }
        }
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}
