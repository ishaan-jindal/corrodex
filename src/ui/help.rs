use rune::tok;
use rune::{Color, El, ScrollSpec, Transition, col, el, row, text};

use crate::app::Fnav;
use crate::keymap::{Action, ActionGroup};
use crate::ui::icons;
use crate::ui::theme::{
    DIALOG_TITLE, MENU_BG, MENU_BORDER, META, MUTED, SECONDARY, SEPARATOR, TEXT, Width, theme,
};
use crate::ui::widgets::{icon_button, keycap};

pub(crate) fn help_scrim(s: &Fnav) -> Option<El> {
    if !s.help_open {
        return None;
    }
    Some(
        el().key("help-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::BLACK.alpha(0.55))
            .a11y_hidden()
            .transition(Transition::opacity()),
    )
}

pub(crate) fn help_sheet(s: &Fnav, width: Width) -> Option<El> {
    if !s.help_open {
        return None;
    }
    let sheet = col()
        .key("help-sheet")
        .grow(1.0)
        .h_full()
        .max_w(720.0)
        .max_h(640.0)
        .radius(12.0)
        .fill(MENU_BG)
        .border(1.0, MENU_BORDER)
        .shadow(12.0, 32.0, theme().shadow)
        .role("dialog")
        .label("Keyboard shortcuts")
        .modal(true, |s: &mut Fnav| s.help_open = false)
        .transition(Transition::scale(0.97).springs(tok::motion::pair::GLIDE))
        .child(header())
        .child(rule())
        .child(body(s, width));
    Some(
        el().key("help-layer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .padding(12.0)
            .justify_center()
            .center_y()
            .transition(Transition::none())
            .child(sheet),
    )
}

fn header() -> El {
    row()
        .w_full()
        .h(60.0)
        .shrink()
        .px(20.0)
        .center_y()
        .child(text("Keyboard shortcuts").font(DIALOG_TITLE).color(TEXT))
        .child(el().grow(1.0))
        .child(
            icon_button("Close help", &icons::CLOSE, 16.0, SECONDARY, |s, _| {
                s.help_open = false
            })
            .ml(14.0),
        )
}

fn rule() -> El {
    row()
        .w_full()
        .px(20.0)
        .shrink()
        .child(el().grow(1.0).h(1.0).fill(SEPARATOR))
}

fn body(s: &Fnav, width: Width) -> El {
    let mut scroll = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(24.0);
    if width >= Width::Medium {
        let mid = ActionGroup::ALL.len() / 2;
        let (left, right) = ActionGroup::ALL.split_at(mid);
        scroll = scroll.child(
            row()
                .w_full()
                .gap(24.0)
                .px(20.0)
                .py(16.0)
                .child(group_column(s, left).grow(1.0).min_w(0.0))
                .child(group_column(s, right).grow(1.0).min_w(0.0)),
        );
    } else {
        scroll = scroll.child(group_column(s, ActionGroup::ALL).w_full().px(20.0).py(16.0));
    }
    scroll
}

fn group_column(s: &Fnav, groups: &[ActionGroup]) -> El {
    let mut column = col();
    for &group in groups {
        if let Some(block) = group_block(s, group) {
            column = column.child(block);
        }
    }
    column
}

fn group_block(s: &Fnav, group: ActionGroup) -> Option<El> {
    let actions: Vec<Action> = Action::ALL
        .iter()
        .copied()
        .filter(|action| action.group() == group && !s.keymap.chords(*action).is_empty())
        .collect();
    if actions.is_empty() {
        return None;
    }
    let mut block = col()
        .w_full()
        .pb(16.0)
        .child(text(group.label()).font(META).color(MUTED).mb(6.0));
    for action in actions {
        block = block.child(action_row(s, action));
    }
    Some(block)
}

fn action_row(s: &Fnav, action: Action) -> El {
    let mut keys = row().gap(10.0).center_y().shrink();
    for chord in s.keymap.chords(action) {
        let mut caps = row().gap(4.0).center_y();
        for cap in chord.keycaps_on(rune::KeyPlatform::current()) {
            caps = caps.child(keycap(cap));
        }
        keys = keys.child(caps);
    }
    row()
        .key(format!("help-action-{}", action.id()))
        .w_full()
        .min_h(26.0)
        .center_y()
        .child(
            text(action.label())
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .font(META)
                .color(TEXT),
        )
        .child(keys)
}
