//! The app's icon set: 16 pt stroke glyphs drawn in the element's colour.

use rune::Icon;

pub(crate) static UP: Icon = Icon {
    name: "up",
    view: 16.0,
    body: r#"<path d="M8 13.5V2.5M3.25 7.25L8 2.5L12.75 7.25" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(crate) static NEW_FOLDER: Icon = Icon {
    name: "new-folder",
    view: 16.0,
    body: r#"<path d="M1.75 4.5C1.75 3.95 2.2 3.5 2.75 3.5H6L7.5 5H13.25C13.8 5 14.25 5.45 14.25 6V12C14.25 12.55 13.8 13 13.25 13H2.75C2.2 13 1.75 12.55 1.75 12V4.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M8 7.25V10.75M6.25 9H9.75" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static EYE: Icon = Icon {
    name: "eye",
    view: 16.0,
    body: r#"<path d="M1.5 8C3.5 4.75 5.6 3.5 8 3.5C10.4 3.5 12.5 4.75 14.5 8C12.5 11.25 10.4 12.5 8 12.5C5.6 12.5 3.5 11.25 1.5 8Z" stroke="currentColor" stroke-linejoin="round"/><circle cx="8" cy="8" r="1.75" stroke="currentColor"/>"#,
};

pub(crate) static EYE_OFF: Icon = Icon {
    name: "eye-off",
    view: 16.0,
    body: r#"<path d="M1.5 8C3.5 4.75 5.6 3.5 8 3.5C10.4 3.5 12.5 4.75 14.5 8C12.5 11.25 10.4 12.5 8 12.5C5.6 12.5 3.5 11.25 1.5 8Z" stroke="currentColor" stroke-linejoin="round"/><circle cx="8" cy="8" r="1.75" stroke="currentColor"/><path d="M2.5 2.5L13.5 13.5" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static REFRESH: Icon = Icon {
    name: "refresh",
    view: 16.0,
    body: r#"<polyline points="15.33 2.67 15.33 6.67 11.33 6.67" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/><path d="M13.66 10A6 6 0 1 1 12.25 3.76L15.33 6.67" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(crate) static RENAME: Icon = Icon {
    name: "rename",
    view: 16.0,
    body: r#"<path d="M2.5 13.5L2.9 11L10.9 3C11.4 2.5 12.2 2.5 12.7 3L13 3.3C13.5 3.8 13.5 4.6 13 5.1L5 13.1L2.5 13.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M9.5 4.5L11.5 6.5" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static COPY: Icon = Icon {
    name: "copy",
    view: 16.0,
    body: r#"<rect x="6" y="6" width="8.66" height="8.66" rx="1.33" stroke="currentColor"/><path d="M3.33 10H2.67C1.93 10 1.34 9.4 1.34 8.67V2.67C1.34 1.93 1.93 1.34 2.67 1.34H8.67C9.4 1.34 10 1.93 10 2.67V3.33" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static CUT: Icon = Icon {
    name: "cut",
    view: 16.0,
    body: r#"<circle cx="4" cy="11.5" r="1.75" stroke="currentColor"/><circle cx="4" cy="4.5" r="1.75" stroke="currentColor"/><path d="M5.3 5.6L13 12.5M5.3 10.4L13 3.5" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static DELETE: Icon = Icon {
    name: "delete",
    view: 16.0,
    body: r#"<path d="M2.5 4.5H13.5M5.5 4.5V2.75C5.5 2.34 5.84 2 6.25 2H9.75C10.16 2 10.5 2.34 10.5 2.75V4.5M4 4.5L4.65 13.1C4.7 13.6 5.11 14 5.62 14H10.38C10.89 14 11.3 13.6 11.35 13.1L12 4.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/><path d="M6.5 7V11.5M9.5 7V11.5" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static LINK: Icon = Icon {
    name: "link",
    view: 16.0,
    body: r#"<path d="M6.5 9.5L9.5 6.5" stroke="currentColor" stroke-linecap="round"/><path d="M7.25 4.75L8.75 3.25A2.47 2.47 0 0 1 12.25 6.75L10.75 8.25" stroke="currentColor" stroke-linecap="round"/><path d="M8.75 11.25L7.25 12.75A2.47 2.47 0 0 1 3.75 9.25L5.25 7.75" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static PASTE: Icon = Icon {
    name: "paste",
    view: 16.0,
    body: r#"<rect x="3.5" y="2.5" width="9" height="12" rx="1.5" stroke="currentColor"/><rect x="6" y="1.25" width="4" height="2.5" rx="0.75" stroke="currentColor"/>"#,
};

