//! Navigation between folders and the history pages, back/forward, and visit history.

use std::path::{Path, PathBuf};

use crate::activity::{cancel_activity, request_activity};
use crate::app::{Fnav, close_properties, end_search, reload};
use crate::history::{FolderHistory, now_secs};

/// The main surface: the open folder, or one of the two history pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Folder,
    Recent,
    Frequent,
}

/// A place in the back/forward history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Location {
    Folder(PathBuf),
    Recent,
    Frequent,
}

/// Opens a folder without touching the history, as a history move or a landing scene does.
fn set_dir(s: &mut Fnav, dir: PathBuf) {
    s.dir = dir;
    s.error = None;
    s.page = Page::Folder;
    s.address.text = s.dir.display().to_string();
    s.address_menu = None;
    s.address_complete.cancel();
    s.entries.clear();
    s.selected.clear();
    s.rows_revision = s.rows_revision.wrapping_add(1);
    s.menu = None;
    s.size_queue.clear();
    close_properties(s);
    s.alt_toggle_due = None;
    cancel_activity(s);
    end_search(s);
    reload(s);
}

fn current_location(s: &Fnav) -> Location {
    match s.page {
        Page::Folder => Location::Folder(s.dir.clone()),
        Page::Recent => Location::Recent,
        Page::Frequent => Location::Frequent,
    }
}

/// Notes a visit to a folder; the recent and frequent pages rank from this history.
pub(crate) fn record_visit(s: &mut Fnav, dir: &Path) {
    s.history.record(dir, now_secs());
    s.history_revision = s.history_revision.wrapping_add(1);
    if s.page == Page::Recent {
        s.activity_items.clear();
        request_activity(s);
    }
    s.revision = s.revision.wrapping_add(1);
}

/// Opens a folder, so Back can return to where the app was.
pub(crate) fn navigate(s: &mut Fnav, dir: PathBuf) {
    if s.page == Page::Folder && dir == s.dir {
        return;
    }
    let current = current_location(s);
    s.back.push(current);
    s.forward.clear();
    set_dir(s, dir.clone());
    record_visit(s, &dir);
}

/// Opens a history page, pushing the previous folder or page for Back.
pub(crate) fn open_page(s: &mut Fnav, page: Page) {
    if page == Page::Folder {
        leave_page(s);
        return;
    }
    if s.page == page {
        return;
    }
    let current = current_location(s);
    s.back.push(current);
    s.forward.clear();
    enter_page(s, page);
}

fn enter_page(s: &mut Fnav, page: Page) {
    let leaving_recent = s.page == Page::Recent;
    s.page = page;
    s.address.focused = false;
    s.address_menu = None;
    s.address_complete.cancel();
    s.address.text = s.dir.display().to_string();
    s.menu = None;
    s.typeahead = None;
    s.search.focused = false;
    close_properties(s);
    s.alt_toggle_due = None;
    end_search(s);
    if leaving_recent || page != Page::Recent {
        cancel_activity(s);
    }
    if page == Page::Recent {
        request_activity(s);
    }
    s.revision = s.revision.wrapping_add(1);
}

/// Leaves a history page for the last real folder without touching the folder itself.
pub(crate) fn leave_page(s: &mut Fnav) {
    if s.page == Page::Folder {
        return;
    }
    s.page = Page::Folder;
    s.search.focused = false;
    end_search(s);
    cancel_activity(s);
    s.menu = None;
    s.typeahead = None;
    close_properties(s);
    s.alt_toggle_due = None;
    s.revision = s.revision.wrapping_add(1);
}

fn restore_location(s: &mut Fnav, location: Location) {
    match location {
        Location::Folder(path) => {
            set_dir(s, path.clone());
            record_visit(s, &path);
        }
        Location::Recent => enter_page(s, Page::Recent),
        Location::Frequent => enter_page(s, Page::Frequent),
    }
}

pub(crate) fn back(s: &mut Fnav) {
    let Some(previous) = s.back.pop() else { return };
    let current = current_location(s);
    s.forward.push(current);
    restore_location(s, previous);
}

pub(crate) fn forward(s: &mut Fnav) {
    let Some(next) = s.forward.pop() else { return };
    let current = current_location(s);
    s.back.push(current);
    restore_location(s, next);
}

fn visible_entries<'a>(s: &Fnav, ordered: Vec<&'a FolderHistory>) -> Vec<&'a FolderHistory> {
    let query = s.search.text.trim().to_lowercase();
    ordered
        .into_iter()
        .filter(|folder| folder_matches(folder, &query))
        .take(6)
        .collect()
}

/// The recent page's visible entries: at most the hero plus five rows, filtered by the query.
pub(crate) fn recent_entries(s: &Fnav) -> Vec<&FolderHistory> {
    visible_entries(s, s.history.recent())
}

/// The frequent page's visible cards, at most six, filtered by the query.
pub(crate) fn frequent_entries(s: &Fnav) -> Vec<&FolderHistory> {
    visible_entries(s, s.history.frequent())
}

fn folder_matches(folder: &FolderHistory, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let name = folder
        .path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.contains(query) || folder.path.to_string_lossy().to_lowercase().contains(query)
}

/// Digit shortcuts on a history page open the numbered row or card.
pub(crate) fn jump_page(s: &mut Fnav, digit: usize) {
    if digit == 0 {
        return;
    }
    let target = match s.page {
        Page::Folder => return,
        Page::Recent => recent_entries(s)
            .get(digit)
            .map(|folder| folder.path.clone()),
        Page::Frequent => frequent_entries(s)
            .get(digit - 1)
            .map(|folder| folder.path.clone()),
    };
    if let Some(path) = target {
        navigate(s, path);
    }
}

/// Clears only the visit history; pins and settings stay.
pub(crate) fn clear_history(s: &mut Fnav) {
    s.history.clear();
    s.history_revision = s.history_revision.wrapping_add(1);
    s.suggestion_dismissed = false;
    cancel_activity(s);
    if s.page == Page::Recent {
        request_activity(s);
    }
    s.revision = s.revision.wrapping_add(1);
}
