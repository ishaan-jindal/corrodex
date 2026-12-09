//! corrodex: a small file manager. Opens the current folder (or the first argument), lists it,
//! and walks around with the pointer or the keyboard.
//!
//! ```sh
//! cargo run
//! cargo run -- ~/Downloads
//! cargo run -- --snap corrodex.png --scene files   # headless
//! ```

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use rune::tok::{self, TextStyle, type_};
use rune::{
    Align, AppSpec, Color, Cx, El, GrowthSpec, Key, KeyEvent, Latest, PointerPress, ScrollSpec,
    Side, Spring, TextEdit, Transition, Tx, Vec2, Waker, col, el, oklch, oklcha, row, text,
    text_input,
};

mod files;

use files::{Entry, Listing, Op, OpDone};

/// Row pitch, shared by the row builder and the virtual list's estimate.
const ROW_HEIGHT: f32 = 36.0;

/// Folder names carry a little more weight than file names.
const FOLDER: TextStyle = TextStyle::new(13.0, 500.0);

/// Pure black and monochrome: white overlays on black, hairline separators, no hue.
fn theme() -> tok::Theme {
    let mut t = tok::theme(true);
    t.bg = Color::BLACK;
    t.card = oklch(0.19, 0.0, 0.0);
    t.card_border = oklcha(1.0, 0.0, 0.0, 0.07);
    t.text = oklch(0.955, 0.0, 0.0);
    t.text_secondary = oklch(0.72, 0.0, 0.0);
    t.separator = oklcha(1.0, 0.0, 0.0, 0.06);
    t.hover = oklcha(1.0, 0.0, 0.0, 0.04);
    t.press = oklcha(1.0, 0.0, 0.0, 0.07);
    t
}

/// The app's own copy/cut clipboard; the OS clipboard holds text, not files.
#[derive(Clone)]
struct Clip {
    path: PathBuf,
    cut: bool,
}

