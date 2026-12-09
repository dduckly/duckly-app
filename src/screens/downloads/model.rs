//! Presentation model of the Downloads screen. Pure: it reads the engine's downloads list
//! (torrents it fetched to play them) and answers inputs.

use duckly::human_bytes;
use duckly::model::DownloadInfo;

use crate::action::{Action, DownloadAction};

/// How a status line reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Moving or done.
    Good,
    /// Waiting or paused.
    Neutral,
    /// Failed.
    Bad,
}

/// One download, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRow {
    /// Engine id (the torrent's info hash).
    pub id: String,
    /// What was played, or the torrent name.
    pub title: String,
    /// The torrent name, when it differs from the title.
    pub file: Option<String>,
    /// `1.2 GiB of 4.0 GiB`, or the size once complete.
    pub size: String,
    /// Share on disk in thousandths.
    pub progress: u16,
    /// What is happening: `Downloading · 2.1 MiB/s · 34 peers`.
    pub status: String,
    /// How the status reads.
    pub tone: Tone,
    /// Kept after watching (not part of the cache).
    pub kept: bool,
    /// Shared with other peers now.
    pub seeding: bool,
    /// Can be shared: kept and complete.
    pub can_seed: bool,
    /// A player reads it right now.
    pub watching: bool,
    /// Stopped before the end: "Continue download" can finish it.
    pub can_resume: bool,
    /// Finished, with a name to find its file by: "Play" opens it.
    pub can_play: bool,
    /// The torrent's name: its file or folder in the download folder.
    name: Option<String>,
}

/// User input and answers on the Downloads screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// A fresh list from the engine.
    Loaded(Vec<DownloadInfo>),
    /// "Keep" / "Don't keep" of a row.
    ToggleKeep(usize),
    /// "Continue download" of a stopped row: keep it and finish it in the background.
    Resume(usize),
    /// "Play" of a finished row.
    Play(usize),
    /// "Share" / "Stop sharing" of a row.
    ToggleSeed(usize),
    /// "Delete" of a row: asks first.
    AskRemove(usize),
    /// "Keep it" in the question.
    CancelRemove,
    /// "Delete" in the question.
    ConfirmRemove,
    /// "Show in Finder".
    OpenFolder,
}

/// State of the Downloads screen.
#[derive(Debug, Default)]
pub struct DownloadsModel {
    loaded: bool,
    rows: Vec<DownloadRow>,
    /// `2 kept · 5.3 GiB on disk`.
    summary: String,
    /// The download whose deletion is asked about.
    removing: Option<String>,
}

impl DownloadsModel {
    /// The rows, newest list from the engine.
    pub fn rows(&self) -> &[DownloadRow] {
        &self.rows
    }

    /// True once the engine has answered.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// The download whose deletion is asked about.
    pub fn removing(&self) -> Option<&str> {
        self.removing.as_deref()
    }

    /// Kept files and the space everything takes: `2 kept · 5.3 GiB on disk`.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// Answers a user input or a fresh list.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::Loaded(list) => {
                self.loaded = true;
                self.rows = list.iter().map(row).collect();
                let kept = list.iter().filter(|item| item.kept).count();
                let disk = list
                    .iter()
                    .fold(0_u64, |sum, item| sum.saturating_add(item.downloaded));
                self.summary = format!("{kept} kept · {} on disk", human_bytes(disk));
                let gone = self
                    .removing
                    .as_ref()
                    .is_some_and(|id| !self.rows.iter().any(|row| &row.id == id));
                if gone {
                    self.removing = None;
                }
                Action::None
            }
            Msg::ToggleKeep(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Download(DownloadAction::Keep {
                    id: row.id.clone(),
                    keep: !row.kept,
                })
            }),
            // The engine finishes a download in the background when it is kept (engine
            // decision 040); a cached one would be deleted again, so continuing keeps it.
            Msg::Resume(index) => match self.rows.get(index) {
                Some(row) if row.can_resume => Action::Download(DownloadAction::Keep {
                    id: row.id.clone(),
                    keep: true,
                }),
                _ => Action::None,
            },
            Msg::Play(index) => match self.rows.get(index) {
                Some(row) if row.can_play => row.name.clone().map_or(Action::None, |name| {
                    Action::Download(DownloadAction::Play(name))
                }),
                _ => Action::None,
            },
            Msg::ToggleSeed(index) => match self.rows.get(index) {
                Some(row) if row.can_seed => Action::Download(DownloadAction::Seed {
                    id: row.id.clone(),
                    on: !row.seeding,
                }),
                _ => Action::None,
            },
            Msg::AskRemove(index) => {
                self.removing = self.rows.get(index).map(|row| row.id.clone());
                Action::None
            }
            Msg::CancelRemove => {
                self.removing = None;
                Action::None
            }
            Msg::ConfirmRemove => self.removing.take().map_or(Action::None, |id| {
                Action::Download(DownloadAction::Remove(id))
            }),
            Msg::OpenFolder => Action::Download(DownloadAction::OpenFolder),
        }
    }
}

