//! Visit history: the folders the app has opened, when, and how often.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const MAX_FOLDERS: usize = 25;
pub(crate) const MAX_EVENTS: usize = 64;

const DAY: u64 = 86_400;
const TREND_DAYS: u64 = 7;
const BAR_DAYS: usize = 14;

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct History {
    pub(crate) folders: Vec<FolderHistory>,
}

/// One folder's visits. `last_visit == 0` means the time came from a legacy settings file;
/// `events` are retained visit timestamps in Unix seconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FolderHistory {
    pub(crate) path: PathBuf,
    pub(crate) visits: u32,
    pub(crate) last_visit: u64,
    pub(crate) events: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trend {
    Rising,
    Steady,
    Cooling,
    NewThisWeek,
}

impl Trend {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Trend::Rising => "Rising",
            Trend::Steady => "Steady",
            Trend::Cooling => "Cooling",
            Trend::NewThisWeek => "New this week",
        }
    }

    pub(crate) fn arrow(self) -> &'static str {
        match self {
            Trend::Rising => "↑ ",
            Trend::Steady => "",
            Trend::Cooling => "↓ ",
            Trend::NewThisWeek => "",
        }
    }
}

impl History {
    pub(crate) fn record(&mut self, path: &Path, now_secs: u64) {
        if let Some(folder) = self.folders.iter_mut().find(|folder| folder.path == path) {
            folder.visits = folder.visits.saturating_add(1);
            folder.last_visit = now_secs;
            folder.events.push(now_secs);
            folder.events.sort_unstable();
            let excess = folder.events.len().saturating_sub(MAX_EVENTS);
            if excess > 0 {
                folder.events.drain(..excess);
            }
        } else {
            self.folders.push(FolderHistory {
                path: path.to_path_buf(),
                visits: 1,
                last_visit: now_secs,
                events: vec![now_secs],
            });
        }
        while self.folders.len() > MAX_FOLDERS {
            let oldest = self
                .folders
                .iter()
                .enumerate()
                .min_by(|(ia, a), (ib, b)| {
                    a.last_visit
                        .cmp(&b.last_visit)
                        .then(a.visits.cmp(&b.visits))
                        .then_with(|| ib.cmp(ia))
                })
                .map(|(index, _)| index);
            match oldest {
                Some(index) => {
                    self.folders.remove(index);
                }
                None => break,
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.folders.clear();
    }

    #[cfg(test)]
    pub(crate) fn get(&self, path: &Path) -> Option<&FolderHistory> {
        self.folders.iter().find(|folder| folder.path == path)
    }

    /// Most recently visited first; equal timestamps keep their original order.
    pub(crate) fn recent(&self) -> Vec<&FolderHistory> {
        let mut ordered: Vec<(usize, &FolderHistory)> = self.folders.iter().enumerate().collect();
        ordered
            .sort_by(|(ia, a), (ib, b)| b.last_visit.cmp(&a.last_visit).then_with(|| ia.cmp(ib)));
        ordered.into_iter().map(|(_, folder)| folder).collect()
    }

    /// Most visited first, then most recent, then path and original order.
    pub(crate) fn frequent(&self) -> Vec<&FolderHistory> {
        let mut ordered: Vec<(usize, &FolderHistory)> = self.folders.iter().enumerate().collect();
        ordered.sort_by(|(ia, a), (ib, b)| {
            b.visits
                .cmp(&a.visits)
                .then(b.last_visit.cmp(&a.last_visit))
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| ia.cmp(ib))
        });
        ordered.into_iter().map(|(_, folder)| folder).collect()
    }

    pub(crate) fn usual_subfolders(&self, folder: &Path, limit: usize) -> Vec<String> {
        let mut chips: Vec<(u32, u64, String)> = Vec::new();
        for entry in &self.folders {
            let Ok(relative) = entry.path.strip_prefix(folder) else {
                continue;
            };
            let parts: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .filter(|part| !part.is_empty())
                .collect();
            if parts.is_empty() {
                continue;
            }
            let chip = format!("{}/", parts.join("/"));
            if chips.iter().any(|(_, _, existing)| existing == &chip) {
                continue;
            }
            chips.push((entry.visits, entry.last_visit, chip));
        }
        chips.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        chips
            .into_iter()
            .take(limit)
            .map(|(_, _, chip)| chip)
            .collect()
    }

    pub(crate) fn from_legacy(recent: &[PathBuf], visits: &[(PathBuf, u32)]) -> History {
        let mut folders: Vec<FolderHistory> = Vec::new();
        for path in recent {
            if folders.len() >= MAX_FOLDERS {
                break;
            }
            if folders.iter().any(|folder| &folder.path == path) {
                continue;
            }
            let count = visits
                .iter()
                .find(|(visited, _)| visited == path)
                .map_or(1, |(_, count)| *count);
            folders.push(FolderHistory {
                path: path.clone(),
                visits: count,
                last_visit: 0,
                events: Vec::new(),
            });
        }
        for (path, count) in visits {
            if folders.len() >= MAX_FOLDERS {
                break;
            }
            if folders.iter().any(|folder| &folder.path == path) {
                continue;
            }
            folders.push(FolderHistory {
                path: path.clone(),
                visits: *count,
                last_visit: 0,
                events: Vec::new(),
            });
        }
        History { folders }
    }
}

impl FolderHistory {
    pub(crate) fn daily(&self, now_secs: u64) -> [u32; BAR_DAYS] {
        daily(self, now_secs)
    }

