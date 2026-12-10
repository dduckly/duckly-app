//! Presentation model of the Downloads screen. Pure: it reads the engine's downloads list
//! (torrents it fetched to play them) and answers inputs.

use duckly::human_bytes;
use duckly::model::{ContentType, DownloadInfo, MediaRef, Url, VideoRef};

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
    /// A player reads it right now.
    pub watching: bool,
    /// Stopped: the button says "Continue"; otherwise it says "Pause".
    pub paused: bool,
    /// The video it was played as (engine decision 049), for subtitles in the player.
    pub video: Option<VideoRef>,
}

/// User input and answers on the Downloads screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// A fresh list from the engine.
    Loaded(Vec<DownloadInfo>),
    /// "Keep" / "Don't keep" of a row.
    ToggleKeep(usize),
    /// "Pause" / "Continue" of a row.
    TogglePause(usize),
    /// "Pause all" at the top.
    PauseAll,
    /// "Continue all" at the top.
    ResumeAll,
    /// "Play" of a row.
    Play(usize),
    /// "Delete" of a row: asks first, in a toast.
    AskRemove(usize),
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

    /// Kept files and the space everything takes: `2 kept · 5.3 GiB on disk`.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    /// Some download is running: "Pause all" has something to do.
    pub fn any_running(&self) -> bool {
        self.rows.iter().any(|row| !row.paused)
    }

    /// Some download is paused: "Continue all" has something to do.
    pub fn any_paused(&self) -> bool {
        self.rows.iter().any(|row| row.paused)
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
                Action::None
            }
            Msg::ToggleKeep(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Download(DownloadAction::Keep {
                    id: row.id.clone(),
                    keep: !row.kept,
                })
            }),
            // Pausing and continuing leave the keep choice alone (engine decision 049).
            Msg::TogglePause(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Download(DownloadAction::Pause {
                    id: row.id.clone(),
                    paused: !row.paused,
                })
            }),
            Msg::PauseAll => Action::Download(DownloadAction::PauseAll),
            Msg::ResumeAll => Action::Download(DownloadAction::ResumeAll),
            Msg::Play(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Download(DownloadAction::Play {
                    id: row.id.clone(),
                    video: row.video.clone(),
                })
            }),
            Msg::AskRemove(index) => {
                self.rows
                    .get(index)
                    .map_or(Action::None, |row| Action::Confirm {
                        text: format!("Delete the files of {}?", row.title),
                        yes: "Delete".to_owned(),
                        danger: true,
                        then: Box::new(Action::Download(DownloadAction::Remove(row.id.clone()))),
                    })
            }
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
        watching: item.watching,
        paused: item.paused && !moving(item),
        video: item.video.clone(),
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

/// The poster of the title a download was played as, from titles the app already knows
/// (Continue watching and the Library): the one whose id is the video's, or the series
/// whose id the episode's starts with (`tt1` for `tt1:2:5`). The engine does not keep a
/// poster with a download.
pub fn poster_for(video: Option<&VideoRef>, known: &[(MediaRef, Url)]) -> Option<Url> {
    let video = video?;
    known
        .iter()
        .find(|(media, _)| {
            media.content_type == video.content_type
                && (media.id == video.id
                    || video
                        .id
                        .strip_prefix(media.id.as_str())
                        .is_some_and(|rest| rest.starts_with(':')))
        })
        .map(|(_, poster)| poster.clone())
}

/// The titles a download's video may belong to, most likely first, to ask the addons
/// for a poster when the app knows none: a movie is its own title; an episode's title
/// is its id without the season and episode (`tt1` for `tt1:2:5`), or without only the
/// episode for addons that number episodes alone (`kitsu:7` for `kitsu:7:12`).
pub fn media_candidates(video: &VideoRef) -> Vec<MediaRef> {
    if video.content_type == ContentType::movie() {
        return vec![MediaRef::new(video.content_type.clone(), video.id.clone())];
    }
    let mut candidates: Vec<MediaRef> = Vec::new();
    let mut id = video.id.as_str();
    for _ in 0..2 {
        let Some((rest, last)) = id.rsplit_once(':') else {
            break;
        };
        if rest.is_empty() || last.is_empty() || !last.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        id = rest;
        candidates.push(MediaRef::new(video.content_type.clone(), rest));
    }
    // Two numbers off first: that is the usual `id:season:episode`.
    candidates.reverse();
    candidates
}

