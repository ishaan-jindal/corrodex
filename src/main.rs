//! corrodex: a small file manager. Opens the current folder (or the first argument), lists it, and
//! walks around with the pointer or the keyboard. Folder reads run off the UI thread.
//!
//! ```sh
//! cargo run
//! cargo run -- ~/Downloads
//! cargo run -- --snap corrodex.png --scene files   # headless
//! ```

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

use rune::tok::{self, type_};
use rune::{
    AppSpec, Color, Cx, El, GrowthSpec, Key, KeyEvent, Latest, ScrollSpec, Tx, Waker, col, el, row,
    text,
};

/// One folder item, as the scanner found it.
struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    size: u64,
}

/// What a scan of one folder answers.
struct Listing {
    dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
}

struct Fnav {
    dir: PathBuf,
    entries: Vec<Entry>,
    selected: usize,
    error: Option<String>,
    loading: bool,
    show_hidden: bool,
    scan: Latest<Listing>,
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
        selected: 0,
        error: None,
        loading: true,
        show_hidden: false,
        scan: Latest::default(),
    }
}

/// Reads a folder on a worker thread: folders first, then names, case-insensitively.
fn scan(dir: PathBuf, show_hidden: bool) -> Listing {
    let mut entries = Vec::new();
    let mut error = None;
    match fs::read_dir(&dir) {
        Ok(items) => {
            for item in items.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                if !show_hidden && name.starts_with('.') {
                    continue;
                }
                let path = item.path();
                let meta = fs::metadata(&path).ok();
                entries.push(Entry {
                    name,
                    path,
                    dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                    size: meta.as_ref().map_or(0, |m| m.len()),
                });
            }
        }
        Err(e) => error = Some(format!("Can't read {}: {e}", dir.display())),
    }
    entries.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Listing {
        dir,
        entries,
        error,
    }
}

fn refresh(s: &mut Fnav) {
    s.loading = true;
    s.error = None;
    let request = (s.dir.clone(), s.show_hidden);
    s.scan.request(request, |(dir, hidden)| scan(dir, hidden));
}

fn navigate(s: &mut Fnav, dir: PathBuf) {
    s.dir = dir;
    s.entries.clear();
    s.selected = 0;
    refresh(s);
}

fn up(s: &mut Fnav) {
    if let Some(parent) = s.dir.parent().map(Path::to_path_buf) {
        navigate(s, parent);
    }
}

fn move_selection(s: &mut Fnav, delta: isize) {
    let len = s.entries.len() as isize;
    if len == 0 {
        return;
    }
    s.selected = (s.selected as isize + delta).rem_euclid(len) as usize;
}

/// The element key of a row: the name, prefixed so it can't collide with the list's own keys.
fn row_key(name: &str) -> String {
    format!("entry-{name}")
}

fn reveal_selected(s: &Fnav, tx: &mut Tx) {
    if let Some(entry) = s.entries.get(s.selected) {
        tx.scroll_into_view(row_key(&entry.name));
    }
}

