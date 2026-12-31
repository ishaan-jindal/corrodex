//! corrodex: a small file manager. Opens the current folder (or the first argument), lists it,
//! and walks around with the pointer or the keyboard.
//!
//! ```sh
//! cargo run
//! cargo run -- ~/Downloads
//! cargo run -- --snap corrodex.png --scene files   # headless
//! ```

#![forbid(unsafe_code)]

mod actions;
mod activity;
mod app;
mod files;
mod fuzzy;
mod history;
mod keymap;
mod navigation;
mod opener;
mod scenes;
mod settings;
mod ui;

#[cfg(test)]
mod tests;

use std::sync::OnceLock;

use rune::{AppSpec, Tx, WindowHandle, WindowOptions};

use crate::app::Fnav;

/// The window's handle, kept from first-frame readiness so a close can save its frame.
static WINDOW: OnceLock<WindowHandle> = OnceLock::new();

fn main() {
    rune::prewarm_gpu();
    // Matches the window to corrodex.desktop: Wayland app_id, X11 WM_CLASS.
    rune::tooling::set_app_id("corrodex");
    // The saved frame applies before the window exists; the app reads the rest itself.
    let mut options = WindowOptions::default();
    if let Some(window) = app::startup_settings().0.window {
        options.position = Some((window.x, window.y));
        options.physical_size = Some((window.width, window.height));
    }
    // Modifier presses arrive as key events, so a click knows Shift and Cmd are held.
    rune::App::new(AppSpec::<Fnav> {
        scenes: &[
            ("files", scenes::scene_files),
            ("recent", scenes::scene_recent),
            ("frequent", scenes::scene_frequent),
            ("help", scenes::scene_help),
            ("settings", scenes::scene_settings),
            ("keybindings", scenes::scene_keybindings),
        ],
        setup: Some(app::setup),
        poll: Some(app::poll),
        on_key: Some(actions::on_key),
        min_size: Some((520.0, 400.0)),
        ..AppSpec::new("corrodex", (1120.0, 760.0), app::init, ui::view)
    })
    .window_options(options)
    .on_ready(|handle| {
        let _ = WINDOW.set(handle.clone());
    })
    .on_close(save_window)
    .on_quit(save_window)
    .on_modifiers(app::on_modifiers)
    .modifier_keys()
    .run();
}

/// Remembers the window's normal frame for the next launch. A maximized, minimized or
/// full-screen close keeps the last normal one instead of saving that size as the frame.
fn save_window(s: &mut Fnav, _: &mut Tx) {
    let Some(placement) = WINDOW.get().and_then(|handle| handle.placement()) else {
        return;
    };
    if placement.maximized || placement.minimized || placement.full_screen {
        return;
    }
    s.window = Some(settings::Window {
        x: placement.position.0,
        y: placement.position.1,
        width: placement.content_size.0,
        height: placement.content_size.1,
    });
    app::persist_now(s);
}