// ── List rows ────────────────────────────────────────────────────────────────────────────────

pub(crate) static FOLDER: Icon = Icon {
    name: "folder",
    view: 16.0,
    body: r#"<path d="M1.75 4.5C1.75 3.95 2.2 3.5 2.75 3.5H6L7.5 5H13.25C13.8 5 14.25 5.45 14.25 6V12C14.25 12.55 13.8 13 13.25 13H2.75C2.2 13 1.75 12.55 1.75 12V4.5Z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub(crate) static FILE: Icon = Icon {
    name: "file",
    view: 16.0,
    body: r#"<path d="M4 1.5H9.25L12.5 4.75V13.5C12.5 14.05 12.05 14.5 11.5 14.5H4C3.45 14.5 3 14.05 3 13.5V2.5C3 1.95 3.45 1.5 4 1.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M9.25 1.5V4.75H12.5" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub(crate) static CODE: Icon = Icon {
    name: "code",
    view: 16.0,
    body: r#"<path d="M5.5 5L2 8L5.5 11M10.5 5L14 8L10.5 11M9 3L7 13" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(crate) static IMAGE: Icon = Icon {
    name: "image",
    view: 16.0,
    body: r#"<rect x="2" y="3.5" width="12" height="9" rx="1.5" stroke="currentColor"/><circle cx="5.5" cy="6.5" r="1" stroke="currentColor"/><path d="M2.5 12L6.5 8L9 10.5L11 8.5L13.5 11" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub(crate) static AUDIO: Icon = Icon {
    name: "audio",
    view: 16.0,
    body: r#"<path d="M6 12V3.5L12.5 2V10.5" stroke="currentColor" stroke-linejoin="round"/><circle cx="4.5" cy="12" r="1.5" stroke="currentColor"/><circle cx="11" cy="10.5" r="1.5" stroke="currentColor"/>"#,
};

pub(crate) static VIDEO: Icon = Icon {
    name: "video",
    view: 16.0,
    body: r#"<rect x="2" y="3.5" width="12" height="9" rx="2" stroke="currentColor"/><path d="M6.75 6L10.25 8L6.75 10Z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub(crate) static ARCHIVE: Icon = Icon {
    name: "archive",
    view: 16.0,
    body: r#"<rect x="2.5" y="2.5" width="11" height="3" rx="0.75" stroke="currentColor"/><path d="M3.5 5.5V13C3.5 13.55 3.95 14 4.5 14H11.5C12.05 14 12.5 13.55 12.5 13V5.5" stroke="currentColor" stroke-linejoin="round"/><path d="M8 2.5V4M8 5.5V7M8 8.5V10" stroke="currentColor" stroke-linecap="round"/>"#,
};

pub(crate) static DOC: Icon = Icon {
    name: "doc",
    view: 16.0,
    body: r#"<path d="M4 1.5H9.25L12.5 4.75V13.5C12.5 14.05 12.05 14.5 11.5 14.5H4C3.45 14.5 3 14.05 3 13.5V2.5C3 1.95 3.45 1.5 4 1.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M5.5 7.5H10M5.5 9.75H10M5.5 12H8" stroke="currentColor" stroke-linecap="round"/>"#,
};

/// The row icon for a file, by extension; unknown or extensionless names get the plain file.
pub(crate) fn file(name: &str) -> &'static Icon {
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    match ext.as_deref() {
        Some(
            "rs" | "py" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "go" | "c" | "h" | "cc" | "cpp"
            | "hpp" | "java" | "kt" | "rb" | "sh" | "bash" | "zsh" | "fish" | "lua" | "swift"
            | "php" | "sql" | "html" | "htm" | "css" | "scss" | "json" | "toml" | "yaml" | "yml"
            | "xml" | "nix" | "ini" | "cfg" | "conf",
        ) => &CODE,
        Some(
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tif" | "tiff"
            | "avif" | "heic",
        ) => &IMAGE,
        Some("mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus") => &AUDIO,
        Some("mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v") => &VIDEO,
        Some("zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst") => &ARCHIVE,
        Some(
            "pdf" | "doc" | "docx" | "odt" | "txt" | "md" | "markdown" | "rtf" | "log" | "csv",
        ) => &DOC,
        _ => &FILE,
    }
}
