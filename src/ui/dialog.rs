//! The modal: a name prompt or a delete confirmation.

use rune::tok::{self, type_};
use rune::{Color, El, Transition, col, el, oklch, row, text, text_input};

use crate::actions::submit_prompt;
use crate::app::{Fnav, PromptKind};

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

pub(crate) fn prompt_sheet(s: &Fnav, t: tok::Theme) -> Option<El> {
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
            .child(
                el().h(28.0)
                    .px(10.0)
                    .radius(6.0)
                    .center()
                    .hover(t.hover)
                    .press(t.press)
                    .press_scale(0.97)
                    .role("button")
                    .label("Cancel")
                    .child(text("Cancel").font(type_::LABEL).color(t.text))
                    .on_press(|s: &mut Fnav| s.prompt = None),
            )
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
