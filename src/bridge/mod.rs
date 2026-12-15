//! The only module that touches the engine, tokio, processes, the file system or libmpv
//! (the built-in player, `video.rs`).
//!
//! GPUI and tokio are two executors. The engine lives on a tokio runtime owned here; the
//! UI only ever sees [`ViewFeed`]s, which can be awaited from a GPUI task.

pub mod mpv;
pub mod player;
pub mod video;

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub use duckly::DownloadsFeed;
use duckly::model::{MediaRef, ProviderId, QueryId, StreamId, SubtitleHints, Url, VideoRef};
use duckly::protocol::{Command, Event, InstallPreview, PlayHandle, View};
use duckly::{Engine, EngineHandle, Options, Playback, StartError, Subscription};
use tokio::runtime::Runtime;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{mpsc, oneshot, watch};

use crate::action::PickedSubtitle;
use crate::settings::AppSettings;

/// The app's own settings file, next to the engine's data.
const SETTINGS_FILE: &str = "app-settings.conf";

/// A gibibyte, as the engine counts its cache.
const GIB: u64 = 1024 * 1024 * 1024;

/// How long closing the app waits for the engine to stop. Stopping librqbit, so it
/// writes which pieces it has, takes about a second (engine decision 052).
const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);

/// The engine could not be started.
#[derive(Debug)]
pub enum BridgeError {
    /// The tokio runtime could not be built.
    Runtime(std::io::Error),
    /// The engine refused to start.
    Start(StartError),
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Runtime(error) => write!(f, "could not start the background runtime: {error}"),
            Self::Start(error) => write!(f, "could not start the engine: {error}"),
        }
    }
}

impl std::error::Error for BridgeError {}

/// The platform folder for `data.db`, e.g. `~/Library/Application Support/Duckly` on macOS.
/// `None` when the platform has no home folder; the engine then keeps everything in memory.
pub fn data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Duckly").map(|dirs| dirs.data_dir().to_path_buf())
}

/// A running engine and the runtime it runs on.
pub struct Bridge {
    runtime: Runtime,
    engine: Option<Engine>,
    handle: EngineHandle,
    /// Where `data.db` lives; `None` keeps everything in memory.
    data_dir: Option<PathBuf>,
}

