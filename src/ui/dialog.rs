//! The modal: a name prompt or a permanent delete to confirm.

use std::path::PathBuf;

use rune::tok;
use rune::{
    Color, El, ScrollSpec, TextEdit, Transition, col, el, icon, oklch, row, text, text_input,
};

use crate::actions::{paste_with, submit_prompt};
use crate::app::{Fnav, Prompt};
use crate::files::{Conflict, LinkKind};
use crate::ui::icons;
use crate::ui::theme::{
    BUTTON, CANCEL_BORDER, DIALOG_BODY, DIALOG_TITLE, FIELD_BG, FIELD_BORDER, MENU_BG, MENU_BORDER,
    SECONDARY, TEXT, Width,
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
        Prompt::ResetSettings => (
            "Reset all settings".to_owned(),
            "Reset all settings?".to_owned(),
            "Reset",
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
                text("This restores defaults, including keybindings. Pins and recents are kept.")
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
    }

    let mut buttons = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .mt(18.0)
        .flex_wrap()
        .child(cancel_button());
    if matches!(prompt, Prompt::Conflict(_)) {
        buttons = buttons
            .child(choice_button("Skip", Conflict::Skip))
            .child(choice_button("Keep both", Conflict::KeepBoth));
    }
    let delete = matches!(prompt, Prompt::Delete(_));
    sheet = sheet.child(buttons.child(confirm_button(confirm, delete)));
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

fn prompt_edit(s: &mut Fnav) -> &mut TextEdit {
    match s.prompt.as_mut().expect("the name prompt") {
        Prompt::NewFolder(edit) | Prompt::Rename(edit) | Prompt::Link { edit, .. } => edit,
        _ => unreachable!("only name prompts have an input"),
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

fn cancel_button() -> El {
    el().h(36.0)
        .px(16.0)
        .radius(8.0)
        .center()
        .border(1.0, CANCEL_BORDER)
        .hover(oklch(1.0, 0.0, 0.0).alpha(0.04))
        .press(oklch(1.0, 0.0, 0.0).alpha(0.07))
        .press_scale(0.97)
        .role("button")
        .label("Cancel")
        .help("Cancel")
        .child(text("Cancel").font(BUTTON).color(TEXT))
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
        .on_press(|s| submit_prompt(s))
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
