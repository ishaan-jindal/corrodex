//! The modal: a name prompt or a permanent delete to confirm.

use std::path::PathBuf;

use rune::tok;
use rune::{
    Color, El, ScrollSpec, TextEdit, Transition, col, el, icon, oklch, row, text, text_input,
};

use crate::actions::{
    choose_open_app, paste_with, run_open_command, set_open_default, submit_prompt,
    toggle_open_remember,
};
use crate::app::{Fnav, Prompt};
use crate::files::{Conflict, LinkKind};
use crate::opener::{self, DesktopApp, OpenTargets};
use crate::ui::icons;
use crate::ui::theme::{
    BUTTON, CANCEL_BORDER, DIALOG_BODY, DIALOG_TITLE, FIELD_BG, FIELD_BORDER, MENU_BG, MENU_BORDER,
    META, SECONDARY, TEXT, TRACK_OFF, TRACK_ON, Width,
};

/// The dimming layer, a sibling of the sheet so the two fades don't multiply.
pub(crate) fn prompt_scrim(s: &Fnav) -> Option<El> {
    s.prompt.as_ref()?;
    Some(
        el().key("scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.55))
            .a11y_hidden()
            .transition(Transition::opacity()),
    )
}

pub(crate) fn prompt_sheet(s: &Fnav, width: Width) -> Option<El> {
    let prompt = s.prompt.as_ref()?;
    let (label, title, confirm) = match prompt {
        Prompt::NewFolder(_) => ("New folder".to_owned(), "New folder".to_owned(), "Create"),
        Prompt::Rename(_) => ("Rename".to_owned(), "Rename".to_owned(), "Rename"),
        Prompt::Link { kind, .. } => {
            let title = match kind {
                LinkKind::Symbolic => "New symbolic link",
                LinkKind::Hard => "New hard link",
            };
            (title.to_owned(), title.to_owned(), "Create")
        }
        Prompt::Delete(targets) => (
            match targets.len() {
                1 => format!("Delete permanently: {}", target_name(targets)),
                count => format!("Delete permanently: {count} items"),
            },
            "Delete permanently?".to_owned(),
            "Delete",
        ),
        Prompt::Conflict(_) => (
            "Paste conflicts".to_owned(),
            "Replace existing items?".to_owned(),
            "Overwrite",
        ),
        Prompt::OpLog => (
            "Operation log".to_owned(),
            "Operation log".to_owned(),
            "Close",
        ),
        Prompt::ResetSettings => (
            "Reset all settings".to_owned(),
            "Reset all settings?".to_owned(),
            "Reset",
        ),
        Prompt::OpenWith { .. } => (
            "Open with".to_owned(),
            "Open with".to_owned(),
            "Run command",
        ),
    };
    let mut sheet = col()
        .key("prompt")
        .w_frac(1.0)
        .max_w(454.0)
        .padding(24.0)
        .radius(12.0)
        .fill(MENU_BG)
        .border(1.0, MENU_BORDER)
        .shadow(12.0, 32.0, tok::theme(true).shadow)
        .role("dialog")
        .label(label)
        .modal(true, |s: &mut Fnav| s.prompt = None)
        .transition(Transition::scale(0.96).springs(tok::motion::pair::GLIDE))
        .child(text(title).font(DIALOG_TITLE).color(TEXT));

    match prompt {
        Prompt::Delete(targets) => {
            sheet = sheet.child(
                text(delete_body(s, targets))
                    .wrap()
                    .font(DIALOG_BODY)
                    .color(SECONDARY)
                    .mt(8.0),
            );
        }
        Prompt::ResetSettings => {
            sheet = sheet.child(
                text("This restores defaults, including keybindings. Pins and history are kept.")
                    .wrap()
                    .font(DIALOG_BODY)
                    .color(SECONDARY)
                    .mt(8.0),
            );
        }
        Prompt::Conflict(targets) => {
            sheet = sheet.child(
                text(conflict_body(targets))
                    .wrap()
                    .font(DIALOG_BODY)
                    .color(SECONDARY)
                    .mt(8.0),
            );
        }
        Prompt::OpLog => {
            sheet = sheet.child(op_log_body(s));
        }
        Prompt::NewFolder(edit) | Prompt::Rename(edit) | Prompt::Link { edit, .. } => {
            sheet = sheet.child(
                text_input(edit, DIALOG_BODY)
                    .key("prompt-input")
                    .single_line()
                    .w_full()
                    .h(36.0)
                    .mt(8.0)
                    .padding(10.0)
                    .radius(8.0)
                    .fill(FIELD_BG)
                    .border(1.0, FIELD_BORDER)
                    .color(TEXT)
                    .label("Name")
                    .help("Name")
                    .placeholder("Name", SECONDARY)
                    .on_edit(prompt_edit)
                    .on_submit(|s: &mut Fnav, _| submit_prompt(s)),
            );
        }
        Prompt::OpenWith {
            path,
            targets,
            edit,
            remember,
        } => {
            sheet = sheet.child(open_with_body(path, targets, edit, *remember));
        }
    }

    let mut buttons = row().w_full().justify_end().gap(8.0).mt(18.0).flex_wrap();
    if matches!(prompt, Prompt::OpLog) {
        sheet = sheet.child(buttons.child(close_button()));
    } else {
        buttons = buttons.child(cancel_button());
        if matches!(prompt, Prompt::Conflict(_)) {
            buttons = buttons
                .child(choice_button("Skip", Conflict::Skip))
                .child(choice_button("Keep both", Conflict::KeepBoth));
        }
        if let Prompt::OpenWith { edit, .. } = prompt {
            sheet = sheet.child(buttons.child(run_command_button(!edit.text.trim().is_empty())));
        } else {
            let delete = matches!(prompt, Prompt::Delete(_));
            sheet = sheet.child(buttons.child(confirm_button(confirm, delete)));
        }
    }
    if width == Width::Tiny {
        sheet = sheet.h_full().scroll(ScrollSpec {
            stick_bottom: false,
        });
    }

    // Instant presence boundary: the sheet animates inside it, the scrim fades beside it.
    let mut layer = el()
        .key("prompt-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .px(16.0)
        .transition(Transition::none());
    layer = if width == Width::Tiny {
        layer.py(8.0)
    } else {
        layer.center()
    };
    Some(layer.child(sheet))
}

fn open_with_body(path: &PathBuf, targets: &OpenTargets, edit: &TextEdit, remember: bool) -> El {
    let file_name = target_name(std::slice::from_ref(path));
    let mut list = col()
        .key("open-apps")
        .w_full()
        .max_h(132.0)
        .mt(12.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if targets.apps.is_empty() {
        list = list.child(
            text("No registered apps found")
                .font(META)
                .color(SECONDARY)
                .py(6.0),
        );
    }
    for app in &targets.apps {
        list = list.child(open_app_row(app, targets));
    }
    let body = col()
        .w_full()
        .child(
            text(file_name)
                .truncate()
                .font(DIALOG_BODY)
                .color(SECONDARY)
                .mt(4.0),
        )
        .child(list)
        .child(
            text_input(edit, DIALOG_BODY)
                .key("open-command")
                .single_line()
                .w_full()
                .h(36.0)
                .mt(12.0)
                .padding(10.0)
                .radius(8.0)
                .fill(FIELD_BG)
                .border(1.0, FIELD_BORDER)
                .color(TEXT)
                .label("Command")
                .help("Command to run with the file; %f is the file path")
                .placeholder("Command (use %f for the file)", SECONDARY)
                .on_edit(prompt_edit)
                .on_submit(|s: &mut Fnav, _| run_open_command(s)),
        )
        .child(
            text("Use %f for the file path")
                .font(META)
                .color(SECONDARY)
                .mt(4.0),
        );
    match opener::extension_key(path) {
        Some(ext) => body.child(open_remember_row(
            &format!("Remember for .{ext} files this session"),
            remember,
        )),
        None => body,
    }
}

fn open_app_row(app: &DesktopApp, targets: &OpenTargets) -> El {
    let is_default = targets
        .default
        .as_ref()
        .is_some_and(|default| default.id == app.id);
    let id = app.id.clone();
    let app_for_open = app.clone();
    let mut open = el()
        .key(format!("open-app-{id}"))
        .grow(1.0)
        .min_w(0.0)
        .h(36.0)
        .px(10.0)
        .radius(8.0)
        .center_y()
        .fill(Color::TRANSPARENT)
        .hover(oklch(1.0, 0.0, 0.0).alpha(0.04))
        .press(oklch(1.0, 0.0, 0.0).alpha(0.07))
        .press_scale(0.98)
        .role("button")
        .label(app.name.clone())
        .help(format!("Open in {}", app.name))
        .on_press(move |s: &mut Fnav| choose_open_app(s, app_for_open.clone()))
        .child(
            text(app.name.clone())
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(DIALOG_BODY)
                .color(TEXT),
        );
    if is_default {
        open = open.child(
            el().h(18.0)
                .px(6.0)
                .radius(5.0)
                .center()
                .border(1.0, FIELD_BORDER)
                .child(text("Default").font(META).color(SECONDARY)),
        );
    }
    let mut row_el = row()
        .key(format!("open-app-row-{id}"))
        .w_full()
        .gap(4.0)
        .center_y()
        .child(open);
    if !is_default && let Some(mime) = targets.mime.as_deref() {
        let app_for_default = app.clone();
        row_el = row_el.child(
            el().key(format!("open-default-{id}"))
                .h(28.0)
                .px(8.0)
                .radius(6.0)
                .center()
                .hover(oklch(1.0, 0.0, 0.0).alpha(0.04))
                .press(oklch(1.0, 0.0, 0.0).alpha(0.07))
                .press_scale(0.97)
                .role("button")
                .label("Set default")
                .help(format!("Make {} the default app for {mime}", app.name))
                .child(text("Set default").font(META).color(SECONDARY))
                .on_press(move |s: &mut Fnav| set_open_default(s, app_for_default.clone())),
        );
    }
    row_el
}

fn open_remember_row(label: &str, remember: bool) -> El {
    let mut track = row()
        .key("open-remember")
        .w(38.0)
        .h(22.0)
        .radius(11.0)
        .padding(3.0)
        .center_y()
        .fill(if remember { TRACK_ON } else { TRACK_OFF })
        .press_scale(0.96)
        .role("switch")
        .label(label.to_owned())
        .help(label.to_owned())
        .checked(remember)
        .on_press(|s: &mut Fnav| toggle_open_remember(s));
    if remember {
        track = track.justify_end();
    }
    row()
        .w_full()
        .mt(12.0)
        .gap(10.0)
        .center_y()
        .child(track.child(el().size(16.0, 16.0).radius(8.0).fill(TEXT)))
        .child(
            text(label.to_owned())
                .font(DIALOG_BODY)
                .color(SECONDARY)
                .grow(1.0)
                .min_w(0.0),
        )
}

fn run_command_button(enabled: bool) -> El {
    let button = el()
        .key("open-run")
        .h(36.0)
        .px(16.0)
        .radius(8.0)
        .center()
        .fill(Color::WHITE)
        .hover(oklch(0.9, 0.0, 0.0))
        .press(oklch(0.8, 0.0, 0.0))
        .press_scale(0.97)
        .role("button")
        .label("Run command")
        .help("Run command")
        .child(text("Run command").font(BUTTON).color(Color::BLACK));
    if enabled {
        button.on_press(|s: &mut Fnav| run_open_command(s))
    } else {
        button.disabled(true).dim(0.45)
    }
}

fn prompt_edit(s: &mut Fnav) -> &mut TextEdit {
    match s.prompt.as_mut().expect("the name prompt") {
        Prompt::NewFolder(edit) | Prompt::Rename(edit) | Prompt::Link { edit, .. } => edit,
        Prompt::OpenWith { edit, .. } => edit,
        _ => unreachable!("only name and command prompts have an input"),
    }
}

/// The delete target's file name, for the prompt's label.
fn target_name(targets: &[PathBuf]) -> String {
    targets
        .first()
        .and_then(|target| target.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The delete copy: what goes, how much of it, and that it can't be undone.
pub(crate) fn delete_body(s: &Fnav, targets: &[PathBuf]) -> String {
    if targets.len() > 1 {
        return format!(
            "This permanently removes {} items. It can't be undone.",
            targets.len()
        );
    }
    let target = targets.first().map(|target| target.as_path());
    let folder = target
        .and_then(|target| s.rows().iter().find(|entry| entry.path == target))
        .is_some_and(|entry| entry.dir);
    let items = target
        .and_then(|target| s.sizes.get(target))
        .map(|state| state.items);
    match (folder, items) {
        (true, Some(1)) => {
            "This permanently removes the folder and its 1 item. It can't be undone.".into()
        }
        (true, Some(items)) => format!(
            "This permanently removes the folder and its {items} items. It can't be undone."
        ),
        (true, None) => "This permanently removes the folder. It can't be undone.".into(),
        (false, _) => "This permanently removes the file. It can't be undone.".into(),
    }
}

fn conflict_body(targets: &[PathBuf]) -> String {
    match targets.len() {
        1 => "1 item already exists here. Overwrite it, skip it, or keep both.".to_owned(),
        count => {
            format!("{count} items already exist here. Overwrite them, skip them, or keep both.")
        }
    }
}

fn op_log_body(s: &Fnav) -> El {
    let mut list = col()
        .key("op-log-list")
        .w_full()
        .max_h(220.0)
        .mt(12.0)
        .gap(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for (index, issue) in s.op_log.iter().rev().enumerate() {
        list = list.child(
            col()
                .key(format!("op-log-issue-{index}"))
                .w_full()
                .gap(2.0)
                .child(
                    text(issue.path.display().to_string())
                        .font(DIALOG_BODY)
                        .color(TEXT)
                        .truncate(),
                )
                .child(
                    text(issue.reason.clone())
                        .font(META)
                        .color(SECONDARY)
                        .wrap(),
                ),
        );
    }
    list
}

fn dialog_outline_button(label: &'static str) -> El {
    el().h(36.0)
        .px(16.0)
        .radius(8.0)
        .center()
        .border(1.0, CANCEL_BORDER)
        .hover(oklch(1.0, 0.0, 0.0).alpha(0.04))
        .press(oklch(1.0, 0.0, 0.0).alpha(0.07))
        .press_scale(0.97)
        .role("button")
        .label(label)
        .help(label)
        .child(text(label).font(BUTTON).color(TEXT))
}

fn cancel_button() -> El {
    dialog_outline_button("Cancel").on_press(|s: &mut Fnav| s.prompt = None)
}

fn close_button() -> El {
    dialog_outline_button("Close")
        .key("op-log-close")
        .on_press(|s: &mut Fnav| s.prompt = None)
}

/// The one solid control in the app: inverted white, so the default action reads at a glance.
fn confirm_button(confirm: &'static str, delete: bool) -> El {
    let mut button = el()
        .h(36.0)
        .px(16.0)
        .radius(8.0)
        .center()
        .fill(Color::WHITE)
        .hover(oklch(0.9, 0.0, 0.0))
        .press(oklch(0.8, 0.0, 0.0))
        .press_scale(0.97)
        .role("button")
        .label(confirm)
        .help(confirm);
    if delete {
        button = button
            .default_button()
            .child(icon(&icons::TRASH, 15.0).mr(8.0).color(Color::BLACK));
    }
    button
        .child(text(confirm).font(BUTTON).color(Color::BLACK))
        .on_press(|s: &mut Fnav| submit_prompt(s))
}

fn choice_button(label: &'static str, conflict: Conflict) -> El {
    el().h(36.0)
        .px(16.0)
        .radius(8.0)
        .center()
        .border(1.0, CANCEL_BORDER)
        .hover(oklch(1.0, 0.0, 0.0).alpha(0.04))
        .press(oklch(1.0, 0.0, 0.0).alpha(0.07))
        .press_scale(0.97)
        .role("button")
        .label(label)
        .help(label)
        .child(text(label).font(BUTTON).color(TEXT))
        .on_press(move |s: &mut Fnav| {
            s.prompt = None;
            paste_with(s, conflict);
        })
}
