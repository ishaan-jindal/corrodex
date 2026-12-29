use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(all(unix, not(target_os = "macos")))]
use std::collections::HashSet;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(all(unix, not(target_os = "macos")))]
use std::process::Stdio;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DesktopApp {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) exec: String,
    pub(crate) terminal: bool,
    pub(crate) icon: Option<String>,
    pub(crate) path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpenTargets {
    pub(crate) mime: Option<String>,
    pub(crate) default: Option<DesktopApp>,
    pub(crate) apps: Vec<DesktopApp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OpenChoice {
    App(DesktopApp),
    Command(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum OpenKey {
    Extension(String),
    Path(PathBuf),
}

pub(crate) fn promote_default(targets: &mut OpenTargets, app: &DesktopApp) {
    targets.default = Some(app.clone());
    targets.apps.retain(|candidate| candidate.id != app.id);
    targets.apps.insert(0, app.clone());
}

pub(crate) fn open_info_key(path: &Path) -> OpenKey {
    match extension_key(path) {
        Some(ext) => OpenKey::Extension(ext),
        None => OpenKey::Path(path.to_path_buf()),
    }
}

pub(crate) fn extension_key(path: &Path) -> Option<String> {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
}

#[cfg(all(unix, not(target_os = "macos")))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct DesktopEntry {
    app: DesktopApp,
    mimes: Vec<String>,
}

#[cfg(all(unix, not(target_os = "macos")))]
#[derive(Default)]
struct Fields {
    entry_type: Option<String>,
    name: Option<String>,
    exec: Option<String>,
    mimes: Vec<String>,
    terminal: bool,
    try_exec: Option<String>,
    hidden: bool,
    icon: Option<String>,
}

/// Parses a desktop entry, skipping anything that is not a usable application. NoDisplay entries
/// stay: handlers such as terminal editors still register and can be a default app.
#[cfg(all(unix, not(target_os = "macos")))]
fn parse_desktop_entry(text: &str, id: &str, path: &Path) -> Option<DesktopEntry> {
    if id.is_empty() {
        return None;
    }
    let fields = parse_desktop_fields(text);
    if fields.entry_type.as_deref() != Some("Application") {
        return None;
    }
    if fields.hidden {
        return None;
    }
    if let Some(try_exec) = fields.try_exec.as_deref() {
        if !try_exec.is_empty() && !command_available(try_exec) {
            return None;
        }
    }
    let name = fields.name.filter(|name| !name.is_empty())?;
    let exec = fields.exec.filter(|exec| !exec.is_empty())?;
    let argv = tokenize_exec(&exec).ok()?;
    if argv.first().is_none_or(ExecToken::is_empty) {
        return None;
    }
    Some(DesktopEntry {
        app: DesktopApp {
            id: id.to_owned(),
            name,
            exec,
            terminal: fields.terminal,
            icon: fields.icon.filter(|icon| !icon.is_empty()),
            path: Some(path.to_path_buf()),
        },
        mimes: fields.mimes,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn parse_desktop_fields(text: &str) -> Fields {
    let mut fields = Fields::default();
    let mut in_entry = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Type" => fields.entry_type = Some(unescape_desktop_value(value)),
            "Name" => fields.name = Some(unescape_desktop_value(value)),
            "Exec" => fields.exec = Some(unescape_desktop_value(value)),
            "MimeType" => {
                fields.mimes = value
                    .split(';')
                    .map(str::trim)
                    .filter(|mime| !mime.is_empty())
                    .map(unescape_desktop_value)
                    .collect();
            }
            "Terminal" => fields.terminal = value.eq_ignore_ascii_case("true"),
            "TryExec" => fields.try_exec = Some(unescape_desktop_value(value)),
            "Hidden" => fields.hidden = value.eq_ignore_ascii_case("true"),
            "Icon" => fields.icon = Some(unescape_desktop_value(value)),
            _ => {}
        }
    }
    fields
}

#[cfg(all(unix, not(target_os = "macos")))]
fn unescape_desktop_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn command_available(command: &str) -> bool {
    if command.contains('/') {
        return is_executable(Path::new(command));
    }
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| is_executable(&dir.join(command)))
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let mut dirs = vec![data_home];
    match std::env::var_os("XDG_DATA_DIRS").filter(|value| !value.is_empty()) {
        Some(value) => dirs.extend(std::env::split_paths(&value)),
        None => dirs.extend([
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ]),
    }
    dirs
}

#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_entries() -> Vec<DesktopEntry> {
    desktop_entries_in(&data_dirs())
}

/// Reads the applications dirs in priority order; a desktop id seen in a higher-priority dir
/// wins, even when that entry is hidden or invalid, so local overrides can hide system entries.
#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_entries_in(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for data in dirs {
        let applications = data.join("applications");
        let mut files = Vec::new();
        collect_desktop_files(&applications, &applications, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (id, path) in files {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(entry) = parse_desktop_entry(&text, &id, &path) {
                entries.push(entry);
            }
        }
    }
    entries
}