impl Bridge {
    /// Builds the runtime and starts the engine on it. `None` keeps data in memory.
    pub fn start(data_dir: Option<PathBuf>) -> Result<Self, BridgeError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("duckly-engine")
            .enable_all()
            .build()
            .map_err(BridgeError::Runtime)?;
        // The downloads' cache follows the app's settings (read before the engine
        // starts, as it takes them only then).
        let settings = data_dir
            .as_ref()
            .and_then(|dir| std::fs::read_to_string(dir.join(SETTINGS_FILE)).ok())
            .map(|text| AppSettings::from_text(&text))
            .unwrap_or_default();
        let mut options = Options {
            data_dir: data_dir.clone(),
            ..Options::default()
        };
        options.torrent.cache.delete_watched = settings.delete_watched;
        options.torrent.cache.cache_cap = u64::from(settings.cache_gb) * GIB;
        let engine = runtime
            .block_on(duckly::start(options))
            .map_err(BridgeError::Start)?;
        let handle = engine.handle();
        Ok(Self {
            runtime,
            engine: Some(engine),
            handle,
            data_dir,
        })
    }

    /// Installed addons and their health.
    pub fn addons(&self) -> ViewFeed {
        self.watch(|handle| handle.addons())
    }

    /// One shelf per feed catalog.
    pub fn home(&self) -> ViewFeed {
        self.watch(|handle| handle.home())
    }

    /// Search every addon that can search.
    pub fn search(&self, text: String) -> ViewFeed {
        self.watch(move |handle| handle.search(&text))
    }

    /// Ranked streams of one video.
    pub fn streams(&self, video: VideoRef) -> ViewFeed {
        self.watch(move |handle| handle.streams(video))
    }

    /// Titles saved in the library, most recently added first (engine decision 047).
    /// Changed with `Command::LibraryAdd` and `LibraryRemove`.
    pub fn library(&self) -> ViewFeed {
        self.watch(|handle| handle.library())
    }

    /// The user's preferences the engine acts on (engine decision 045). Changed with
    /// `Command::SetPreferences`.
    pub fn preferences(&self) -> ViewFeed {
        self.watch(|handle| handle.preferences())
    }

    /// Started, unfinished videos, most recent first (engine decision 043).
    pub fn continue_watching(&self) -> ViewFeed {
        self.watch(|handle| handle.continue_watching())
    }

    /// Follows mpv over its control socket and reports progress to the engine until mpv
    /// quits (decision 008). Runs on the engine's runtime; nothing to wait for.
    pub fn follow_player(&self, socket: PathBuf) {
        let handle = self.handle.clone();
        self.runtime.spawn(mpv::follow(socket, handle));
    }

    /// Plays a prepared stream in the built-in player (decision 012) and reports its
    /// progress to the engine. `audio_langs` and `subtitle_langs` are the user's
    /// preferences, best first; `names` name the addons subtitles come from; `picked` is
    /// the subtitle chosen in the streams panel, shown from the start.
    pub fn open_video(
        &self,
        handle: &PlayHandle,
        settings: &AppSettings,
        audio_langs: Vec<String>,
        subtitle_langs: Vec<String>,
        names: &BTreeMap<ProviderId, String>,
        picked: Option<PickedSubtitle>,
    ) -> Result<(video::VideoSession, video::VideoFeed), String> {
        let langs = video::Langs {
            audio: audio_langs,
            subtitles: subtitle_langs,
        };
        video::open(
            self.runtime.handle(),
            self.handle.clone(),
            handle,
            settings,
            langs,
            names,
            picked,
        )
    }

    /// Subtitles the installed addons have for one video, best first. The engine only
    /// asks them while this feed lives; a playback hands over only what is known already.
    pub fn subtitles(&self, video: VideoRef) -> ViewFeed {
        self.watch(move |handle| handle.subtitles(video, SubtitleHints::default()))
    }

    /// One catalog of one addon, live, a page at a time (`LoadMore` asks for the next).
    pub fn shelf(
        &self,
        provider: ProviderId,
        content_type: duckly::model::ContentType,
        catalog_id: String,
        extras: duckly::model::Extras,
    ) -> ViewFeed {
        self.watch(move |handle| handle.shelf(provider, content_type, &catalog_id, extras))
    }

    /// What of a title was watched or started, live (engine decision 054).
    pub fn progress(&self, media: MediaRef) -> ViewFeed {
        self.watch(move |handle| handle.progress(media))
    }

    /// Details of one title, live.
    pub fn meta(&self, media: MediaRef) -> ViewFeed {
        self.watch(move |handle| handle.meta(media))
    }

    /// One-off engine events (notices, addon warnings, …), in order.
    pub fn events(&self) -> EventFeed {
        let mut events = self.handle.events();
        let (tx, rx) = mpsc::unbounded_channel();
        self.runtime.spawn(async move {
            loop {
                tokio::select! {
                    () = tx.closed() => return,
                    event = events.recv() => match event {
                        Ok(event) => {
                            if tx.send(event).is_err() {
                                return;
                            }
                        }
                        // Some events were missed while the UI was busy; keep going.
                        Err(RecvError::Lagged(missed)) => {
                            tracing::warn!(missed, "engine events were dropped");
                        }
                        Err(RecvError::Closed) => return,
                    },
                }
            }
        });
        EventFeed { rx }
    }

    /// Fetches a manifest and returns what would be installed. Installs nothing.
    pub fn install(
        &self,
        url: String,
        local: bool,
    ) -> impl Future<Output = Result<InstallPreview, String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            let preview = if local {
                handle.install_local_addon(&url).await
            } else {
                handle.install_addon(&url).await
            };
            preview.map_err(|error| error.message)
        })
    }

    /// Installs what a preview showed.
    pub fn confirm(
        &self,
        preview: InstallPreview,
    ) -> impl Future<Output = Result<(), String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .confirm_install(&preview)
                .await
                .map(|_id| ())
                .map_err(|error| error.message)
        })
    }

    /// The bytes of a poster or other image, through the engine's transport and rules
    /// (https, no private addresses, size and time limits, decision 032 in the engine).
    pub fn image(&self, url: Url) -> impl Future<Output = Result<Vec<u8>, String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .fetch_image(&url)
                .await
                .map(|bytes| bytes.to_vec())
                .map_err(|error| error.message)
        })
    }

    /// Prepares a stream of a live streams query for the player.
    pub fn prepare(
        &self,
        stream: StreamId,
        video: VideoRef,
    ) -> impl Future<Output = Result<Playback, String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .prepare_playback(stream, video)
                .await
                .map_err(|error| error.message)
        })
    }

    /// Downloaded files (torrents): the list at once, then each time it changes (engine
    /// decision 052). Dropping the feed stops it.
    pub fn downloads(&self) -> DownloadsFeed {
        // The engine starts its watcher on the current tokio runtime.
        let _context = self.runtime.enter();
        self.handle.watch_downloads()
    }

    /// The folder torrents are downloaded to, as the engine reports it (engine decision
    /// 046); `None` without torrent support. It exists once something was downloaded.
    pub fn downloads_dir(&self) -> Option<PathBuf> {
        self.handle.download_folder()
    }

    /// The app's own settings file, next to the engine's `data.db` (preferences decision,
    /// engine decision 045). `None` when data stays in memory.
    fn settings_file(&self) -> Option<PathBuf> {
        self.data_dir
            .as_ref()
            .map(|dir| dir.join(SETTINGS_FILE))
    }

    /// The app's settings; the defaults when there is no file or it cannot be read.
    pub fn load_settings(&self) -> AppSettings {
        let Some(file) = self.settings_file() else {
            return AppSettings::default();
        };
        match std::fs::read_to_string(&file) {
            Ok(text) => AppSettings::from_text(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => AppSettings::default(),
            Err(error) => {
                tracing::warn!(%error, "app settings could not be read; using the defaults");
                AppSettings::default()
            }
        }
    }

    /// Writes the app's settings: to a temporary file first, then renamed over the old
    /// one, so a crash never leaves half a file. In memory only without a data folder.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let Some(file) = self.settings_file() else {
            return Ok(());
        };
        let partial = file.with_extension("conf.partial");
        std::fs::write(&partial, settings.to_text())
            .and_then(|()| std::fs::rename(&partial, &file))
            .map_err(|error| format!("could not save the settings: {error}"))
    }

    /// Keeps a download after watching, or gives it back to the cache.
    pub fn set_keep(
        &self,
        id: String,
        keep: bool,
    ) -> impl Future<Output = Result<(), String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .set_keep(&id, keep)
                .await
                .map_err(|error| error.message)
        })
    }

    /// Stops or lets go on one download; the keep choice stays (engine decision 049).
    pub fn set_paused(
        &self,
        id: String,
        paused: bool,
    ) -> impl Future<Output = Result<(), String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            let once = handle.set_paused(&id, paused).await;
            if !paused
                && once
                    .as_ref()
                    .is_err_and(|error| still_starting(&error.message))
            {
                tokio::time::sleep(RESUME_RETRY).await;
                return handle
                    .set_paused(&id, paused)
                    .await
                    .or_else(|error| live_is_fine(error.message));
            }
            once.map_err(|error| error.message)
        })
    }

    /// Stops every download, or lets every one go on.
    pub fn set_all_paused(
        &self,
        paused: bool,
    ) -> impl Future<Output = Result<(), String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            if paused {
                return handle.pause_all().await.map_err(|error| error.message);
            }
            match handle.resume_all().await {
                Err(error) if still_starting(&error.message) => {
                    tokio::time::sleep(RESUME_RETRY).await;
                    handle
                        .resume_all()
                        .await
                        .or_else(|error| live_is_fine(error.message))
                }
                done => done.map_err(|error| error.message),
            }
        })
    }

    /// Prepares a download for the player through the gateway, finished or not; progress
    /// counts for Continue watching (engine decision 049).
    pub fn play_download(
        &self,
        id: String,
    ) -> impl Future<Output = Result<Playback, String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .play_download(&id)
                .await
                .map_err(|error| error.message)
        })
    }

    /// Deletes a download and its files now.
    pub fn remove_download(
        &self,
        id: String,
    ) -> impl Future<Output = Result<(), String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .remove_download(&id)
                .await
                .map_err(|error| error.message)
        })
    }

    /// Sends a command to the engine.
    pub fn dispatch(&self, command: Command) -> impl Future<Output = Result<(), String>> + 'static {
        let handle = self.handle.clone();
        self.run(async move {
            handle
                .dispatch(command)
                .await
                .map_err(|error| error.to_string())
        })
    }

    /// Runs an engine future on the tokio runtime and gives back a future that any
    /// executor can await (spec section 3.2: no engine future is polled by GPUI).
    fn run<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, String>> + Send + 'static,
    ) -> impl Future<Output = Result<T, String>> + 'static {
        let task = self.runtime.spawn(work);
        async move {
            task.await
                .unwrap_or_else(|error| Err(format!("the engine task failed: {error}")))
        }
    }

    fn watch(&self, subscribe: impl FnOnce(&EngineHandle) -> Subscription) -> ViewFeed {
        let _context = self.runtime.enter();
        let subscription = subscribe(&self.handle);
        let id = subscription.id();
        let (tx, rx) = watch::channel(None);
        let (explain_tx, explain_rx) = mpsc::unbounded_channel();
        self.runtime
            .spawn(forward(subscription, tx, self.handle.clone(), explain_rx));
        ViewFeed {
            id,
            rx,
            explainer: Explainer { tx: explain_tx },
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        if let Some(engine) = self.engine.take() {
            self.runtime.block_on(async {
                if tokio::time::timeout(SHUTDOWN_WAIT, engine.shutdown())
                    .await
                    .is_err()
                {
                    tracing::warn!("the engine did not stop in time");
                }
            });
        }
    }
}

