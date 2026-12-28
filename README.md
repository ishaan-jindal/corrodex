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

Builds for Linux, macOS and Windows are attached to each
[release](https://github.com/ishaan-jindal/corrodex/releases). The version line
is 0.x for now: the app works, but its surface can still change.

### Linux

The release ships a `.deb` with the binary, the launcher entry and the icon:

```sh
sudo apt install ./corrodex_*.deb     # Debian/Ubuntu; elsewhere: sudo dpkg -i
```

On other distributions use the AppImage:

```sh
chmod +x corrodex-*.AppImage && ./corrodex-*.AppImage
```

On Arch Linux the stable release is published to the AUR:

```sh
paru -S corrodex
```

To make corrodex the default handler for folders:

```sh
xdg-mime default corrodex.desktop inode/directory
```

From the raw binary instead, install the launcher files by hand:

```sh
install -Dm755 corrodex ~/.local/bin/corrodex
install -Dm644 assets/corrodex.desktop ~/.local/share/applications/corrodex.desktop
install -Dm644 assets/corrodex-icon.png ~/.local/share/icons/hicolor/256x256/apps/corrodex.png
```

## Build

```sh
cargo build --release
cargo test
```

On Linux the window needs `libxkbcommon-dev` and `libwayland-dev` to build, and
a Vulkan driver at runtime.