#[cfg(all(unix, not(target_os = "macos")))]
fn collect_desktop_files(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = read
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect_desktop_files(base, &path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("desktop") {
            let relative = path.strip_prefix(base).unwrap_or(&path);
            let id = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("-");
            out.push((id, path));
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn build_targets(mime: &str, default_id: Option<&str>, entries: Vec<DesktopEntry>) -> OpenTargets {
    let mut seen = HashSet::new();
    let unique: Vec<DesktopEntry> = entries
        .into_iter()
        .filter(|entry| seen.insert(entry.app.id.clone()))
        .collect();
    let default = default_id.and_then(|id| {
        unique
            .iter()
            .find(|entry| entry.app.id == id)
            .map(|entry| entry.app.clone())
    });
    let mut apps: Vec<DesktopApp> = unique
        .iter()
        .filter(|entry| entry.mimes.iter().any(|candidate| candidate == mime))
        .map(|entry| entry.app.clone())
        .collect();
    let sort_by_name = |apps: &mut Vec<DesktopApp>| {
        apps.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
    };
    if let Some(default) = &default {
        apps.retain(|app| app.id != default.id);
        sort_by_name(&mut apps);
        apps.insert(0, default.clone());
    } else {
        sort_by_name(&mut apps);
    }
    OpenTargets {
        mime: Some(mime.to_owned()),
        default,
        apps,
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn detect_targets(path: &Path) -> OpenTargets {
    let path_text = path.to_string_lossy();
    let Some(mime) = run_capture("xdg-mime", &["query", "filetype", &path_text]) else {
        return OpenTargets::default();
    };
    let mime = mime.trim();
    if mime.is_empty() {
        return OpenTargets::default();
    }
    let default_id = run_capture("xdg-mime", &["query", "default", mime])
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty());
    let entries = desktop_entries();
    build_targets(mime, default_id.as_deref(), entries)
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(crate) fn detect_targets(_path: &Path) -> OpenTargets {
    OpenTargets::default()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run_capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn set_default_app(mime: &str, app_id: &str) -> io::Result<()> {
    let output = Command::new("xdg-mime")
        .args(["default", app_id, mime])
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let detail = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        format!("exit status {}", output.status)
    };
    Err(io::Error::other(format!("xdg-mime default: {detail}")))
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(crate) fn set_default_app(_mime: &str, _app_id: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "setting the default app is not supported on this platform",
    ))
}

#[derive(Debug)]
enum Part {
    Literal(String),
    Values(Vec<String>),
}

#[derive(Debug)]
enum ExecToken {
    Empty,
    Text(String),
}

impl ExecToken {
    fn is_empty(&self) -> bool {
        matches!(self, ExecToken::Empty)
    }
}

fn push_exec_token(args: &mut Vec<ExecToken>, current: &mut String) {
    let text = std::mem::take(current);
    args.push(if text.is_empty() {
        ExecToken::Empty
    } else {
        ExecToken::Text(text)
    });
}

fn tokenize_exec(command: &str) -> io::Result<Vec<ExecToken>> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' | '\r' => {
                if started {
                    push_exec_token(&mut args, &mut current);
                    started = false;
                }
            }
            '"' => {
                started = true;
                let mut closed = false;
                while let Some(inner) = chars.next() {
                    match inner {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match chars.next() {
                            Some(next @ ('"' | '`' | '$' | '\\')) => current.push(next),
                            Some(next) => {
                                current.push('\\');
                                current.push(next);
                            }
                            None => current.push('\\'),
                        },
                        other => current.push(other),
                    }
                }
                if !closed {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "unterminated quote",
                    ));
                }
            }
            '\'' => {
                started = true;
                let mut closed = false;
                while let Some(inner) = chars.next() {
                    if inner == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(inner);
                }
                if !closed {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "unterminated quote",
                    ));
                }
            }
            '\\' => {
                started = true;
                match chars.next() {
                    Some(next) => current.push(next),
                    None => current.push('\\'),
                }
            }
            other => {
                started = true;
                current.push(other);
            }
        }
    }
    if started {
        push_exec_token(&mut args, &mut current);
    }
    Ok(args)
}

