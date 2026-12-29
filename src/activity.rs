//! Folder activity scans for the recent page and landing their batches.

use std::path::PathBuf;

use crate::app::Fnav;
use crate::files::{self, FolderActivity};
use crate::navigation::{Page, recent_entries};

/// A finished activity scan for the displayed recent folders.
#[derive(Clone, Debug)]
pub(crate) struct ActivityBatch {
    pub(crate) revision: u64,
    pub(crate) items: Vec<FolderActivity>,
}

pub(crate) fn cancel_activity(s: &mut Fnav) {
    s.activity.cancel();
    s.activity_items.clear();
}

/// The recent folders the page displays, newest first, with their last visit times.
pub(crate) fn activity_requests(s: &Fnav) -> Vec<(PathBuf, u64)> {
    recent_entries(s)
        .into_iter()
        .map(|folder| (folder.path.clone(), folder.last_visit))
        .collect()
}

/// Scans the displayed recent folders off the UI thread.
pub(crate) fn request_activity(s: &mut Fnav) {
    if s.page != Page::Recent {
        cancel_activity(s);
        return;
    }
    let requests = activity_requests(s);
    if requests.is_empty() {
        s.activity.cancel();
        s.activity_items.clear();
        s.revision = s.revision.wrapping_add(1);
        return;
    }
    let revision = s.history_revision;
    let show_hidden = s.show_hidden;
    s.activity.request(
        (revision, requests, show_hidden),
        |(revision, requests, hidden)| ActivityBatch {
            revision,
            items: files::folder_activities(requests, hidden),
        },
    );
}

/// Lands a finished activity batch; stale history revisions and other pages are dropped.
pub(crate) fn apply_activity(s: &mut Fnav, batch: ActivityBatch) -> bool {
    if s.page != Page::Recent || batch.revision != s.history_revision {
        return false;
    }
    s.activity_items = batch
        .items
        .into_iter()
        .map(|item| (item.path.clone(), item))
        .collect();
    s.revision = s.revision.wrapping_add(1);
    true
}