fn row(item: &DownloadInfo) -> DownloadRow {
    let name = item
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let title = item
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .or(name)
        .unwrap_or(item.id.as_str())
        .to_owned();
    let file = name.filter(|name| *name != title).map(str::to_owned);
    let size = if item.complete || item.downloaded >= item.size {
        human_bytes(item.size)
    } else {
        format!(
            "{} of {}",
            human_bytes(item.downloaded),
            human_bytes(item.size)
        )
    };
    let (status, tone) = status(item);
    DownloadRow {
        id: item.id.clone(),
        title,
        file,
        size,
        progress: permille(item.downloaded, item.size),
        status,
        tone,
        kept: item.kept,
        seeding: item.seeding,
        can_seed: item.kept && item.complete,
        watching: item.watching,
        can_play: item.complete && name.is_some(),
        name: name.map(str::to_owned),
        can_resume: !item.complete
            && !moving(item)
            && (item.paused || item.activity.error.is_some()),
    }
}

/// Thousandths of `size` that `done` covers; a size of zero counts as done.
fn permille(done: u64, size: u64) -> u16 {
    if size == 0 {
        return 1000;
    }
    let share = done.min(size).saturating_mul(1000) / size;
    u16::try_from(share).unwrap_or(1000)
}

fn peers(item: &DownloadInfo) -> String {
    let activity = &item.activity;
    match activity.peers {
        1 => "1 peer".to_owned(),
        n => format!("{n} peers"),
    }
}

/// Bytes are moving right now, whatever the paused flag says.
fn moving(item: &DownloadInfo) -> bool {
    item.activity.down_rate > 0 || item.activity.up_rate > 0
}

fn status(item: &DownloadInfo) -> (String, Tone) {
    let activity = &item.activity;
    if let Some(error) = &activity.error {
        return (format!("Stopped: {error}"), Tone::Bad);
    }
    if activity.starting {
        return ("Checking the files…".to_owned(), Tone::Neutral);
    }
    // Trust the live speeds over the flag: a download that moves bytes is not paused.
    if item.paused && !moving(item) {
        let text = if item.complete {
            "Done · paused"
        } else {
            "Paused"
        };
        return (text.to_owned(), Tone::Neutral);
    }
    if !item.complete {
        let verb = if item.watching {
            "Streaming"
        } else {
            "Downloading"
        };
        let text = format!(
            "{verb} · {}/s · {}",
            human_bytes(activity.down_rate),
            peers(item)
        );
        return (text, Tone::Good);
    }
    if item.seeding {
        let text = format!(
            "Sharing · {}/s up · {}",
            human_bytes(activity.up_rate),
            peers(item)
        );
        return (text, Tone::Good);
    }
    if item.watching {
        return ("Done · playing".to_owned(), Tone::Good);
    }
    ("Done".to_owned(), Tone::Good)
}

#[cfg(test)]
mod tests {
    use duckly::model::DownloadActivity;

    use super::*;

    fn item(id: &str, downloaded: u64, complete: bool) -> DownloadInfo {
        DownloadInfo {
            id: id.to_owned(),
            title: Some("Film".to_owned()),
            name: Some("Film.2020.1080p.mkv".to_owned()),
            size: 1000,
            downloaded,
            uploaded: 0,
            complete,
            kept: false,
            seeding: false,
            paused: false,
            watching: false,
            activity: DownloadActivity {
                peers: 3,
                down_rate: 2048,
                ..DownloadActivity::default()
            },
        }
    }

    fn loaded(list: Vec<DownloadInfo>) -> DownloadsModel {
        let mut model = DownloadsModel::default();
        model.update(Msg::Loaded(list));
        model
    }