fn expand_tokens(
    tokens: Vec<ExecToken>,
    paths: &[PathBuf],
    app: Option<&DesktopApp>,
) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut has_file_code = false;
    for token in tokens {
        let (expanded, file_code) = match token {
            ExecToken::Empty => expand_token("", true, paths, app),
            ExecToken::Text(text) => expand_token(&text, false, paths, app),
        };
        has_file_code |= file_code;
        out.extend(expanded);
    }
    (out, has_file_code)
}

fn expand_token(
    token: &str,
    quoted_empty: bool,
    paths: &[PathBuf],
    app: Option<&DesktopApp>,
) -> (Vec<String>, bool) {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut has_file_code = false;
    let mut chars = token.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            literal.push(c);
            continue;
        }
        let Some(code) = chars.next() else {
            literal.push('%');
            break;
        };
        match code {
            '%' => literal.push('%'),
            'f' | 'u' | 'F' | 'U' => {
                has_file_code = true;
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                let values = match code {
                    'f' => paths
                        .first()
                        .map(|path| vec![path.to_string_lossy().into_owned()])
                        .unwrap_or_default(),
                    'u' => paths
                        .first()
                        .map(|path| vec![file_uri(path)])
                        .unwrap_or_default(),
                    'F' => paths
                        .iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect(),
                    'U' => paths.iter().map(|path| file_uri(path)).collect(),
                    _ => Vec::new(),
                };
                parts.push(Part::Values(values));
            }
            'i' => {
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                let values = app
                    .and_then(|app| app.icon.as_ref())
                    .map(|icon| vec!["--icon".to_owned(), icon.clone()])
                    .unwrap_or_default();
                parts.push(Part::Values(values));
            }
            'c' => {
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                let values = app.map(|app| vec![app.name.clone()]).unwrap_or_default();
                parts.push(Part::Values(values));
            }
            'k' => {
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                let values = app
                    .and_then(|app| app.path.as_ref())
                    .map(|path| vec![path.to_string_lossy().into_owned()])
                    .unwrap_or_default();
                parts.push(Part::Values(values));
            }
            // Obsolete desktop entry field codes are ignored.
            'd' | 'D' | 'n' | 'N' | 'v' | 'm' => {}
            other => {
                literal.push('%');
                literal.push(other);
            }
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    if parts.is_empty() {
        if quoted_empty {
            return (vec![String::new()], has_file_code);
        }
        return (Vec::new(), has_file_code);
    }
    if parts.len() == 1 {
        return match parts.pop().expect("one part") {
            Part::Literal(text) => (vec![text], has_file_code),
            Part::Values(values) => (values, has_file_code),
        };
    }
    if let Some(multi) = parts
        .iter()
        .position(|part| matches!(part, Part::Values(values) if values.len() > 1))
    {
        let count = match &parts[multi] {
            Part::Values(values) => values.len(),
            Part::Literal(_) => 0,
        };
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            let mut piece = String::new();
            for (part_index, part) in parts.iter().enumerate() {
                match part {
                    Part::Literal(text) => piece.push_str(text),
                    Part::Values(values) => {
                        let value = if part_index == multi {
                            &values[index]
                        } else {
                            values.first().map(String::as_str).unwrap_or("")
                        };
                        piece.push_str(value);
                    }
                }
            }
            out.push(piece);
        }
        return (out, has_file_code);
    }
    let mut piece = String::new();
    let mut any_literal = false;
    let mut any_values = false;
    for part in parts {
        match part {
            Part::Literal(text) => {
                any_literal = true;
                piece.push_str(&text);
            }
            Part::Values(values) => {
                any_values = true;
                if let Some(first) = values.first() {
                    piece.push_str(first);
                }
            }
        }
    }
    if piece.is_empty() && any_values && !any_literal {
        return (Vec::new(), has_file_code);
    }
    (vec![piece], has_file_code)
}