#[cfg(test)]
mod tests {
    use duckly::model::{ContentType, DownloadActivity};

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
            video: None,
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
        assert!(!row.paused);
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
    fn keep_and_pause_send_the_opposite_state() {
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
            model.update(Msg::TogglePause(1)),
            Action::Download(DownloadAction::Pause {
                id: "b".to_owned(),
                paused: true,
            })
        );
        assert_eq!(model.update(Msg::ToggleKeep(9)), Action::None);
        assert_eq!(model.update(Msg::TogglePause(9)), Action::None);
    }

    #[test]
    fn a_paused_download_continues_and_a_moving_one_is_not_paused() {
        let mut stopped = item("a", 400, false);
        stopped.paused = true;
        stopped.activity.down_rate = 0;
        let mut moving = item("b", 400, false);
        moving.paused = true;
        let mut model = loaded(vec![stopped, moving]);
        assert_eq!(model.rows()[0].status, "Paused");
        assert!(model.rows()[0].paused);
        assert_eq!(model.rows()[1].status, "Downloading · 2.0 KiB/s · 3 peers");
        assert!(!model.rows()[1].paused);
        assert!(model.any_paused() && model.any_running());
        assert_eq!(
            model.update(Msg::TogglePause(0)),
            Action::Download(DownloadAction::Pause {
                id: "a".to_owned(),
                paused: false,
            })
        );
        assert_eq!(
            model.update(Msg::ResumeAll),
            Action::Download(DownloadAction::ResumeAll)
        );
    }

    #[test]
    fn any_download_plays_by_its_id() {
        let mut model = loaded(vec![item("a", 1000, true), item("b", 10, false)]);
        assert_eq!(
            model.update(Msg::Play(1)),
            Action::Download(DownloadAction::Play {
                id: "b".to_owned(),
                video: None,
            })
        );
        assert_eq!(model.update(Msg::Play(5)), Action::None);
    }

    #[test]
    fn delete_asks_first() {
        let mut model = loaded(vec![item("a", 10, false)]);
        let Action::Confirm {
            yes, danger, then, ..
        } = model.update(Msg::AskRemove(0))
        else {
            panic!("Delete should ask first");
        };
        assert_eq!((yes.as_str(), danger), ("Delete", true));
        assert_eq!(
            *then,
            Action::Download(DownloadAction::Remove("a".to_owned()))
        );
        assert_eq!(model.update(Msg::AskRemove(7)), Action::None);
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

    #[test]
    fn a_download_finds_the_poster_of_its_title() {
        let poster = |name: &str| Url::parse(&format!("https://img.test/{name}.jpg")).unwrap();
        let known = vec![
            (MediaRef::new(ContentType::movie(), "tt9"), poster("movie")),
            (MediaRef::new(ContentType::series(), "tt1"), poster("show")),
        ];
        let episode = VideoRef::new(ContentType::series(), "tt1:2:5");
        assert_eq!(poster_for(Some(&episode), &known), Some(poster("show")));
        let movie = VideoRef::new(ContentType::movie(), "tt9");
        assert_eq!(poster_for(Some(&movie), &known), Some(poster("movie")));
        // `tt10` only starts with `tt1`; it is another title.
        let other = VideoRef::new(ContentType::series(), "tt10:1:1");
        assert_eq!(poster_for(Some(&other), &known), None);
        assert_eq!(poster_for(None, &known), None);
    }

    #[test]
    fn a_download_names_the_titles_to_ask_for_its_poster() {
        let ids = |video: VideoRef| -> Vec<String> {
            media_candidates(&video)
                .into_iter()
                .map(|media| media.id)
                .collect()
        };
        assert_eq!(
            ids(VideoRef::new(ContentType::series(), "tt1:2:5")),
            vec!["tt1", "tt1:2"]
        );
        assert_eq!(
            ids(VideoRef::new(ContentType::series(), "kitsu:7:12")),
            vec!["kitsu", "kitsu:7"]
        );
        assert_eq!(ids(VideoRef::new(ContentType::movie(), "tt9")), vec!["tt9"]);
        assert!(ids(VideoRef::new(ContentType::series(), "tt1")).is_empty());
    }
}