/// An open context menu: a row's actions, or the empty-space actions, at a window point.
struct Menu {
    target: Option<PathBuf>,
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum PromptKind {
    NewFolder,
    Rename,
    Delete,
}

/// One modal: a name to type, or a permanent delete to confirm.
struct Prompt {
    kind: PromptKind,
    edit: TextEdit,
    target: Option<PathBuf>,
    name: String,
}

struct Fnav {
    dir: PathBuf,
    entries: Vec<Entry>,
    selected: Option<PathBuf>,
    error: Option<String>,
    loading: bool,
    show_hidden: bool,
    clip: Option<Clip>,
    menu: Option<Menu>,
    prompt: Option<Prompt>,
    op: Latest<files::OpDone>,
    op_pending: bool,
    select_after: Option<PathBuf>,
    scan: Latest<Listing>,
    /// Bumped per landed listing so the virtual list re-reads same-folder refreshes.
    revision: u64,
}

fn start_dir() -> PathBuf {
    if let Some(arg) = rune::extra_args().first() {
        let path = PathBuf::from(arg);
        if path.is_dir() {
            return path;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| home())
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn init() -> Fnav {
    Fnav {
        dir: start_dir(),
        entries: Vec::new(),
        selected: None,
        error: None,
        loading: true,
        show_hidden: false,
        clip: None,
        menu: None,
        prompt: None,
        op: Latest::default(),
        op_pending: false,
        select_after: None,
        scan: Latest::default(),
        revision: 0,
    }
}

fn refresh(s: &mut Fnav) {
    s.loading = true;
    s.error = None;
    let request = (s.dir.clone(), s.show_hidden);
    s.scan
        .request(request, |(dir, hidden)| files::scan(dir, hidden));
}

fn navigate(s: &mut Fnav, dir: PathBuf) {
    s.dir = dir;
    s.entries.clear();
    s.selected = None;
    s.menu = None;
    refresh(s);
}

fn up(s: &mut Fnav) {
    if let Some(parent) = s.dir.parent().map(Path::to_path_buf) {
        navigate(s, parent);
    }
}

fn selected_entry(s: &Fnav) -> Option<&Entry> {
    let path = s.selected.as_deref()?;
    s.entries.iter().find(|e| e.path.as_path() == path)
}

fn move_selection(s: &mut Fnav, delta: isize) {
    let len = s.entries.len() as isize;
    if len == 0 {
        s.selected = None;
        return;
    }
    let current = s
        .selected
        .as_ref()
        .and_then(|path| s.entries.iter().position(|e| &e.path == path));
    let next = match (current, delta) {
        (Some(i), _) => (i as isize + delta).rem_euclid(len) as usize,
        (None, d) if d > 0 => 0,
        (None, _) => (len - 1) as usize,
    };
    s.selected = Some(s.entries[next].path.clone());
}

fn select_first(s: &mut Fnav) {
    s.selected = s.entries.first().map(|e| e.path.clone());
}

fn select_last(s: &mut Fnav) {
    s.selected = s.entries.last().map(|e| e.path.clone());
}

/// The element key of a row: the name, prefixed so it can't collide with the list's own keys.
fn row_key(name: &str) -> String {
    format!("entry-{name}")
}

fn reveal_selected(s: &Fnav, tx: &mut Tx) {
    if let Some(entry) = selected_entry(s) {
        tx.scroll_into_view(row_key(&entry.name));
    }
}

fn select_path(s: &mut Fnav, path: &Path) {
    if s.entries.iter().any(|e| e.path == path) {
        s.selected = Some(path.to_path_buf());
    }
}

fn open_path(s: &mut Fnav, path: &Path) {
    let Some(entry) = s.entries.iter().find(|e| e.path == path) else {
        return;
    };
    if entry.dir {
        let dir = entry.path.clone();
        navigate(s, dir);
    } else if let Err(e) = open_file(&entry.path) {
        s.error = Some(format!("Can't open {}: {e}", entry.name));
    }
}

fn open_selected(s: &mut Fnav) {
    if let Some(entry) = selected_entry(s) {
        let path = entry.path.clone();
        open_path(s, &path);
    }
}

fn open_file(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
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

// ── Operations ────────────────────────────────────────────────────────────────────────────────

fn start_op(s: &mut Fnav, op: Op) {
    if s.op_pending {
        return;
    }
    s.op_pending = true;
    s.error = None;
    s.op.request(op, files::run_op);
}

fn copy_selected(s: &mut Fnav, cut: bool) {
    if let Some(entry) = selected_entry(s) {
        s.clip = Some(Clip {
            path: entry.path.clone(),
            cut,
        });
    }
}

fn paste(s: &mut Fnav) {
    let Some(clip) = s.clip.clone() else { return };
    let Some(name) = clip.path.file_name().map(ToOwned::to_owned) else {
        s.error = Some("This item can't be pasted here".into());
        return;
    };
    let target = s.dir.join(&name);
    if target == clip.path {
        s.error = Some("Already in this folder".into());
        return;
    }
    if target.starts_with(&clip.path) {
        s.error = Some("Can't paste a folder into itself".into());
        return;
    }
    start_op(
        s,
        Op::Paste {
            from: clip.path,
            dir: s.dir.clone(),
            cut: clip.cut,
        },
    );
}

fn copy_selected_path(s: &Fnav, tx: &mut Tx) {
    if let Some(entry) = selected_entry(s) {
        tx.copy(entry.path.display().to_string());
    }
}

fn toggle_hidden(s: &mut Fnav) {
    s.show_hidden = !s.show_hidden;
    refresh(s);
}

// ── Prompts ───────────────────────────────────────────────────────────────────────────────────

fn open_name_prompt(s: &mut Fnav, kind: PromptKind, initial: String) {
    let mut edit = TextEdit::new(initial);
    edit.anchor = 0;
    edit.focus = edit.text.len();
    edit.focused = true;
    s.prompt = Some(Prompt {
        kind,
        edit,
        target: None,
        name: String::new(),
    });
}

fn new_folder(s: &mut Fnav) {
    open_name_prompt(s, PromptKind::NewFolder, String::new());
}

fn rename_selected(s: &mut Fnav) {
    let Some(entry) = selected_entry(s) else {
        return;
    };
    let name = entry.name.clone();
    open_name_prompt(s, PromptKind::Rename, name);
}

fn delete_selected(s: &mut Fnav) {
    let Some(entry) = selected_entry(s) else {
        return;
    };
    let mut edit = TextEdit::new("");
    edit.focused = false;
    s.prompt = Some(Prompt {
        kind: PromptKind::Delete,
        edit,
        target: Some(entry.path.clone()),
        name: entry.name.clone(),
    });
}

fn submit_prompt(s: &mut Fnav) {
    let Some(prompt) = s.prompt.take() else {
        return;
    };
    match prompt.kind {
        PromptKind::Delete => {
            let Some(path) = prompt.target else { return };
            if s.clip.as_ref().is_some_and(|clip| clip.path == path) {
                s.clip = None;
            }
            start_op(s, Op::Delete { path });
        }
        PromptKind::NewFolder | PromptKind::Rename => {
            let Some(name) = files::clean_name(&prompt.edit.text) else {
                s.error = Some("Names can't be empty or contain / or \\".into());
                s.prompt = Some(prompt);
                return;
            };
            match prompt.kind {
                PromptKind::NewFolder => {
                    start_op(
                        s,
                        Op::NewFolder {
                            dir: s.dir.clone(),
                            name,
                        },
                    );
                }
                PromptKind::Rename => {
                    let Some(entry) = selected_entry(s) else {
                        return;
                    };
                    if entry.name == name {
                        return;
                    }
                    let from = entry.path.clone();
                    if s.clip.as_ref().is_some_and(|clip| clip.path == from) {
                        s.clip = None;
                    }
                    let to = s.dir.join(&name);
                    start_op(s, Op::Rename { from, to });
                }
                PromptKind::Delete => unreachable!(),
            }
        }
    }
}

// ── Views ─────────────────────────────────────────────────────────────────────────────────────

/// A ghost button: no fill at rest, white overlay on hover and press.
fn tool_button(label: impl Into<String>, f: impl Fn(&mut Fnav) + 'static) -> El {
    let t = theme();
    let label = label.into();
    el().h(28.0)
        .px(10.0)
        .radius(6.0)
        .center()
        .hover(t.hover)
        .press(t.press)
        .press_scale(0.97)
        .role("button")
        .label(label.clone())
        .child(text(label).font(type_::LABEL).color(t.text))
        .on_press(f)
}

fn action_button(label: &'static str, f: impl Fn(&mut Fnav, &mut Tx) + 'static) -> El {
    let t = theme();
    el().h(22.0)
        .px(6.0)
        .radius(4.0)
        .center()
        .hover(t.hover)
        .press(t.press)
        .role("button")
        .label(label)
        .child(text(label).font(type_::LABEL).color(t.text_secondary))
        .on_press_tx(f)
}

fn menu_item(
    key: &'static str,
    label: &'static str,
    f: impl Fn(&mut Fnav, &mut Tx) + 'static,
) -> El {
    let t = theme();
    row()
        .key(key)
        .w_full()
        .h(28.0)
        .px(10.0)
        .radius(5.0)
        .center_y()
        .hover(t.hover)
        .press(t.press)
        .role("menuitem")
        .label(label)
        .child(text(label).font(type_::BODY).color(t.text))
        // No tx.instant(): the menu's exit scale/fade plays on close.
        .on_press_tx(move |s: &mut Fnav, tx: &mut Tx| {
            s.menu = None;
            f(s, tx);
        })
}

/// An out-of-flow zero-size element at the pointer; the menu anchors to it and Rune flips and
/// clamps the overlay to the window edges.
fn menu_anchor(s: &Fnav) -> Option<El> {
    let menu = s.menu.as_ref()?;
    Some(
        el().key("menu-anchor")
            .absolute(menu.x, menu.y)
            .size(0.0, 0.0)
            .a11y_hidden(),
    )
}

fn context_menu(s: &Fnav, t: tok::Theme) -> Option<El> {
    let menu = s.menu.as_ref()?;
    let mut panel = col()
        .key("context")
        .w(190.0)
        .padding(4.0)
        .gap(1.0)
        .radius(8.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .shadow(8.0, 24.0, t.shadow)
        .role("menu")
        .label(if menu.target.is_some() {
            "Actions"
        } else {
            "Folder actions"
        })
        .anchored("menu-anchor", Side::Bottom, Align::Start, 0.0)
        // A secondary press inside the panel must not reach the window's empty-space handler.
        .on_secondary_press(|_: &mut Fnav, _, _: &mut Tx| {})
        // Opens instantly (a press must land on it at once); closes toward its anchor.
        .transition(Transition::scale_anchor(0.96, Vec2::new(1.0, 0.0)));

    match &menu.target {
        Some(path) => {
            let entry = s.entries.iter().find(|e| &e.path == path)?;
            let target = entry.path.clone();
            panel = panel
                .child(menu_item("menu-open", "Open", move |s, _| {
                    open_path(s, &target)
                }))
                .child(menu_item("menu-rename", "Rename", |s, _| {
                    rename_selected(s)
                }))
                .child(el().h(1.0).w_full().my(4.0).fill(t.separator))
                .child(menu_item("menu-copy", "Copy", |s, _| {
                    copy_selected(s, false)
                }))
                .child(menu_item("menu-cut", "Cut", |s, _| copy_selected(s, true)));
            if s.clip.is_some() {
                panel = panel.child(menu_item("menu-paste", "Paste", |s, _| paste(s)));
            }
            panel = panel
                .child(menu_item("menu-copy-path", "Copy path", |s, tx| {
                    copy_selected_path(s, tx)
                }))
                .child(el().h(1.0).w_full().my(4.0).fill(t.separator))
                .child(menu_item("menu-delete", "Delete", |s, _| {
                    delete_selected(s)
                }));
        }
        None => {
            panel = panel.child(menu_item("menu-new-folder", "New folder", |s, _| {
                new_folder(s)
            }));
            if s.clip.is_some() {
                panel = panel.child(menu_item("menu-paste", "Paste", |s, _| paste(s)));
            }
            panel = panel
                .child(el().h(1.0).w_full().my(4.0).fill(t.separator))
                .child(menu_item(
                    "menu-hidden",
                    if s.show_hidden {
                        "Hide hidden"
                    } else {
                        "Show hidden"
                    },
                    |s, _| toggle_hidden(s),
                ))
                .child(menu_item("menu-refresh", "Refresh", |s, _| refresh(s)));
        }
    }

    Some(panel)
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
        .child(
            text(name)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .pl(12.0)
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

fn toolbar(s: &Fnav, t: tok::Theme) -> El {
    let hidden = if s.show_hidden {
        tool_button("Hide hidden", |s| {
            s.show_hidden = false;
            refresh(s);
        })
    } else {
        tool_button("Show hidden", |s| {
            s.show_hidden = true;
            refresh(s);
        })
    };
    row()
        .w_full()
        .h(46.0)
        .px(14.0)
        .gap(6.0)
        .center_y()
        .child(tool_button("Up", |s| up(s)))
        .child(tool_button("Home", |s| navigate(s, home())))
        .child(
            text(s.dir.display().to_string())
                .grow(1.0)
                .min_w(0.0)
                .truncate_head()
                .pl(6.0)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
        .child(tool_button("New folder", |s| new_folder(s)))
        .child(hidden)
        .child(tool_button("Refresh", |s| refresh(s)))
}

fn status_bar(s: &Fnav, t: tok::Theme) -> El {
    let left = if let Some(error) = &s.error {
        error.clone()
    } else if s.op_pending {
        "Working…".into()
    } else if s.loading {
        "Loading…".into()
    } else {
        let count = s.entries.len();
        let mut text = if count == 1 {
            "1 item".to_owned()
        } else {
            format!("{count} items")
        };
        if let Some(clip) = &s.clip {
            text.push_str(if clip.cut {
                " · 1 cut"
            } else {
                " · 1 copied"
            });
        }
        text
    };

    let mut actions = row().gap(4.0).center_y();
    if !s.op_pending {
        if selected_entry(s).is_some() {
            actions = actions
                .child(action_button("Rename", |s, _| rename_selected(s)))
                .child(action_button("Copy", |s, _| copy_selected(s, false)))
                .child(action_button("Cut", |s, _| copy_selected(s, true)))
                .child(action_button("Delete", |s, _| delete_selected(s)))
                .child(action_button("Copy path", |s, tx| {
                    copy_selected_path(s, tx)
                }));
        }
        if s.clip.is_some() {
            actions = actions.child(action_button("Paste", |s, _| paste(s)));
        }
    }

    row()
        .w_full()
        .h(26.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .child(
            text(left)
                .font(type_::LABEL)
                .color(if s.error.is_some() {
                    t.text
                } else {
                    t.text_secondary
                })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(actions)
}

/// The dimming layer, a sibling of the sheet so the two fades don't multiply.
fn prompt_scrim(s: &Fnav) -> Option<El> {
    s.prompt.as_ref()?;
    Some(
        el().key("scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.55))
            .a11y_hidden()
            .transition(Transition::opacity()),
    )
}

fn prompt_sheet(s: &Fnav, t: tok::Theme) -> Option<El> {
    let prompt = s.prompt.as_ref()?;
    let (title, confirm) = match prompt.kind {
        PromptKind::NewFolder => ("New folder", "Create"),
        PromptKind::Rename => ("Rename", "Rename"),
        PromptKind::Delete => ("Delete permanently?", "Delete"),
    };
    let mut sheet = col()
        .key("prompt")
        .w(380.0)
        .padding(20.0)
        .gap(12.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .shadow(12.0, 32.0, t.shadow)
        .role("dialog")
        .label(title)
        .modal(true, |s: &mut Fnav| s.prompt = None)
        .transition(Transition::scale(0.96).springs(tok::motion::pair::GLIDE))
        .child(text(title).font(type_::TITLE).color(t.text));

    match prompt.kind {
        PromptKind::Delete => {
            sheet = sheet.child(
                text(format!(
                    "“{}” will be deleted permanently. This can't be undone.",
                    prompt.name
                ))
                .font(type_::BODY)
                .color(t.text_secondary),
            );
        }
        PromptKind::NewFolder | PromptKind::Rename => {
            sheet = sheet.child(
                text_input(&prompt.edit, type_::BODY)
                    .key("prompt-input")
                    .single_line()
                    .w_full()
                    .h(30.0)
                    .padding(8.0)
                    .radius(6.0)
                    .fill(t.bg)
                    .border(1.0, t.card_border)
                    .color(t.text)
                    .label("Name")
                    .placeholder("Name", t.text_secondary)
                    .on_edit(|s: &mut Fnav| &mut s.prompt.as_mut().unwrap().edit)
                    .on_submit(|s: &mut Fnav, _| submit_prompt(s)),
            );
        }
    }

    // The one solid control in the app: inverted white, so the default action reads at a glance.
    let mut confirm_button = el()
        .h(28.0)
        .px(12.0)
        .radius(6.0)
        .center()
        .fill(t.text)
        .hover(oklch(0.85, 0.0, 0.0))
        .press(oklch(0.75, 0.0, 0.0))
        .press_scale(0.97)
        .role("button")
        .label(confirm)
        .child(text(confirm).font(type_::LABEL).color(Color::BLACK))
        .on_press(|s| submit_prompt(s));
    if prompt.kind == PromptKind::Delete {
        confirm_button = confirm_button.default_button();
    }
    sheet = sheet.child(
        row()
            .w_full()
            .justify_end()
            .gap(8.0)
            .child(tool_button("Cancel", |s| s.prompt = None))
            .child(confirm_button),
    );

    // Instant presence boundary: the sheet animates inside it, the scrim fades beside it.
    Some(
        el().key("prompt-layer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .transition(Transition::none())
            .child(sheet),
    )
}

fn view(s: &Fnav, _: &mut Cx<Fnav>) -> El {
    let t = theme();

    let body = if s.entries.is_empty() {
        let message = match (&s.error, s.loading) {
            (Some(error), _) => error.clone(),
            (None, true) => "Loading…".into(),
            (None, false) => "This folder is empty".into(),
        };
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(text(message).font(type_::BODY).color(t.text_secondary))
    } else {
        col()
            .key("scroll")
            .w_full()
            .grow(1.0)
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
    };

    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .hover_motion_within(tok::motion::SNAPPY, tok::motion::SNAP_EXIT)
        // Rows and other handlers win; this catches the rest of the window.
        .on_secondary_press(|s: &mut Fnav, p: PointerPress, tx: &mut Tx| {
            s.menu = Some(Menu {
                target: None,
                x: p.x,
                y: p.y,
            });
            tx.instant();
        })
        .child(toolbar(s, t))
        .child(el().h(1.0).w_full().fill(t.separator))
        .child(body)
        .child(el().h(1.0).w_full().fill(t.separator))
        .child(status_bar(s, t))
        .children(menu_anchor(s))
        .children(menu_scrim(s))
        .children(context_menu(s, t))
        .children(prompt_scrim(s))
        .children(prompt_sheet(s, t))
}

fn menu_scrim(s: &Fnav) -> Option<El> {
    s.menu.as_ref()?;
    Some(
        el().key("menu-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::TRANSPARENT)
            .a11y_hidden()
            .on_press_tx(|s: &mut Fnav, _: &mut Tx| s.menu = None)
            .on_secondary_press(|s: &mut Fnav, _, _: &mut Tx| s.menu = None),
    )
}

// ── Lifecycle ────────────────────────────────────────────────────────────────────────────────

fn setup(s: &mut Fnav, waker: Waker) {
    s.scan.set_waker(waker);
    refresh(s);
}

/// Lands a finished scan; a listing for a folder the app already left is dropped untouched.
fn apply_listing(s: &mut Fnav, listing: Listing) -> bool {
    if listing.dir != s.dir {
        return false;
    }
    s.revision = s.revision.wrapping_add(1);
    s.entries = listing.entries;
    s.error = listing.error;
    s.loading = false;
    if let Some(path) = s.select_after.take() {
        s.selected = s.entries.iter().any(|e| e.path == path).then_some(path);
    } else if let Some(selected) = &s.selected {
        if !s.entries.iter().any(|e| &e.path == selected) {
            s.selected = None;
        }
    }
    true
}

/// Lands a finished operation; errors keep the clipboard and report, successes land the selection
/// and clear a used cut. True when the folder needs a refresh.
fn apply_op_done(s: &mut Fnav, done: OpDone) -> bool {
    s.op_pending = false;
    if let Some(error) = done.error {
        s.error = Some(error);
        return false;
    }
    if done.cut {
        s.clip = None;
    }
    s.select_after = done.select;
    true
}

fn poll(s: &mut Fnav, _now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if let Some(listing) = s.scan.take() {
        if apply_listing(s, listing) {
            tx.set_title(format!("corrodex — {}", s.dir.display()));
            changed = true;
        }
    }

    if let Some(done) = s.op.take() {
        if apply_op_done(s, done) {
            refresh(s);
        }
        changed = true;
    }

    if changed {
        tx.instant();
    }
    changed
}

fn on_key(s: &mut Fnav, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.menu.is_some() {
        if ev.key == Key::Escape {
            s.menu = None;
        }
        return true;
    }
    if s.prompt.is_some() || s.op_pending {
        return false;
    }
    match ev.key {
        Key::Down => {
            move_selection(s, 1);
            reveal_selected(s, tx);
        }
        Key::Up => {
            move_selection(s, -1);
            reveal_selected(s, tx);
        }
        Key::Home => {
            select_first(s);
            reveal_selected(s, tx);
        }
        Key::End => {
            select_last(s);
            reveal_selected(s, tx);
        }
        Key::Enter => open_selected(s),
        Key::Backspace => up(s),
        Key::Delete => delete_selected(s),
        Key::Function(2) => rename_selected(s),
        Key::Command('n') if ev.mods.shift => new_folder(s),
        Key::Command('c') if ev.mods.shift => copy_selected_path(s, tx),
        Key::Command('c') => copy_selected(s, false),
        Key::Command('x') => copy_selected(s, true),
        Key::Command('v') => paste(s),
        Key::Command('h') => toggle_hidden(s),
        Key::Command('r') => refresh(s),
        _ => return false,
    }
    true
}

fn scene_files(s: &mut Fnav) {
    s.dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let listing = files::scan(s.dir.clone(), s.show_hidden);
    s.entries = listing.entries;
    s.error = listing.error;
    s.loading = false;
    s.selected = s.entries.first().map(|e| e.path.clone());
}

fn main() {
    rune::prewarm_gpu();
    rune::run(AppSpec::<Fnav> {
        scenes: &[("files", scene_files)],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        min_size: Some((520.0, 400.0)),
        ..AppSpec::new("corrodex", (760.0, 520.0), init, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Mods, Runtime};

    fn entry(dir: &Path, name: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            path: dir.join(name),
            dir: false,
            size: 0,
        }
    }

    fn fnav(dir: PathBuf, entries: Vec<Entry>) -> Fnav {
        Fnav {
            dir,
            entries,
            selected: None,
            error: None,
            loading: false,
            show_hidden: false,
            clip: None,
            menu: None,
            prompt: None,
            op: Latest::default(),
            op_pending: false,
            select_after: None,
            scan: Latest::default(),
            revision: 0,
        }
    }

    fn runtime(state: Fnav) -> Runtime<Fnav> {
        let mut rt = Runtime::new(state, view, (760.0, 520.0), Env::new(true, 1.0));
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        rt
    }

    fn press(rt: &mut Runtime<Fnav>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(0.0);
    }

    fn right_click_at(rt: &mut Runtime<Fnav>, x: f32, y: f32) {
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(0.0);
    }

    fn right_click(rt: &mut Runtime<Fnav>, key: &str) {
        let (x, y) = rt.find(key).expect(key);
        right_click_at(rt, x, y);
    }

    fn click(rt: &mut Runtime<Fnav>, key: &str) {
        let (x, y) = rt.find(key).expect(key);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }

    #[test]
    fn arrow_keys_move_the_selection_and_wrap_at_the_edges() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(
            dir.clone(),
            vec![
                entry(&dir, "a.txt"),
                entry(&dir, "b.txt"),
                entry(&dir, "c.txt"),
            ],
        ));
        let selected = |rt: &Runtime<Fnav>| rt.state.selected.clone();

        press(&mut rt, Key::Down);
        assert_eq!(selected(&rt), Some(dir.join("a.txt")));
        press(&mut rt, Key::Down);
        assert_eq!(selected(&rt), Some(dir.join("b.txt")));
        press(&mut rt, Key::Up);
        assert_eq!(selected(&rt), Some(dir.join("a.txt")));
        press(&mut rt, Key::Up);
        assert_eq!(selected(&rt), Some(dir.join("c.txt")));
        press(&mut rt, Key::Down);
        assert_eq!(selected(&rt), Some(dir.join("a.txt")));
        press(&mut rt, Key::End);
        assert_eq!(selected(&rt), Some(dir.join("c.txt")));
        press(&mut rt, Key::Home);
        assert_eq!(selected(&rt), Some(dir.join("a.txt")));
    }

    #[test]
    fn f2_prefills_the_rename_prompt_with_the_selected_name() {
        let dir = PathBuf::from("/corrodex/a");
        let mut state = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        state.selected = Some(dir.join("b.txt"));
        let mut rt = runtime(state);

        press(&mut rt, Key::Function(2));
        let prompt = rt.state.prompt.as_ref().expect("a rename prompt");
        assert!(matches!(prompt.kind, PromptKind::Rename));
        assert_eq!(prompt.edit.text, "b.txt");

        press(&mut rt, Key::Escape);
        assert!(rt.state.prompt.is_none());
    }

    #[test]
    fn cmd_shift_n_opens_an_empty_new_folder_prompt() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(dir, Vec::new()));

        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: Mods {
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(0.0);

        let prompt = rt.state.prompt.as_ref().expect("a new folder prompt");
        assert!(matches!(prompt.kind, PromptKind::NewFolder));
        assert!(prompt.edit.text.is_empty());
    }

    #[test]
    fn delete_asks_to_confirm_the_selected_path_and_escape_cancels() {
        let dir = PathBuf::from("/corrodex/a");
        let mut state = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        state.selected = Some(dir.join("a.txt"));
        let mut rt = runtime(state);

        press(&mut rt, Key::Delete);
        let prompt = rt.state.prompt.as_ref().expect("a delete prompt");
        assert!(matches!(prompt.kind, PromptKind::Delete));
        assert_eq!(prompt.target.as_deref(), Some(dir.join("a.txt").as_path()));
        assert_eq!(prompt.name, "a.txt");

        press(&mut rt, Key::Escape);
        assert!(rt.state.prompt.is_none());
        assert!(!rt.state.op_pending);
    }

    #[test]
    fn menu_copy_copies_the_right_clicked_row() {
        let dir = PathBuf::from("/corrodex/a");
        let mut state = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        state.selected = Some(dir.join("b.txt"));
        let mut rt = runtime(state);

        right_click(&mut rt, "entry-a.txt");
        assert_eq!(
            rt.state
                .menu
                .as_ref()
                .and_then(|menu| menu.target.as_deref()),
            Some(dir.join("a.txt").as_path())
        );
        assert_eq!(
            rt.state.selected.as_deref(),
            Some(dir.join("a.txt").as_path())
        );

        click(&mut rt, "menu-copy");
        assert!(rt.state.menu.is_none());
        let clip = rt.state.clip.as_ref().expect("a clipboard");
        assert_eq!(clip.path, dir.join("a.txt"));
        assert!(!clip.cut);
    }

    #[test]
    fn the_row_menu_offers_paste_only_with_a_clipboard() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        ));

        right_click(&mut rt, "entry-a.txt");
        assert!(rt.find("menu-paste").is_none());

        press(&mut rt, Key::Escape);
        assert!(rt.state.menu.is_none());

        rt.update(|s, _| {
            s.clip = Some(Clip {
                path: dir.join("b.txt"),
                cut: false,
            });
        });
        rt.frame(0.0);
        right_click(&mut rt, "entry-a.txt");
        assert!(rt.find("menu-paste").is_some());
    }

    #[test]
    fn menu_rename_targets_the_right_clicked_row() {
        let dir = PathBuf::from("/corrodex/a");
        let mut state = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        state.selected = Some(dir.join("b.txt"));
        let mut rt = runtime(state);

        right_click(&mut rt, "entry-a.txt");
        click(&mut rt, "menu-rename");

        let prompt = rt.state.prompt.as_ref().expect("a rename prompt");
        assert!(matches!(prompt.kind, PromptKind::Rename));
        assert_eq!(prompt.edit.text, "a.txt");
    }

    #[test]
    fn the_row_menu_opens_at_the_pointer() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(dir.clone(), vec![entry(&dir, "a.txt")]));

        let (x, y) = rt.find("entry-a.txt").expect("the row");
        right_click_at(&mut rt, x, y);

        let menu = rt.state.menu.as_ref().expect("a row menu");
        assert_eq!(menu.target.as_deref(), Some(dir.join("a.txt").as_path()));
        assert_eq!((menu.x, menu.y), (x, y));

        let (rect, _) = rt.presented("context").expect("the drawn menu");
        assert!(
            (rect[0] - x).abs() <= 1.0,
            "menu x {} vs pointer {x}",
            rect[0]
        );
        assert!(
            (rect[1] - y).abs() <= 1.0,
            "menu y {} vs pointer {y}",
            rect[1]
        );
    }

    #[test]
    fn right_click_on_empty_space_offers_and_creates_a_folder() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(dir.clone(), vec![entry(&dir, "a.txt")]));

        right_click_at(&mut rt, 100.0, 200.0);

        let menu = rt.state.menu.as_ref().expect("an empty-space menu");
        assert!(menu.target.is_none());
        assert_eq!((menu.x, menu.y), (100.0, 200.0));
        assert!(rt.find("menu-open").is_none());
        assert!(rt.find("menu-new-folder").is_some());

        click(&mut rt, "menu-new-folder");
        assert!(rt.state.menu.is_none());
        let prompt = rt.state.prompt.as_ref().expect("a new folder prompt");
        assert!(matches!(prompt.kind, PromptKind::NewFolder));
    }

    #[test]
    fn a_menu_at_the_window_edge_stays_inside() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(dir.clone(), vec![entry(&dir, "a.txt")]));

        right_click_at(&mut rt, 755.0, 515.0);

        let (rect, _) = rt.presented("context").expect("the drawn menu");
        assert!(rect[0] >= 8.0, "left {}", rect[0]);
        assert!(rect[1] >= 8.0, "top {}", rect[1]);
        assert!(rect[0] + rect[2] <= 760.0, "right {}", rect[0] + rect[2]);
        assert!(rect[1] + rect[3] <= 520.0, "bottom {}", rect[1] + rect[3]);
        assert!(rect[1] < 515.0, "the menu flips above the pointer");
    }

    #[test]
    fn escape_closes_the_row_menu_and_frees_the_keys() {
        let dir = PathBuf::from("/corrodex/a");
        let mut rt = runtime(fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        ));

        right_click(&mut rt, "entry-a.txt");
        assert!(rt.state.menu.is_some());

        press(&mut rt, Key::Escape);
        assert!(rt.state.menu.is_none());

        press(&mut rt, Key::Down);
        assert_eq!(
            rt.state.selected.as_deref(),
            Some(dir.join("b.txt").as_path())
        );
    }

    #[test]
    fn enter_opens_a_folder_and_backspace_returns() {
        let dir = PathBuf::from("/corrodex/a");
        let mut state = fnav(
            dir.clone(),
            vec![
                Entry {
                    dir: true,
                    ..entry(&dir, "sub")
                },
                entry(&dir, "a.txt"),
            ],
        );
        state.selected = Some(dir.join("sub"));
        let mut rt = runtime(state);

        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.dir, dir.join("sub"));
        assert!(rt.state.entries.is_empty());
        assert!(rt.state.loading);
        assert!(rt.state.selected.is_none());

        press(&mut rt, Key::Backspace);
        assert_eq!(rt.state.dir, dir);
        assert!(rt.state.loading);
    }

    #[test]
    fn command_x_cuts_the_selected_item() {
        let dir = PathBuf::from("/corrodex/a");
        let mut state = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        state.selected = Some(dir.join("a.txt"));
        let mut rt = runtime(state);

        press(&mut rt, Key::Command('x'));

        let clip = rt.state.clip.as_ref().expect("a clipboard");
        assert_eq!(clip.path, dir.join("a.txt"));
        assert!(clip.cut);
    }

    #[test]
    fn listing_keeps_selection_only_while_it_still_exists() {
        let dir = PathBuf::from("/corrodex/a");
        let kept = dir.join("a.txt");
        let gone = dir.join("b.txt");
        let mut s = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        s.selected = Some(kept.clone());
        s.loading = true;

        let listing = Listing {
            dir: dir.clone(),
            entries: vec![entry(&dir, "a.txt"), entry(&dir, "c.txt")],
            error: Some("nope".into()),
        };
        assert!(apply_listing(&mut s, listing));
        assert_eq!(s.selected.as_deref(), Some(kept.as_path()));
        assert!(!s.loading);
        assert_eq!(s.error.as_deref(), Some("nope"));

        // The selected path is gone from the new listing, so nothing stays selected.
        s.selected = Some(gone.clone());
        let listing = Listing {
            dir: dir.clone(),
            entries: vec![entry(&dir, "a.txt")],
            error: None,
        };
        assert!(apply_listing(&mut s, listing));
        assert!(s.selected.is_none());

        // A listing for another folder changes nothing.
        s.selected = Some(kept.clone());
        s.loading = true;
        let stale = Listing {
            dir: PathBuf::from("/corrodex/b"),
            entries: vec![entry(&dir, "z.txt")],
            error: Some("stale".into()),
        };
        assert!(!apply_listing(&mut s, stale));
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.entries[0].name, "a.txt");
        assert_eq!(s.selected.as_deref(), Some(kept.as_path()));
        assert!(s.loading);
        assert!(s.error.is_none());
    }

