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