fn file_uri(path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(unix)]
    let bytes: Vec<u8> = absolute.as_os_str().as_bytes().to_vec();
    #[cfg(not(unix))]
    let bytes: Vec<u8> = absolute.to_string_lossy().into_owned().into_bytes();
    let mut uri = String::from("file://");
    for byte in bytes {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                uri.push(byte as char);
            }
            other => uri.push_str(&format!("%{other:02X}")),
        }
    }
    uri
}

pub(crate) fn expand_exec(app: &DesktopApp, paths: &[PathBuf]) -> io::Result<Vec<String>> {
    let tokens = tokenize_exec(&app.exec)?;
    let (args, _) = expand_tokens(tokens, paths, Some(app));
    if args.first().is_none_or(String::is_empty) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
    }
    Ok(args)
}

pub(crate) fn expand_command(command: &str, paths: &[PathBuf]) -> io::Result<Vec<String>> {
    let tokens = tokenize_exec(command)?;
    if tokens.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
    }
    let (mut args, has_file_code) = expand_tokens(tokens, paths, None);
    if args.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
    }
    if !has_file_code {
        args.extend(paths.iter().map(|path| path.to_string_lossy().into_owned()));
    }
    if args.first().is_none_or(String::is_empty) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty command"));
    }
    Ok(args)
}

pub(crate) fn launch_choice(choice: &OpenChoice, paths: &[PathBuf]) -> io::Result<()> {
    match choice {
        OpenChoice::App(app) => launch_app(app, paths),
        OpenChoice::Command(command) => launch_command(command, paths),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn launch_app(app: &DesktopApp, paths: &[PathBuf]) -> io::Result<()> {
    let args = expand_exec(app, paths)?;
    let (program, rest) = args
        .split_first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty command"))?;
    let dir = paths
        .first()
        .and_then(|path| path.parent())
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("/"));
    if app.terminal {
        let (terminal, terminal_args) = find_terminal()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No terminal found to open"))?;
        let mut command = terminal_in(&terminal, dir);
        command.args(terminal_args).arg(program).args(rest);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
    } else {
        Command::new(program).args(rest).spawn()?;
    }
    Ok(())
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn launch_app(_app: &DesktopApp, paths: &[PathBuf]) -> io::Result<()> {
    let path = paths
        .first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file to open"))?;
    system_open(path)
}

pub(crate) fn launch_command(command: &str, paths: &[PathBuf]) -> io::Result<()> {
    let args = expand_command(command, paths)?;
    let (program, rest) = args
        .split_first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty command"))?;
    Command::new(program).args(rest).spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn system_open(path: &Path) -> io::Result<()> {
    Command::new("open").arg(path).spawn()?;
    Ok(())
}

#[cfg(target_os = "windows")]
pub(crate) fn system_open(path: &Path) -> io::Result<()> {
    Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(path)
        .spawn()?;
    Ok(())
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    all(unix, not(target_os = "macos"))
)))]
pub(crate) fn system_open(path: &Path) -> io::Result<()> {
    let _ = path;
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "opening files is not supported on this platform",
    ))
}