fn select_path(s: &mut Fnav, path: &Path) {
    if let Some(i) = s.entries.iter().position(|e| e.path == path) {
        s.selected = i;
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
    if let Some(entry) = s.entries.get(s.selected) {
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

fn tool_button(label: &'static str, f: impl Fn(&mut Fnav) + 'static) -> El {
    let t = tok::theme(true);
    el().h(26.0)
        .px(10.0)
        .radius(6.0)
        .center()
        .hover(t.hover)
        .role("button")
        .label(label)
        .child(text(label).font(type_::LABEL).color(t.text))
        .on_press(f)
}

fn entry_row(s: &Fnav, i: usize, t: tok::Theme, accent: Color) -> El {
    let entry = &s.entries[i];
    let selected = i == s.selected;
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
    row()
        .w_full()
        .h(28.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .fill(if selected {
            accent.alpha(0.18)
        } else {
            Color::TRANSPARENT
        })
        .hover(t.hover)
        .role("button")
        .label(entry.name.clone())
        .child(
            text(name)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(type_::BODY)
                .color(t.text),
        )
        .child(
            text(detail)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
        .on_press(move |s: &mut Fnav| select_path(s, &press_path))
        .on_double_press(move |s: &mut Fnav| open_path(s, &open))
}

fn view(s: &Fnav, _: &mut Cx<Fnav>) -> El {
    let t = tok::theme(true);
    let accent = tok::accent(0, true);

    let hidden_label = if s.show_hidden {
        "Hide hidden"
    } else {
        "Show hidden"
    };
    let hidden = tool_button(hidden_label, |s| {
        s.show_hidden = !s.show_hidden;
        refresh(s);
    });

    let toolbar = row()
        .w_full()
        .h(44.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(t.card)
        .child(tool_button("Up", |s| up(s)))
        .child(tool_button("Home", |s| navigate(s, home())))
        .child(
            text(s.dir.display().to_string())
                .grow(1.0)
                .min_w(0.0)
                .truncate_head()
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
        .child(hidden)
        .child(tool_button("Refresh", |s| refresh(s)));

    let status = row()
        .w_full()
        .h(24.0)
        .px(12.0)
        .center_y()
        .fill(t.card)
        .child(
            text(match (&s.error, s.loading) {
                (Some(error), _) => error.clone(),
                (None, true) => "Loading…".into(),
                (None, false) => format!("{} items", s.entries.len()),
            })
            .font(type_::LABEL)
            .color(t.text_secondary),
        );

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
                    .virtual_rows_version(&s.dir)
                    .virtual_rows(
                        s.entries.len(),
                        28.0,
                        |s: &Fnav, i| Cow::Owned(row_key(&s.entries[i].name)),
                        move |s: &Fnav, i| entry_row(s, i, t, accent),
                    ),
            )
    };

    col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(toolbar)
        .child(el().h(1.0).w_full().fill(t.separator))
        .child(body)
        .child(el().h(1.0).w_full().fill(t.separator))
        .child(status)
}

fn setup(s: &mut Fnav, waker: Waker) {
    s.scan.set_waker(waker);
    refresh(s);
}

fn poll(s: &mut Fnav, _now: f64, tx: &mut Tx) -> bool {
    let Some(listing) = s.scan.take() else {
        return false;
    };
    if listing.dir != s.dir {
        return false;
    }
    s.entries = listing.entries;
    s.error = listing.error;
    s.loading = false;
    s.selected = s.selected.min(s.entries.len().saturating_sub(1));
    tx.set_title(format!("corrodex — {}", s.dir.display()));
    tx.instant();
    true
}

fn on_key(s: &mut Fnav, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Down => move_selection(s, 1),
        Key::Up => move_selection(s, -1),
        Key::Home => s.selected = 0,
        Key::End => s.selected = s.entries.len().saturating_sub(1),
        Key::Enter => open_selected(s),
        Key::Backspace => up(s),
        Key::Command('h') => {
            s.show_hidden = !s.show_hidden;
            refresh(s);
        }
        Key::Command('r') => refresh(s),
        _ => return false,
    }
    reveal_selected(s, tx);
    true
}

fn scene_files(s: &mut Fnav) {
    s.dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let listing = scan(s.dir.clone(), s.show_hidden);
    s.entries = listing.entries;
    s.error = listing.error;
    s.loading = false;
}

fn main() {
    rune::prewarm_gpu();
    rune::run(AppSpec::<Fnav> {
        scenes: &[("files", scene_files)],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("corrodex", (760.0, 520.0), init, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Mods, Runtime};

    /// alpha/ (folder), Beta/ (folder), b.txt (5 bytes), .hidden.
    fn temp_tree(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("corrodex-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("alpha")).unwrap();
        fs::create_dir_all(dir.join("Beta")).unwrap();
        fs::write(dir.join("b.txt"), b"hello").unwrap();
        fs::write(dir.join(".hidden"), b"x").unwrap();
        dir
    }

    #[test]
    fn scan_puts_folders_first_and_hides_dotfiles() {
        let dir = temp_tree("scan");
        let listing = scan(dir.clone(), false);
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Beta", "b.txt"]);
        assert!(listing.entries[0].dir && listing.entries[1].dir && !listing.entries[2].dir);
        assert_eq!(listing.entries[2].size, 5);
        assert!(listing.error.is_none());
        assert!(
            scan(dir.clone(), true)
                .entries
                .iter()
                .any(|e| e.name == ".hidden")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keys_move_and_open_folders() {
        let dir = temp_tree("keys");
        let listing = scan(dir.clone(), false);
        let state = Fnav {
            dir: dir.clone(),
            entries: listing.entries,
            selected: 0,
            error: None,
            loading: false,
            show_hidden: false,
            scan: Latest::default(),
        };
        let mut rt = Runtime::new(state, view, (760.0, 520.0), Env::new(true, 1.0));
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        fn press(rt: &mut Runtime<Fnav>, key: Key) {
            rt.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            rt.frame(0.0);
        }

        press(&mut rt, Key::Down);
        assert_eq!(rt.state.selected, 1);
        press(&mut rt, Key::Home);
        assert_eq!(rt.state.selected, 0);

        // Enter on "alpha" walks into it; Backspace walks back out.
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.dir, dir.join("alpha"));
        assert!(rt.state.entries.is_empty() && rt.state.loading);
        press(&mut rt, Key::Backspace);
        assert_eq!(rt.state.dir, dir);

        fs::remove_dir_all(dir).unwrap();
    }
}