    #[test]
    fn finished_cut_clears_the_clipboard() {
        let dir = PathBuf::from("/corrodex/a");
        let path = dir.join("a.txt");
        let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
        s.clip = Some(Clip {
            path: path.clone(),
            cut: true,
        });
        s.op_pending = true;

        let done = OpDone {
            cut: true,
            error: None,
            select: Some(path.clone()),
        };
        assert!(apply_op_done(&mut s, done));
        assert!(s.clip.is_none());
        assert!(!s.op_pending);
        assert_eq!(s.select_after.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn operation_error_keeps_the_clipboard_and_sets_the_error() {
        let dir = PathBuf::from("/corrodex/a");
        let path = dir.join("a.txt");
        let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
        s.clip = Some(Clip {
            path: path.clone(),
            cut: true,
        });
        s.op_pending = true;

        let done = OpDone {
            cut: true,
            error: Some("Can't paste".into()),
            select: Some(path),
        };
        assert!(!apply_op_done(&mut s, done));
        assert!(s.clip.is_some());
        assert_eq!(s.error.as_deref(), Some("Can't paste"));
        assert!(s.select_after.is_none());
        assert!(!s.op_pending);
    }

    #[test]
    fn select_after_lands_after_the_next_listing() {
        let dir = PathBuf::from("/corrodex/a");
        let old = dir.join("old.txt");
        let fresh = dir.join("fresh.txt");
        let mut s = fnav(dir.clone(), vec![entry(&dir, "old.txt")]);
        s.selected = Some(old.clone());

        let done = OpDone {
            cut: false,
            error: None,
            select: Some(fresh.clone()),
        };
        assert!(apply_op_done(&mut s, done));
        let listing = Listing {
            dir: dir.clone(),
            entries: vec![entry(&dir, "old.txt"), entry(&dir, "fresh.txt")],
            error: None,
        };
        assert!(apply_listing(&mut s, listing));
        assert_eq!(s.selected.as_deref(), Some(fresh.as_path()));

        // A select_after the listing lacks clears the selection, even if the old path survived.
        s.selected = Some(old.clone());
        let done = OpDone {
            cut: false,
            error: None,
            select: Some(dir.join("vanished.txt")),
        };
        assert!(apply_op_done(&mut s, done));
        let listing = Listing {
            dir: dir.clone(),
            entries: vec![entry(&dir, "old.txt")],
            error: None,
        };
        assert!(apply_listing(&mut s, listing));
        assert!(s.selected.is_none());
    }

    #[test]
    fn invalid_rename_keeps_the_prompt_open() {
        let dir = PathBuf::from("/corrodex/a");
        let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
        s.selected = Some(dir.join("a.txt"));

        rename_selected(&mut s);
        let prompt = s.prompt.as_mut().expect("a rename prompt");
        prompt.edit.text = "a/b".into();
        submit_prompt(&mut s);

        let prompt = s.prompt.as_ref().expect("the prompt stays open");
        assert!(matches!(prompt.kind, PromptKind::Rename));
        assert!(s.error.is_some());
        assert!(!s.op_pending);
    }

    #[test]
    fn delete_prompt_targets_the_selected_path() {
        let dir = PathBuf::from("/corrodex/a");
        let target = dir.join("a.txt");
        let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);

        select_path(&mut s, &target);
        delete_selected(&mut s);

        let prompt = s.prompt.as_ref().expect("a delete prompt");
        assert!(matches!(prompt.kind, PromptKind::Delete));
        assert_eq!(prompt.target.as_deref(), Some(target.as_path()));
        assert_eq!(prompt.name, "a.txt");
    }

    #[test]
    fn copy_and_cut_set_a_single_item_clipboard() {
        let dir = PathBuf::from("/corrodex/a");
        let target = dir.join("a.txt");
        let mut s = fnav(
            dir.clone(),
            vec![entry(&dir, "a.txt"), entry(&dir, "b.txt")],
        );
        select_path(&mut s, &target);

        copy_selected(&mut s, false);
        copy_selected(&mut s, false);
        let clip = s.clip.as_ref().expect("a clipboard");
        assert_eq!(clip.path, target);
        assert!(!clip.cut);

        copy_selected(&mut s, true);
        let clip = s.clip.as_ref().expect("a clipboard");
        assert_eq!(clip.path, target);
        assert!(clip.cut);
    }

    #[test]
    fn same_folder_paste_is_refused_before_starting_work() {
        let dir = PathBuf::from("/corrodex/a");
        let path = dir.join("a.txt");
        let mut s = fnav(dir.clone(), vec![entry(&dir, "a.txt")]);
        s.clip = Some(Clip {
            path: path.clone(),
            cut: false,
        });

        paste(&mut s);

        assert_eq!(s.error.as_deref(), Some("Already in this folder"));
        assert!(!s.op_pending);
        assert_eq!(s.clip.as_ref().map(|clip| &clip.path), Some(&path));
    }
}