/// Copies every view of `subscription` into `tx` until the engine stops or nobody listens
/// any more. Returning drops the subscription, which cancels the query in the engine.
async fn forward(
    mut subscription: Subscription,
    tx: watch::Sender<Option<Arc<View>>>,
    handle: EngineHandle,
    mut explain: mpsc::UnboundedReceiver<oneshot::Sender<String>>,
) {
    if let Some(view) = subscription.current()
        && tx.send(Some(view)).is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            () = tx.closed() => return,
            Some(reply) = explain.recv() => {
                let _ = reply.send(handle.explain(&subscription));
            }
            changed = subscription.changed() => match changed {
                Some(view) => {
                    if tx.send(Some(view)).is_err() {
                        return;
                    }
                }
                None => return,
            },
        }
    }
}

/// Asks the engine to explain one live query: who answered, who failed and why.
#[derive(Clone)]
pub struct Explainer {
    tx: mpsc::UnboundedSender<oneshot::Sender<String>>,
}

impl Explainer {
    /// The explanation text. The query must still be live.
    pub fn explain(&self) -> impl Future<Output = String> + 'static {
        let (reply, answer) = oneshot::channel();
        let sent = self.tx.send(reply).is_ok();
        async move {
            if !sent {
                return "This list is closed.".to_owned();
            }
            answer
                .await
                .unwrap_or_else(|_| "This list is closed.".to_owned())
        }
    }
}