    pub(crate) fn trend(&self, now_secs: u64) -> Trend {
        trend(self, now_secs)
    }
}

/// Visit counts for the last 14 UTC days, oldest first, today last.
pub(crate) fn daily(folder: &FolderHistory, now_secs: u64) -> [u32; BAR_DAYS] {
    let mut buckets = [0u32; BAR_DAYS];
    let today = now_secs / DAY;
    for &event in &folder.events {
        let day = event / DAY;
        if day > today {
            continue;
        }
        let ago = today - day;
        if ago < BAR_DAYS as u64 {
            let index = BAR_DAYS - 1 - ago as usize;
            buckets[index] = buckets[index].saturating_add(1);
        }
    }
    buckets
}

/// Last 7 days against the 7 before, with no visits at all before as a new folder.
pub(crate) fn trend(folder: &FolderHistory, now_secs: u64) -> Trend {
    let recent_start = now_secs.saturating_sub(TREND_DAYS * DAY);
    let prior_start = now_secs.saturating_sub(2 * TREND_DAYS * DAY);
    let mut recent = 0u32;
    let mut prior = 0u32;
    for &event in &folder.events {
        if event > now_secs {
            continue;
        }
        if event > recent_start {
            recent = recent.saturating_add(1);
        } else if event > prior_start {
            prior = prior.saturating_add(1);
        }
    }
    if recent > prior {
        if prior == 0
            && folder
                .events
                .iter()
                .filter(|&&event| event <= now_secs)
                .all(|&event| event > recent_start)
        {
            Trend::NewThisWeek
        } else {
            Trend::Rising
        }
    } else if recent < prior {
        Trend::Cooling
    } else {
        Trend::Steady
    }
}

pub(crate) fn events_to_text(events: &[u64]) -> String {
    events
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn parse_events_text(text: &str) -> Option<Vec<u64>> {
    text.split_whitespace()
        .map(|token| token.parse::<u64>().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> PathBuf {
        PathBuf::from(format!("/home/a/{name}"))
    }

    fn folder(name: &str, visits: u32, last_visit: u64, events: &[u64]) -> FolderHistory {
        FolderHistory {
            path: path(name),
            visits,
            last_visit,
            events: events.to_vec(),
        }
    }

    #[test]
    fn recording_bumps_visits_and_retains_bounded_events() {
        let mut history = History::default();
        for second in 0..(MAX_EVENTS as u64 + 4) {
            history.record(&path("one"), second);
        }
        let entry = history.get(&path("one")).expect("recorded");
        assert_eq!(entry.visits, (MAX_EVENTS as u32) + 4);
        assert_eq!(entry.last_visit, MAX_EVENTS as u64 + 3);
        assert_eq!(entry.events.len(), MAX_EVENTS);
        assert_eq!(entry.events.first(), Some(&4));
        assert_eq!(entry.events.last(), Some(&(MAX_EVENTS as u64 + 3)));
    }

    #[test]
    fn history_keeps_only_the_most_recently_visited_folders() {
        let mut history = History::default();
        for index in 0..MAX_FOLDERS {
            history.record(&path(&format!("f{index:02}")), index as u64 + 1);
        }
        history.record(&path("new"), 100);
        assert_eq!(history.folders.len(), MAX_FOLDERS);
        assert!(history.get(&path("f00")).is_none());
        assert!(history.get(&path("new")).is_some());
    }

    #[test]
    fn legacy_ties_drop_the_last_entry_in_recent_order() {
        let mut history = History {
            folders: (0..MAX_FOLDERS)
                .map(|index| FolderHistory {
                    path: path(&format!("f{index:02}")),
                    visits: 1,
                    last_visit: 0,
                    events: Vec::new(),
                })
                .collect(),
        };
        history.record(&path("new"), 100);
        assert_eq!(history.folders.len(), MAX_FOLDERS);
        assert!(history.get(&path("f00")).is_some());
        assert!(history.get(&path("f24")).is_none());
        assert!(history.get(&path("new")).is_some());
    }

    #[test]
    fn recent_sorts_by_time_and_keeps_ties_in_original_order() {
        let history = History {
            folders: vec![
                folder("a", 1, 0, &[]),
                folder("b", 2, 10, &[]),
                folder("c", 3, 10, &[]),
                folder("d", 4, 5, &[]),
            ],
        };
        let names: Vec<String> = history
            .recent()
            .into_iter()
            .map(|entry| {
                entry
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["b", "c", "d", "a"]);
    }

    #[test]
    fn frequent_sorts_by_visits_then_recency_then_path() {
        let history = History {
            folders: vec![
                folder("b", 5, 10, &[]),
                folder("a", 5, 10, &[]),
                folder("c", 5, 20, &[]),
                folder("d", 9, 1, &[]),
            ],
        };
        let names: Vec<String> = history
            .frequent()
            .into_iter()
            .map(|entry| {
                entry
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["d", "c", "a", "b"]);
    }

    #[test]
    fn daily_buckets_are_oldest_first_utc_days() {
        let now = 20 * DAY + 500;
        let entry = folder(
            "a",
            4,
            now,
            &[now, now - DAY, now - 13 * DAY, now - 14 * DAY, now + DAY],
        );
        let bars = daily(&entry, now);
        assert_eq!(bars[13], 1);
        assert_eq!(bars[12], 1);
        assert_eq!(bars[0], 1);
        assert_eq!(bars.iter().sum::<u32>(), 3);
    }

    #[test]
    fn trend_compares_last_week_with_the_week_before() {
        let now = 30 * DAY;
        let rising = folder("r", 5, now, &[now - DAY, now - 2 * DAY, now - 8 * DAY]);
        assert_eq!(trend(&rising, now), Trend::Rising);

        let cooling = folder(
            "c",
            5,
            now,
            &[now - DAY, now - 8 * DAY, now - 9 * DAY, now - 10 * DAY],
        );
        assert_eq!(trend(&cooling, now), Trend::Cooling);

        let steady = folder("s", 2, now, &[now - DAY, now - 8 * DAY]);
        assert_eq!(trend(&steady, now), Trend::Steady);

        let new = folder("n", 2, now, &[now - DAY, now - 2 * DAY]);
        assert_eq!(trend(&new, now), Trend::NewThisWeek);

        let returning = folder("r", 2, now, &[now - 20 * DAY, now - DAY]);
        assert_eq!(trend(&returning, now), Trend::Rising);

        let legacy = folder("l", 3, 0, &[]);
        assert_eq!(trend(&legacy, now), Trend::Steady);
    }

    #[test]
    fn usual_subfolders_rank_descendants_and_use_relative_paths() {
        let root = PathBuf::from("/work");
        let history = History {
            folders: vec![
                FolderHistory {
                    path: PathBuf::from("/work/src/ui"),
                    visits: 4,
                    last_visit: 5,
                    events: Vec::new(),
                },
                FolderHistory {
                    path: PathBuf::from("/work/src"),
                    visits: 8,
                    last_visit: 1,
                    events: Vec::new(),
                },
                FolderHistory {
                    path: PathBuf::from("/work/docs"),
                    visits: 2,
                    last_visit: 9,
                    events: Vec::new(),
                },
                FolderHistory {
                    path: PathBuf::from("/work"),
                    visits: 20,
                    last_visit: 10,
                    events: Vec::new(),
                },
                FolderHistory {
                    path: PathBuf::from("/workshop/other"),
                    visits: 99,
                    last_visit: 12,
                    events: Vec::new(),
                },
            ],
        };
        assert_eq!(
            history.usual_subfolders(&root, 2),
            vec!["src/".to_owned(), "src/ui/".to_owned()]
        );
        assert_eq!(
            history.usual_subfolders(&root, 10),
            vec!["src/".to_owned(), "src/ui/".to_owned(), "docs/".to_owned()]
        );
        assert!(history.usual_subfolders(&root, 0).is_empty());
    }

    #[test]
    fn clearing_drops_every_folder() {
        let mut history = History::default();
        history.record(&path("a"), 1);
        history.clear();
        assert!(history.folders.is_empty());
        assert!(history.recent().is_empty());
        assert!(history.frequent().is_empty());
    }

    #[test]
    fn legacy_migration_keeps_recent_order_and_counts() {
        let a = path("a");
        let b = path("b");
        let c = path("c");
        let history = History::from_legacy(
            &[b.clone(), a.clone(), b.clone()],
            &[(a.clone(), 4), (c.clone(), 7)],
        );
        let paths: Vec<PathBuf> = history
            .folders
            .iter()
            .map(|folder| folder.path.clone())
            .collect();
        assert_eq!(paths, [b.clone(), a.clone(), c.clone()]);
        assert_eq!(history.folders[0].visits, 1);
        assert_eq!(history.folders[1].visits, 4);
        assert_eq!(history.folders[2].visits, 7);
        assert!(history.folders.iter().all(|folder| folder.last_visit == 0));
        assert!(
            history
                .folders
                .iter()
                .all(|folder| folder.events.is_empty())
        );
        let recent: Vec<PathBuf> = history
            .recent()
            .into_iter()
            .map(|folder| folder.path.clone())
            .collect();
        assert_eq!(recent, [b, a, c]);
    }

    #[test]
    fn event_text_round_trips_and_rejects_garbage() {
        let events = [0, 5, 1_700_000_000];
        let text = events_to_text(&events);
        assert_eq!(text, "0 5 1700000000");
        assert_eq!(parse_events_text(&text), Some(events.to_vec()));
        assert_eq!(parse_events_text(""), Some(Vec::new()));
        assert_eq!(parse_events_text("1 nope 2"), None);
        assert_eq!(parse_events_text("-1"), None);
    }
}
