# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-17

### Added

- Linux desktop integration: a launcher entry, app icons and the matching
  window app id.
- Release packaging: a `.deb` and an AppImage.
- Multi-item selection, and opening every selected file.
- Sorting by name, modified, size or created, from the column header, the
  menu or the keyboard.
- A tooltip for truncated names.
- Persistent settings with a keybinding editor.
- An "Open terminal here" action.
- A code of conduct and a security policy.

### Changed

- The CI pipeline runs as independent fmt, check, test and snap jobs, and
  skips the Rust jobs when no Rust input changed.

### Fixed

- Long prompt text wraps in the dialog instead of overflowing.
- Terminal editors open in their own window.