/// Engine events for the UI. Dropping it stops the forwarder.
pub struct EventFeed {
    rx: mpsc::UnboundedReceiver<Event>,
}

impl EventFeed {
    /// Waits for the next event. `None` once the engine has stopped.
    pub async fn next(&mut self) -> Option<Event> {
        self.rx.recv().await
    }
}

/// The latest views of one live query, for the UI. Only the newest snapshot is kept, so a
/// busy UI never works through a backlog. Dropping it cancels the query (RAII).
pub struct ViewFeed {
    id: QueryId,
    rx: watch::Receiver<Option<Arc<View>>>,
    explainer: Explainer,
}

impl ViewFeed {
    /// Asks "why these results?" about this query, also after the feed moved into a task.
    pub fn explainer(&self) -> Explainer {
        self.explainer.clone()
    }

    /// The engine query behind this feed, for commands such as `LoadMore`.
    pub fn query(&self) -> QueryId {
        self.id
    }

    /// Waits for the next view. `None` once the engine has stopped.
    pub async fn next(&mut self) -> Option<Arc<View>> {
        loop {
            self.rx.changed().await.ok()?;
            if let Some(view) = self.rx.borrow_and_update().clone() {
                return Some(view);
            }
        }
    }
}

/// How long to wait before asking a download to go on a second time.
const RESUME_RETRY: Duration = Duration::from_millis(800);

/// Right after start the engine is still bringing kept torrents back; for a moment
/// librqbit refuses to let one go on, saying it is "already live", while the engine
/// still reports it paused. The same request a little later works.
fn still_starting(message: &str) -> bool {
    message.contains("already live")
}

/// The second answer: "already live" now means it is going, which is what was asked.
fn live_is_fine(message: String) -> Result<(), String> {
    if still_starting(&message) {
        Ok(())
    } else {
        Err(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waits for `work` on the bridge's runtime. The timeout is created inside the
    /// runtime: tokio timers need a running reactor the moment they are built.
    fn wait<T>(bridge: &Bridge, seconds: u64, work: impl Future<Output = T>) -> T {
        bridge
            .runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(seconds), work).await })
            .expect("an answer in time")
    }

    #[test]
    fn an_empty_engine_reports_no_addons() {
        let bridge = Bridge::start(None).expect("the engine starts in memory");
        let mut feed = bridge.addons();
        let view = wait(&bridge, 5, feed.next()).expect("the engine is running");
        assert!(matches!(&*view, View::Addons(addons) if addons.providers.is_empty()));
    }

    #[test]
    fn an_invalid_url_gives_an_error_not_a_preview() {
        let bridge = Bridge::start(None).expect("the engine starts in memory");
        let answer = wait(&bridge, 10, bridge.install("not a url".to_owned(), false));
        assert!(answer.is_err(), "{answer:?}");
    }

    #[test]
    fn an_empty_engine_has_an_empty_home() {
        let bridge = Bridge::start(None).expect("the engine starts in memory");
        let mut feed = bridge.home();
        let view = wait(&bridge, 5, feed.next()).expect("the engine is running");
        assert!(matches!(&*view, View::Home(home) if home.shelves.is_empty()));
    }

    #[test]
    fn a_resume_refused_as_already_live_counts_as_done_the_second_time() {
        let refused = "torrent: cannot resume torrent: torrent is already live";
        assert!(still_starting(refused));
        assert_eq!(live_is_fine(refused.to_owned()), Ok(()));
        assert_eq!(
            live_is_fine("no such download".to_owned()),
            Err("no such download".to_owned())
        );
    }
}