    #[test]
    fn a_running_download_says_how_fast_and_how_far() {
        let model = loaded(vec![item("a", 250, false)]);
        let row = &model.rows()[0];
        assert_eq!(row.title, "Film");
        assert_eq!(row.file.as_deref(), Some("Film.2020.1080p.mkv"));
        assert_eq!(row.progress, 250);
        assert_eq!(row.size, "250 B of 1000 B");
        assert_eq!(row.status, "Downloading · 2.0 KiB/s · 3 peers");
        assert_eq!(row.tone, Tone::Good);
        assert!(!row.can_seed);
    }

    #[test]
    fn failures_and_a_missing_title_read_right() {
        let mut broken = item("b", 0, false);
        broken.title = None;
        broken.activity.error = Some("no peers".to_owned());
        let model = loaded(vec![broken]);
        let row = &model.rows()[0];
        assert_eq!(row.title, "Film.2020.1080p.mkv");
        assert_eq!(row.file, None);
        assert_eq!(row.status, "Stopped: no peers");
        assert_eq!(row.tone, Tone::Bad);
    }

    #[test]
    fn keep_and_share_send_the_opposite_state() {
        let mut kept = item("a", 1000, true);
        kept.kept = true;
        let mut model = loaded(vec![kept, item("b", 10, false)]);
        assert_eq!(
            model.update(Msg::ToggleKeep(0)),
            Action::Download(DownloadAction::Keep {
                id: "a".to_owned(),
                keep: false,
            })
        );
        assert_eq!(
            model.update(Msg::ToggleSeed(0)),
            Action::Download(DownloadAction::Seed {
                id: "a".to_owned(),
                on: true,
            })
        );
        // Only kept, complete downloads can be shared.
        assert_eq!(model.update(Msg::ToggleSeed(1)), Action::None);
        assert_eq!(model.update(Msg::ToggleKeep(9)), Action::None);
    }

    #[test]
    fn a_stopped_download_can_continue_and_a_moving_one_is_not_paused() {
        let mut stopped = item("a", 400, false);
        stopped.paused = true;
        stopped.activity.down_rate = 0;
        let mut moving = item("b", 400, false);
        moving.paused = true;
        let mut model = loaded(vec![stopped, moving]);
        assert_eq!(model.rows()[0].status, "Paused");
        assert!(model.rows()[0].can_resume);
        assert_eq!(model.rows()[1].status, "Downloading · 2.0 KiB/s · 3 peers");
        assert!(!model.rows()[1].can_resume);
        assert_eq!(
            model.update(Msg::Resume(0)),
            Action::Download(DownloadAction::Keep {
                id: "a".to_owned(),
                keep: true,
            })
        );
        assert_eq!(model.update(Msg::Resume(1)), Action::None);
    }

    #[test]
    fn a_finished_download_plays_by_its_name() {
        let mut model = loaded(vec![item("a", 1000, true), item("b", 10, false)]);
        assert_eq!(
            model.update(Msg::Play(0)),
            Action::Download(DownloadAction::Play("Film.2020.1080p.mkv".to_owned()))
        );
        assert!(!model.rows()[1].can_play);
        assert_eq!(model.update(Msg::Play(1)), Action::None);
    }

    #[test]
    fn delete_asks_first_and_forgets_a_download_that_is_gone() {
        let mut model = loaded(vec![item("a", 10, false)]);
        assert_eq!(model.update(Msg::AskRemove(0)), Action::None);
        assert_eq!(model.removing(), Some("a"));
        assert_eq!(model.update(Msg::CancelRemove), Action::None);
        assert_eq!(model.update(Msg::ConfirmRemove), Action::None);
        model.update(Msg::AskRemove(0));
        assert_eq!(
            model.update(Msg::ConfirmRemove),
            Action::Download(DownloadAction::Remove("a".to_owned()))
        );
        model.update(Msg::AskRemove(0));
        model.update(Msg::Loaded(Vec::new()));
        assert_eq!(model.removing(), None);
    }

    #[test]
    fn the_summary_counts_kept_files_and_space() {
        let mut kept = item("a", 1000, true);
        kept.kept = true;
        let list = vec![kept, item("b", 24, false)];
        let model = loaded(list);
        assert_eq!(model.summary(), "1 kept · 1.0 KiB on disk");
        assert_eq!(permille(5, 0), 1000);
    }
}
