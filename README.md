# corrodex

![corrodex](assets/corrodex.png)

A native file manager written in Rust with [Rune](https://github.com/anomalyco/rune).

## Run

```sh
cargo run                       # the current folder
cargo run -- ~/Downloads        # a folder
cargo run -- --snap /tmp/corrodex.png --scene files   # headless
```

## Install

Prebuilt Linux, macOS and Windows binaries are attached to each
[release](https://github.com/ishaan-jindal/corrodex/releases). The version line
is 0.x for now: the app works, but its surface can still change.

## Build

```sh
cargo build --release
cargo test
```

On Linux the window needs `libxkbcommon-dev` and `libwayland-dev` to build, and
a Vulkan driver at runtime.
