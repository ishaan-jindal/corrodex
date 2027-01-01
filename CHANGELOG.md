# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Batch rename: select two or more items and press `F2` to apply a pattern with
  `{n}`, `{name}`, and `{ext}` placeholders. The dialog previews old and new
  names and refuses existing or duplicate targets.
- Hold **Alt** for 350 ms to toggle a docked Properties panel, or open it from
  the row context menu or status bar. It shows name, location, type, exact size
  or live folder contents with cancellable counting, dates, and Unix
  permissions with a read/write/run matrix.

## [0.5.0] - 2026-12-29

### Added

- Long copy, move, and delete operations show progress with an ETA and can be
  cancelled from the status bar.
- Operation failures are kept in a capped operation log with path and reason.
- Cut and copied items show badges in the file list, with cut rows dimmed and a
  clipboard summary in the status bar.
- Files show their default application in the context menu.
- **Open with…** lists registered applications and accepts a custom command.
- The Open with dialog can remember a choice per extension for the session.
- The Open with dialog can set the selected application as the system default.
- Recent and Frequent are now full pages backed by persisted visit history.
- Recent folders show files changed and created since the last visit.
- Frequent folders show ranked cards with 14-day visit charts and trend labels.
- Recent and Frequent pages show usual-subfolder chips.
- Number keys jump directly to entries on the Recent and Frequent pages.
- Path completion in the address bar suggests matching folders and files as
  you type. Arrow keys select a suggestion, Tab completes it, and Enter opens
  the folder.
- The file context menu creates symbolic and hard links.
- Press `?` to open a keyboard shortcut sheet generated from the live keymap
  and grouped by area.
- Every control has a short tooltip.
- Toolbar and status action tooltips show their configured shortcuts.

### Changed

- Recent and Frequent navigation now sits above Places in the sidebar.
- The sidebar no longer lists recent and frequent folders.
- Folder icons use a solid monochrome style.
- Sort options moved under a **Sort by** submenu in the context menu.

## [0.4.0] - 2026-12-28

### Added

- Type-ahead selection in the listing: type a name prefix to jump to the
  matching row, keep typing to narrow it, Backspace to shorten it, and pause
  briefly to start fresh. It matches case-insensitively, wraps around, and
  works on search hits.
- Context menu actions are grouped by intent with icons, and unavailable
  actions stay visible but disabled so the menu no longer changes shape
  between targets.
- Stable releases now publish to the Arch User Repository.

### Changed

- Prompt state is modeled as one typed enum, so each prompt carries only the
  edit or targets it acts on.
- Release binaries are stripped, cutting about 22% off the Linux binary size.

## [0.3.0] - 2026-12-23

### Added

- Live refresh of the listing when the open folder changes on disk.
- Conflict handling when pasting over existing names: overwrite, skip or
  keep both, asked once for the whole batch.
- Cut and copy in the row context menu.
- A collapsible sidebar that folds to an icon rail, and layout bands that
  fit the toolbar, list and status bar to the window width.

### Fixed

- Overwriting an item no longer loses it when the paste fails midway.
- A batch that targets the same name twice asks instead of silently
  clobbering one copy.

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