#[cfg(all(unix, not(target_os = "macos")))]
#[derive(Clone, Copy)]
enum TerminalCwd {
    Inherited,
    Joined(&'static str),
    Separate {
        before: &'static [&'static str],
        option: &'static str,
        after: &'static [&'static str],
    },
}

#[cfg(all(unix, not(target_os = "macos")))]
struct TerminalSpec {
    program: &'static str,
    command_args: &'static [&'static str],
    cwd: TerminalCwd,
}

#[cfg(all(unix, not(target_os = "macos")))]
const TERMINALS: &[TerminalSpec] = &[
    TerminalSpec {
        program: "xdg-terminal-exec",
        command_args: &[],
        cwd: TerminalCwd::Inherited,
    },
    TerminalSpec {
        program: "ghostty",
        command_args: &["-e"],
        cwd: TerminalCwd::Joined("--working-directory="),
    },
    TerminalSpec {
        program: "kitty",
        command_args: &[],
        cwd: TerminalCwd::Joined("--directory="),
    },
    TerminalSpec {
        program: "alacritty",
        command_args: &["-e"],
        cwd: TerminalCwd::Joined("--working-directory="),
    },
    TerminalSpec {
        program: "foot",
        command_args: &[],
        cwd: TerminalCwd::Joined("--working-directory="),
    },
    TerminalSpec {
        program: "wezterm",
        command_args: &[],
        cwd: TerminalCwd::Separate {
            before: &["start"],
            option: "--cwd",
            after: &["--"],
        },
    },
    TerminalSpec {
        program: "konsole",
        command_args: &["-e"],
        cwd: TerminalCwd::Joined("--workdir="),
    },
    TerminalSpec {
        program: "gnome-terminal",
        command_args: &["--"],
        cwd: TerminalCwd::Joined("--working-directory="),
    },
    TerminalSpec {
        program: "xterm",
        command_args: &["-e"],
        cwd: TerminalCwd::Inherited,
    },
];

#[cfg(all(unix, not(target_os = "macos")))]
const UNKNOWN_TERMINAL_ARGS: &[&str] = &["-e"];

