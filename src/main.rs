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
mod app;
mod files;
mod fuzzy;
mod ui;

#[cfg(test)]
mod tests;

use rune::AppSpec;

use crate::app::Fnav;

fn main() {
    rune::prewarm_gpu();
    // Modifier presses arrive as key events, so a click knows Shift and Cmd are held.
    rune::App::new(AppSpec::<Fnav> {
        scenes: &[("files", app::scene_files)],
        setup: Some(app::setup),
        poll: Some(app::poll),
        on_key: Some(actions::on_key),
        min_size: Some((520.0, 400.0)),
        ..AppSpec::new("corrodex", (1120.0, 760.0), app::init, ui::view)
    })
    .modifier_keys()
    .run();
}