#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_spec(program: &str) -> Option<&'static TerminalSpec> {
    let name = Path::new(program).file_name()?.to_str()?;
    TERMINALS.iter().find(|spec| spec.program == name)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn terminal_program() -> Option<String> {
    if let Some(terminal) = std::env::var_os("TERMINAL").filter(|terminal| !terminal.is_empty()) {
        return Some(terminal.to_string_lossy().into_owned());
    }
    TERMINALS
        .iter()
        .find(|spec| command_available(spec.program))
        .map(|spec| spec.program.to_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn terminal_in(program: &str, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(dir);
    if let Some(cwd) = terminal_spec(program).map(|spec| spec.cwd) {
        match cwd {
            TerminalCwd::Inherited => {}
            TerminalCwd::Joined(flag) => {
                command.arg(format!("{flag}{}", dir.display()));
            }
            TerminalCwd::Separate {
                before,
                option,
                after,
            } => {
                command.args(before).arg(option).arg(dir).args(after);
            }
        }
    }
    command
}

#[cfg(all(unix, not(target_os = "macos")))]
fn find_terminal() -> Option<(String, &'static [&'static str])> {
    let program = terminal_program()?;
    let args = terminal_spec(&program).map_or(UNKNOWN_TERMINAL_ARGS, |spec| spec.command_args);
    Some((program, args))
}

pub(crate) fn launch_terminal(dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", "Terminal"])
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Can't open a terminal: {e}"))
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .current_dir(dir)
            .args(["/C", "start", "cmd"])
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Can't open a terminal: {e}"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let Some(program) = terminal_program() else {
            return Err("No terminal found to open".into());
        };
        terminal_in(&program, dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Can't open a terminal: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(unix, not(target_os = "macos")))]
    fn app(exec: &str) -> DesktopApp {
        DesktopApp {
            id: "editor.desktop".into(),
            name: "Editor".into(),
            exec: exec.into(),
            terminal: false,
            icon: Some("editor".into()),
            path: Some(PathBuf::from("/usr/share/applications/editor.desktop")),
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn entry(id: &str, name: &str, mimes: &[&str]) -> DesktopEntry {
        DesktopEntry {
            app: DesktopApp {
                id: id.into(),
                name: name.into(),
                exec: format!("{name} %f"),
                ..DesktopApp::default()
            },
            mimes: mimes.iter().map(|mime| (*mime).to_owned()).collect(),
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_entry_parses_name_exec_terminal_mimes_and_ignores_actions() {
        let text = "\
[Desktop Entry]
Type=Application
Name=Text Editor
Name[de]=Texteditor
Exec=editor --new-window %F
MimeType=text/plain;text/markdown;
Terminal=true
Icon=editor
[Desktop Action new]
Name=New Window
Exec=editor --new
";
        let path = Path::new("/usr/share/applications/editor.desktop");
        let entry = parse_desktop_entry(text, "editor.desktop", path).expect("a valid entry");
        assert_eq!(entry.app.id, "editor.desktop");
        assert_eq!(entry.app.name, "Text Editor");
        assert_eq!(entry.app.exec, "editor --new-window %F");
        assert!(entry.app.terminal);
        assert_eq!(entry.app.icon.as_deref(), Some("editor"));
        assert_eq!(entry.app.path.as_deref(), Some(path));
        assert_eq!(entry.mimes, ["text/plain", "text/markdown"]);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_entry_skips_hidden_non_application_and_unavailable_entries_but_keeps_nodisplay() {
        let path = Path::new("/usr/share/applications/x.desktop");
        let base = "[Desktop Entry]\nType=Application\nName=App\nExec=app %f\n";
        for extra in [
            "Hidden=true\n",
            "TryExec=/definitely/not/a/real/corrodex-tryexec\n",
        ] {
            let text = format!("{base}{extra}");
            assert!(
                parse_desktop_entry(&text, "x.desktop", path).is_none(),
                "should skip: {extra:?}"
            );
        }
        let wrong_type = "[Desktop Entry]\nType=Link\nName=App\nExec=app %f\n";
        assert!(parse_desktop_entry(wrong_type, "x.desktop", path).is_none());
        let missing_exec = "[Desktop Entry]\nType=Application\nName=App\n";
        assert!(parse_desktop_entry(missing_exec, "x.desktop", path).is_none());

        let no_display =
            "[Desktop Entry]\nType=Application\nName=Neovim\nExec=nvim %F\nNoDisplay=true\n";
        assert!(parse_desktop_entry(no_display, "nvim.desktop", path).is_some());

        let with_try_exec =
            "[Desktop Entry]\nType=Application\nName=App\nExec=app %f\nTryExec=/bin/sh\n";
        assert!(parse_desktop_entry(with_try_exec, "x.desktop", path).is_some());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_desktop_entry_says_when_it_wants_a_terminal() {
        let path = Path::new("/usr/share/applications/x.desktop");
        let parse = |body: &str| {
            parse_desktop_entry(
                &format!("[Desktop Entry]\nType=Application\nName=App\n{body}"),
                "x.desktop",
                path,
            )
        };
        assert!(parse("Exec=nvim %F\nTerminal=true\n").is_some_and(|entry| entry.app.terminal));
        assert!(
            !parse("Exec=zathura %F\nTerminal=false\n").is_some_and(|entry| entry.app.terminal)
        );
        assert!(!parse("Exec=mpv %F\n").is_some_and(|entry| entry.app.terminal));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn exec_args_unquote_and_unescape_arguments() {
        let app = app(r#"editor "two words" "say \"hi\"" "back\\slash""#);
        let args = expand_exec(&app, &[]).expect("args");
        assert_eq!(args, ["editor", "two words", "say \"hi\"", "back\\slash"]);
    }

    #[test]
    fn a_quoted_empty_argument_survives_when_a_dropped_code_vanishes() {
        let path = [PathBuf::from("/tmp/a.txt")];
        assert_eq!(
            expand_command("printf \"\"", &path).unwrap(),
            ["printf", "", "/tmp/a.txt"]
        );
        assert_eq!(
            expand_command("printf %d", &path).unwrap(),
            ["printf", "/tmp/a.txt"]
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_exec_unescapes_string_escapes_before_quoting() {
        let text = "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor \"a\\\\\\\\b\"\n";
        let entry =
            parse_desktop_entry(text, "editor.desktop", Path::new("/x/editor.desktop")).unwrap();
        let args = expand_exec(&entry.app, &[]).unwrap();
        assert_eq!(args, ["editor", "a\\b"]);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn exec_field_codes_expand_paths_uris_icon_name_desktop_path_and_literal_percent() {
        let app = app(r#"editor --file=%f --uri %u --all %F --uris %U %i %c %k 100%% %d %n"#);
        let paths = vec![
            PathBuf::from("/tmp/a b.txt"),
            PathBuf::from("/tmp/café.txt"),
        ];
        let args = expand_exec(&app, &paths).expect("args");
        assert_eq!(
            args,
            [
                "editor",
                "--file=/tmp/a b.txt",
                "--uri",
                "file:///tmp/a%20b.txt",
                "--all",
                "/tmp/a b.txt",
                "/tmp/café.txt",
                "--uris",
                "file:///tmp/a%20b.txt",
                "file:///tmp/caf%C3%A9.txt",
                "--icon",
                "editor",
                "Editor",
                "/usr/share/applications/editor.desktop",
                "100%",
            ]
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn custom_command_appends_files_without_a_file_code() {
        let path = PathBuf::from("/tmp/a b.txt");
        assert_eq!(
            expand_command("touch", std::slice::from_ref(&path)).unwrap(),
            ["touch", "/tmp/a b.txt"]
        );
        assert_eq!(
            expand_command(r#"editor --wait "%f""#, std::slice::from_ref(&path)).unwrap(),
            ["editor", "--wait", "/tmp/a b.txt"]
        );
        assert_eq!(
            expand_command("echo %%", std::slice::from_ref(&path)).unwrap(),
            ["echo", "%", "/tmp/a b.txt"]
        );
    }

    #[test]
    fn custom_command_rejects_empty_input_and_unclosed_quotes() {
        let path = [PathBuf::from("/tmp/a.txt")];
        let empty = expand_command("   ", &path).unwrap_err();
        assert_eq!(empty.kind(), io::ErrorKind::InvalidInput);
        let unclosed = expand_command("echo \"oops", &path).unwrap_err();
        assert_eq!(unclosed.kind(), io::ErrorKind::InvalidInput);
        let dropped = expand_command("%d", &path).unwrap_err();
        assert_eq!(dropped.kind(), io::ErrorKind::InvalidInput);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn registered_apps_are_deduped_sorted_with_default_first() {
        let entries = vec![
            entry("zeta.desktop", "Zeta", &["text/plain"]),
            entry("alpha.desktop", "alpha", &["text/plain"]),
            entry("beta.desktop", "Beta", &["text/plain"]),
            entry("alpha.desktop", "Alpha Duplicate", &["text/plain"]),
            entry("image.desktop", "Image", &["image/png"]),
        ];
        let targets = build_targets("text/plain", Some("zeta.desktop"), entries);
        assert_eq!(targets.mime.as_deref(), Some("text/plain"));
        assert_eq!(
            targets.default.as_ref().map(|app| app.id.as_str()),
            Some("zeta.desktop")
        );
        let ids: Vec<&str> = targets.apps.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(ids, ["zeta.desktop", "alpha.desktop", "beta.desktop"]);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn default_resolution_matches_the_desktop_id_and_falls_back_when_missing() {
        let entries = vec![
            entry("zeta.desktop", "Zeta", &["text/plain"]),
            entry("alpha.desktop", "Alpha", &["text/plain"]),
        ];
        let targets = build_targets("text/plain", Some("zeta.desktop"), entries.clone());
        assert_eq!(targets.default.unwrap().id, "zeta.desktop");
        assert_eq!(targets.apps[0].id, "zeta.desktop");

        let missing = build_targets("text/plain", Some("missing.desktop"), entries);
        assert!(missing.default.is_none());
        let ids: Vec<&str> = missing.apps.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(ids, ["alpha.desktop", "zeta.desktop"]);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_default_app_without_the_mime_is_still_offered_first() {
        let entries = vec![
            entry("zeta.desktop", "Zeta", &["image/png"]),
            entry("alpha.desktop", "Alpha", &["text/plain"]),
        ];
        let targets = build_targets("text/plain", Some("zeta.desktop"), entries);
        assert_eq!(targets.default.unwrap().id, "zeta.desktop");
        let ids: Vec<&str> = targets.apps.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(ids, ["zeta.desktop", "alpha.desktop"]);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("corrodex-opener-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn local_desktop_dirs_win_and_duplicate_ids_keep_the_higher_priority_entry() {
        let base = temp_dir("dirs");
        let local = base.join("local");
        let system = base.join("system");
        std::fs::create_dir_all(local.join("applications")).unwrap();
        std::fs::create_dir_all(system.join("applications")).unwrap();
        let body = |name: &str| {
            format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec={name} %f\nMimeType=text/plain;\n"
            )
        };
        std::fs::write(
            local.join("applications/editor.desktop"),
            body("Local Editor"),
        )
        .unwrap();
        std::fs::write(
            system.join("applications/editor.desktop"),
            body("System Editor"),
        )
        .unwrap();
        std::fs::write(system.join("applications/viewer.desktop"), body("Viewer")).unwrap();

        let entries = desktop_entries_in(&[local, system]);
        let names: Vec<&str> = entries
            .iter()
            .map(|entry| entry.app.name.as_str())
            .collect();
        assert_eq!(names, ["Local Editor", "Viewer"]);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_hidden_local_entry_hides_the_system_copy() {
        let base = temp_dir("hidden");
        let local = base.join("local");
        let system = base.join("system");
        std::fs::create_dir_all(local.join("applications")).unwrap();
        std::fs::create_dir_all(system.join("applications")).unwrap();
        let body = |hidden: bool| {
            format!(
                "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor %f\nHidden={hidden}\n"
            )
        };
        std::fs::write(local.join("applications/editor.desktop"), body(true)).unwrap();
        std::fs::write(system.join("applications/editor.desktop"), body(false)).unwrap();

        assert!(desktop_entries_in(&[local, system]).is_empty());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_files_in_subdirectories_get_hyphenated_ids() {
        let base = temp_dir("subdir");
        let data = base.join("share");
        std::fs::create_dir_all(data.join("applications/kde")).unwrap();
        std::fs::write(
            data.join("applications/kde/editor.desktop"),
            "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor %f\n",
        )
        .unwrap();
        let entries = desktop_entries_in(&[data]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].app.id, "kde-editor.desktop");
        std::fs::remove_dir_all(base).unwrap();
    }
}
