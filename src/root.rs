//! The root view: the top bar and the screen of the current route (a detail with its
//! streams panel beside it). It executes the `Action`s the screens return and feeds them
//! engine views.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use duckly::Playback;
use duckly::model::{
    DownloadInfo, LangTag, MediaRef, Preferences, ProviderId, QueryId, StreamId, Url, VideoRef,
};
use duckly::protocol::{AddonsView, Command, Event, InstallPreview, Loadable, PlayHandle, View};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, Entity, FocusHandle, FontWeight,
    IntoElement, KeyDownEvent, MouseButton, NavigationDirection, Render, RenderImage, SharedString,
    Stateful, Subscription, Task, Window, WindowControlArea, div, ease_out_quint,
    linear_color_stop, linear_gradient, prelude::*, px,
};

use crate::action::{Action, DownloadAction, PickedSubtitle};
use crate::bridge::player;
use crate::bridge::video::{self, VideoFrame, VideoSession};
use crate::bridge::{Bridge, Explainer, ViewFeed};
use crate::demo;
use crate::keys::{self, FocusSearch, GoBack, Refresh};
use crate::navigator::{Navigator, Route};
use crate::posters::{Posters, Wanted};
use crate::screens::addons::AddonsScreen;
use crate::screens::detail::DetailScreen;
use crate::screens::discover::DiscoverScreen;
use crate::screens::downloads::{self, DownloadsScreen};
use crate::screens::home::HomeScreen;
use crate::screens::library::{self, LibraryScreen};
use crate::screens::player::{Msg as PlayerMsg, PlayerScreen, Retired, TorrentState, player_title};
use crate::screens::search::SearchScreen;
use crate::screens::settings::SettingsScreen;
use crate::screens::streams::{StreamsScreen, placeholder_panel};
use crate::settings::{AppSettings, StartScreen};
use crate::theme;
use crate::toasts::{self, Severity, Toast, ToastQueue};
use crate::widgets::button::tag;
use crate::widgets::icon::{Icon, icon};
use crate::widgets::motion;
use crate::widgets::notice::notice;

/// How long the next episode waits for every addon before the best stream so far plays.
const AUTOPLAY_WAIT: Duration = Duration::from_secs(5);

/// How long a toast stays.
const TOAST_TIME: Duration = Duration::from_secs(6);

/// Where the screens get their data from.
pub enum Boot {
    /// Synthetic views from `demo.rs`.
    Demo,
    /// A running engine (boxed: the bridge is large and `Boot` is moved around once).
    Engine(Box<Bridge>),
    /// The engine could not start; the text is shown in the window.
    Failed(String),
}

/// The open detail screen. Dropping it drops its feed task, which cancels the engine query.
struct DetailSlot {
    media: MediaRef,
    screen: Entity<DetailScreen>,
    _feed: Option<Task<()>>,
    /// What of the title was watched (engine decision 054), live.
    _progress: Option<Task<()>>,
    _subscription: Subscription,
}

/// The streams panel of the open detail. Dropping it cancels its engine query.
struct StreamsSlot {
    video: VideoRef,
    /// What the panel calls the video, kept for "Refresh".
    title: String,
    screen: Entity<StreamsScreen>,
    explainer: Option<Explainer>,
    _feed: Option<Task<()>>,
    /// The panel's Subtitles tab: the subtitle addons' answers for the video. Live while
    /// the panel is, so a playback started here already carries them.
    subtitles_explainer: Option<Explainer>,
    _subtitles: Option<Task<()>>,
    _subscription: Subscription,
}

/// The built-in player while it is open. Dropping it stops the video (decision 012).
struct PlayerSlot {
    session: VideoSession,
    /// What plays, when it is known (for "Next episode").
    video: Option<VideoRef>,
    screen: Entity<PlayerScreen>,
    _feed: Task<()>,
    /// The addons' subtitles for the video; dropping it cancels the engine query.
    _subtitles: Option<Task<()>>,
    /// Follows the torrent being played (peers, speed) for the loading box.
    _torrent: Option<Task<()>>,
    _subscription: Subscription,
}

/// The next episode waiting for its streams.
struct Autoplay {
    video: VideoRef,
    /// A few seconds have passed: the best stream found so far will do, even before
    /// every addon has answered.
    waited: bool,
}

/// The window's root view.
pub struct Root {
    /// Root of the key dispatch: shortcuts reach the root from wherever focus is.
    focus: FocusHandle,
    nav: Navigator,
    demo: bool,
    bridge: Option<Bridge>,
    engine_error: Option<String>,
    /// The first addons view decides the start screen (Addons when empty, Home otherwise).
    started: bool,
    /// The engine query behind the home feed, for `LoadMore`.
    home_query: Option<QueryId>,
    /// The home feed; replaced on reload, which cancels the old query.
    home_feed: Option<Task<()>>,
    /// Addon names by id, from the latest addons view.
    names: BTreeMap<ProviderId, String>,
    home: Entity<HomeScreen>,
    discover: Entity<DiscoverScreen>,
    /// The catalog Discover follows, its query (for "load more"), and a pick made while
    /// Discover was not on screen, started when it opens.
    discover_feed: Option<Task<()>>,
    discover_query: Option<QueryId>,
    discover_pending: Option<Action>,
    addons: Entity<AddonsScreen>,
    search: Entity<SearchScreen>,
    library: Entity<LibraryScreen>,
    settings: Entity<SettingsScreen>,
    downloads: Entity<DownloadsScreen>,
    /// Polls the downloads list while the Downloads screen is open.
    downloads_feed: Option<Task<()>>,
    /// Download videos whose poster was looked up from the addons (asked once each), and
    /// the posters found that way.
    poster_lookups: Vec<VideoRef>,
    found_posters: Vec<(MediaRef, Url)>,
    /// Notices in the corner.
    toasts: ToastQueue,
    /// Toasts fading out, removed when the fade ends.
    leaving_toasts: Vec<u64>,
    /// The live search. Replacing or dropping it cancels the engine query.
    search_feed: Option<Task<()>>,
    detail: Option<DetailSlot>,
    streams: Option<StreamsSlot>,
    /// The next episode the player asked for: played as soon as its streams are in.
    autoplay: Option<Autoplay>,
    /// Poster images shared by home, search and detail.
    posters: Entity<Posters>,
    /// The app's own settings (player, start screen, …), kept in the app data folder.
    app_settings: AppSettings,
    /// Titles saved in the library, from the engine's library view (decision 047).
    library_titles: Vec<MediaRef>,
    /// The user's languages, from the engine's preferences view; the built-in player
    /// picks audio and subtitles with them.
    preferences: Option<Preferences>,
    /// The built-in player, while its screen is open.
    player: Option<PlayerSlot>,
    /// Frames the player no longer shows; freed in the GPU's atlas at the next render.
    retired_frames: Retired,
    /// The player just opened: focus the root so its keys arrive (done in `render`).
    focus_player: bool,
    /// The player just closed: leave the full screen it may have entered.
    leave_player: bool,
    /// Whether the window was full screen before the player opened.
    fullscreen_before: Option<bool>,
    _feeds: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Root {
    /// Builds the root for the given data source.
    pub fn new(boot: Boot, cx: &mut Context<Self>) -> Self {
        let (demo, bridge, engine_error) = match boot {
            Boot::Demo => (true, None, None),
            Boot::Engine(bridge) => (false, Some(*bridge), None),
            Boot::Failed(error) => (false, None, Some(error)),
        };
        let posters = cx.new(|_| Posters::default());
        let posters_subscription = cx.subscribe(
            &posters,
            |this: &mut Self, _posters, wanted: &Wanted, cx| this.fetch_posters(&wanted.0, cx),
        );
        // Quitting ends the process without dropping the window's entities, so the engine
        // is stopped here: librqbit then writes which pieces it has (engine decision 052).
        // This blocks the quit for a moment (at most `SHUTDOWN_WAIT`).
        let quit_subscription = cx.on_app_quit(|this: &mut Self, _cx| {
            drop(this.player.take());
            drop(this.bridge.take());
            async {}
        });
        let home = cx.new(|cx| HomeScreen::new(posters.clone(), cx));
        let discover = cx.new(|cx| DiscoverScreen::new(posters.clone(), cx));
        let discover_subscription = cx.subscribe(
            &discover,
            |this: &mut Self, _screen, action: &Action, cx| this.handle(action.clone(), cx),
        );
        let addons = cx.new(|cx| AddonsScreen::new(posters.clone(), cx));
        let home_subscription = cx
            .subscribe(&home, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        let addons_subscription = cx
            .subscribe(&addons, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        let search = cx.new(|cx| SearchScreen::new(posters.clone(), cx));
        let search_subscription = cx
            .subscribe(&search, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        let library = cx.new(|cx| LibraryScreen::new(posters.clone(), cx));
        let library_subscription = cx
            .subscribe(&library, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        let downloads = cx.new(|cx| DownloadsScreen::new(posters.clone(), cx));
        let downloads_subscription = cx.subscribe(
            &downloads,
            |this: &mut Self, _screen, action: &Action, cx| this.handle(action.clone(), cx),
        );
        match &bridge {
            Some(bridge) => {
                if let Some(folder) = bridge.downloads_dir() {
                    let folder = folder.to_string_lossy().into_owned();
                    downloads.update(cx, |screen, _cx| screen.set_folder(folder));
                }
            }
            None => downloads.update(cx, |screen, _cx| screen.set_offline()),
        }
        let app_settings = bridge
            .as_ref()
            .map(Bridge::load_settings)
            .unwrap_or_default();
        let settings = cx.new(|_| {
            let mut screen = SettingsScreen::default();
            screen.set_settings(app_settings.clone());
            screen
        });
        let settings_subscription = cx.subscribe(
            &settings,
            |this: &mut Self, _screen, action: &Action, cx| this.handle(action.clone(), cx),
        );
        if demo {
            home.update(cx, |screen, cx| screen.apply(&demo::home(), cx));
            addons.update(cx, |screen, cx| screen.apply(&demo::addons(), cx));
        }
        let mut feeds = Vec::new();
        let mut home_query = None;
        let mut home_feed = None;
        if let Some(bridge) = &bridge {
            feeds.push(pump(bridge.addons(), cx, apply_addons));
            feeds.push(pump(bridge.continue_watching(), cx, apply_continue));
            feeds.push(pump(bridge.preferences(), cx, apply_preferences));
            feeds.push(pump(bridge.library(), cx, apply_library));
            let feed = bridge.home();
            home_query = Some(feed.query());
            home_feed = Some(pump(feed, cx, apply_home));
            let mut events = bridge.events();
            feeds.push(cx.spawn(async move |this, cx| {
                while let Some(event) = events.next().await {
                    if this
                        .update(cx, |root, cx| root.on_event(&event, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
        // "Automatic" starts on Addons and moves to Home once an addon is installed.
        let start = match (demo, app_settings.start_screen) {
            (true, _) => Route::Home,
            (false, StartScreen::Automatic | StartScreen::Addons) => Route::Addons,
            (false, StartScreen::Home) => Route::Home,
            (false, StartScreen::Library) => Route::Library,
        };
        let automatic = app_settings.start_screen == StartScreen::Automatic;
        let mut root = Self {
            focus: cx.focus_handle(),
            nav: Navigator::new(start),
            demo,
            bridge,
            engine_error,
            started: demo || !automatic,
            app_settings,
            library_titles: Vec::new(),
            preferences: None,
            player: None,
            retired_frames: Retired::default(),
            focus_player: false,
            leave_player: false,
            fullscreen_before: None,
            home_query,
            home_feed,
            discover,
            discover_feed: None,
            discover_query: None,
            discover_pending: None,
            names: BTreeMap::new(),
            home,
            addons,
            search,
            library,
            settings,
            downloads,
            downloads_feed: None,
            poster_lookups: Vec::new(),
            found_posters: Vec::new(),
            search_feed: None,
            toasts: ToastQueue::default(),
            leaving_toasts: Vec::new(),
            detail: None,
            streams: None,
            autoplay: None,
            _feeds: feeds,
            posters,
            _subscriptions: vec![
                home_subscription,
                discover_subscription,
                addons_subscription,
                search_subscription,
                library_subscription,
                settings_subscription,
                downloads_subscription,
                posters_subscription,
                quit_subscription,
            ],
        };
        if demo {
            root.set_names(names_of(&demo::addons()), cx);
        }
        root
    }

    /// Fetches newly wanted posters through the engine (decision 032 in the engine) and
    /// hands the bytes to the posters entity. Without an engine (demo) they stay as
    /// placeholders.
    fn fetch_posters(&mut self, urls: &[Url], cx: &mut Context<Self>) {
        let Some(bridge) = &self.bridge else {
            return;
        };
        for url in urls {
            let pending = bridge.image(url.clone());
            let posters = self.posters.downgrade();
            let url = url.clone();
            cx.spawn(async move |_this, cx| {
                let bytes = pending.await;
                // Decoding and scaling a large image takes a few milliseconds: off the UI
                // thread, so the window keeps its frame rate while posters stream in.
                let image = cx
                    .background_executor()
                    .spawn(async move {
                        bytes
                            .ok()
                            .and_then(|bytes| crate::posters::decode(&bytes))
                            .map(Arc::new)
                    })
                    .await;
                let _ = posters.update(cx, |posters, cx| posters.arrived(&url, image, cx));
            })
            .detach();
        }
    }

    /// The window focuses this at start so shortcuts work at once.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// New addon names: passed on to the screens that show status lines.
    fn set_names(&mut self, names: BTreeMap<ProviderId, String>, cx: &mut Context<Self>) {
        if names == self.names {
            return;
        }
        self.names = names;
        let names = self.names.clone();
        self.search
            .update(cx, |screen, _cx| screen.set_names(names.clone()));
        self.home
            .update(cx, |screen, cx| screen.set_names(names.clone(), cx));
        if let Some(slot) = &self.detail {
            let names = names.clone();
            slot.screen
                .update(cx, |screen, cx| screen.set_names(names, cx));
        }
        if let Some(slot) = &self.streams {
            slot.screen
                .update(cx, |screen, cx| screen.set_names(names, cx));
        }
    }

    /// Starts a search, dropping the previous one.
    fn search(&mut self, text: String, cx: &mut Context<Self>) {
        self.search_feed = None;
        if self.demo {
            let view = demo::search(&text);
            self.search.update(cx, |screen, cx| screen.apply(&view, cx));
        } else if let Some(bridge) = &self.bridge {
            let feed = bridge.search(text);
            self.search_feed = Some(pump(feed, cx, apply_search));
        }
    }

    /// Focuses the search field; called when the user goes to Search.
    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.search.read(cx).focus_handle(cx);
        handle.focus(window, cx);
    }

    fn handle(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::None => {}
            Action::Navigate(route) => self.go(route, cx),
            Action::Back => self.back(cx),
            Action::ShowStreams { video, title } => {
                self.ensure_streams(video, title, cx);
                cx.notify();
            }
            Action::ReloadStreams => {
                if let Some(slot) = self.streams.take() {
                    self.ensure_streams(slot.video, slot.title, cx);
                    cx.notify();
                }
            }
            Action::Install { url, local } => self.install(url, local, cx),
            Action::ConfirmInstall(preview) => self.confirm_install(preview, cx),
            Action::Dispatch(command) => self.dispatch(command, cx),
            Action::Search(text) => {
                // Typing in the top bar from any screen opens the results.
                if self.nav.current() != &Route::Search {
                    self.go(Route::Search, cx);
                }
                self.search(text, cx);
            }
            Action::Explain => self.explain(cx),
            Action::ExplainSubtitles => self.explain_subtitles(cx),
            Action::ReloadSubtitles => {
                let video = self.streams.as_ref().map(|slot| slot.video.clone());
                if let Some(video) = video {
                    let (explainer, feed) = self.subtitles_feed(video, cx);
                    if let Some(slot) = &mut self.streams {
                        slot.subtitles_explainer = explainer;
                        slot._subtitles = feed;
                    }
                }
            }
            Action::Download(action) => self.download_action(action, cx),
            Action::Notify { error, text } => {
                let severity = if error {
                    Severity::Error
                } else {
                    Severity::Info
                };
                self.toast(Toast::new(severity, text), cx);
            }
            Action::Confirm {
                text,
                yes,
                danger,
                then,
            } => {
                // A question stays until it is answered.
                self.toasts.push(Toast::ask(text, yes, danger, *then));
                cx.notify();
            }
            Action::Video(action) => {
                let failed = self
                    .player
                    .as_ref()
                    .and_then(|slot| slot.session.control(&action).err());
                if let Some(error) = failed {
                    self.toast(Toast::new(Severity::Warning, error), cx);
                }
            }
            Action::SaveSettings(settings) => {
                self.app_settings = settings;
                let saved = self
                    .bridge
                    .as_ref()
                    .map_or(Ok(()), |bridge| bridge.save_settings(&self.app_settings));
                if let Err(error) = saved {
                    self.toast(Toast::new(Severity::Error, error), cx);
                }
            }
            Action::OpenLink(url) => {
                // The address may hold an addon's token: only the error is shown.
                if let Err(error) = player::open_link(&url) {
                    self.toast(Toast::new(Severity::Error, error), cx);
                }
            }
            Action::Reload => self.reload(cx),
            Action::PlayNext => self.play_next(cx),
            Action::DiscoverQuery { .. } => {
                // Followed only while Discover is open; a pick made elsewhere waits.
                if self.nav.current() == &Route::Discover {
                    self.follow_discover(action, cx);
                } else {
                    self.discover_pending = Some(action);
                }
            }
            Action::DiscoverMore => {
                if let Some(id) = self.discover_query {
                    self.dispatch(Command::LoadMore { id, shelf: None }, cx);
                }
            }
            Action::Play {
                stream,
                video,
                subtitle,
            } => self.play(stream, video, subtitle, cx),
            Action::ClearSearch => self.search_feed = None,
            Action::LoadMoreRow(row) => {
                if let Some(id) = self.home_query {
                    self.dispatch(
                        Command::LoadMore {
                            id,
                            shelf: Some(row),
                        },
                        cx,
                    );
                }
            }
        }
    }

    /// Why an engine action cannot run right now.
    fn offline_reason(&self) -> String {
        if self.demo {
            "Installing is off in demo mode. Start without --demo.".to_owned()
        } else {
            "The engine is not running.".to_owned()
        }
    }

    fn install(&mut self, url: String, local: bool, cx: &mut Context<Self>) {
        let Some(bridge) = &self.bridge else {
            let reason = self.offline_reason();
            self.addons
                .update(cx, |screen, cx| screen.preview_arrived(Err(reason), cx));
            return;
        };
        let pending = bridge.install(url, local);
        cx.spawn(async move |this, cx| {
            let result = pending.await;
            let _ = this.update(cx, |root, cx| {
                root.addons
                    .update(cx, |screen, cx| screen.preview_arrived(result, cx));
            });
        })
        .detach();
    }

    fn confirm_install(&mut self, preview: InstallPreview, cx: &mut Context<Self>) {
        let Some(bridge) = &self.bridge else {
            let reason = self.offline_reason();
            self.addons
                .update(cx, |screen, cx| screen.install_finished(Err(reason), cx));
            return;
        };
        let pending = bridge.confirm(preview);
        cx.spawn(async move |this, cx| {
            let result = pending.await;
            let _ = this.update(cx, |root, cx| {
                root.addons
                    .update(cx, |screen, cx| screen.install_finished(result, cx));
            });
        })
        .detach();
    }

    fn dispatch(&mut self, command: Command, cx: &mut Context<Self>) {
        let Some(bridge) = &self.bridge else {
            let reason = if self.demo {
                "Not available in demo mode.".to_owned()
            } else {
                self.offline_reason()
            };
            self.toast(Toast::new(Severity::Warning, reason), cx);
            return;
        };
        let pending = bridge.dispatch(command);
        cx.spawn(async move |this, cx| {
            if let Err(error) = pending.await {
                let _ = this.update(cx, |root, cx| {
                    root.toast(Toast::new(Severity::Error, error), cx);
                });
            }
        })
        .detach();
    }

    /// Shows a toast and removes it after `TOAST_TIME`.
    fn toast(&mut self, toast: Toast, cx: &mut Context<Self>) {
        let id = self.toasts.push(toast);
        cx.notify();
        let timer = cx.background_executor().timer(TOAST_TIME);
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |root, cx| root.fade_toast(id, cx));
        })
        .detach();
    }

    /// Fades a toast out, then removes it.
    fn fade_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.leaving_toasts.contains(&id) || !self.toasts.items().iter().any(|(i, _)| *i == id) {
            return;
        }
        self.leaving_toasts.push(id);
        cx.notify();
        let timer = cx.background_executor().timer(motion::QUICK);
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |root, cx| {
                root.leaving_toasts.retain(|leaving| *leaving != id);
                if root.toasts.dismiss(id) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn on_event(&mut self, event: &Event, cx: &mut Context<Self>) {
        if let Some(toast) = toasts::from_event(event, &self.names) {
            self.toast(toast, cx);
        }
    }

    /// Returns a concrete `Div`: with `impl IntoElement` (Rust 2024 capture rules) the
    /// result would keep `cx` borrowed while the rest of `render` still needs it.
    fn toast_stack(&self, cx: &mut Context<Self>) -> Div {
        let mut stack = div()
            .absolute()
            .bottom(px(20.))
            .right(px(20.))
            .flex()
            .flex_col()
            .gap_2()
            .w(px(360.));
        for (id, toast) in self.toasts.items() {
            let id = *id;
            let key = usize::try_from(id).unwrap_or(usize::MAX);
            let color = match toast.severity {
                Severity::Info => theme::accent(),
                Severity::Warning => theme::warn(),
                Severity::Error => theme::danger(),
            };
            // A question: Cancel and its button, which does what was asked.
            let buttons = toast.question.clone().map(|question| {
                let then = question.then.clone();
                let yes = div()
                    .id(("toast-yes", key))
                    .flex()
                    .items_center()
                    .h(px(30.))
                    .px_3p5()
                    .rounded(px(15.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .map(|button| {
                        if question.danger {
                            button
                                .bg(theme::danger())
                                .text_color(theme::text())
                                .hover(|style| style.opacity(0.9))
                        } else {
                            button
                                .bg(theme::accent())
                                .text_color(theme::ink())
                                .hover(|style| style.bg(theme::accent_hi()))
                        }
                    })
                    .child(question.yes.clone())
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.toasts.dismiss(id);
                        this.handle(then.clone(), cx);
                        cx.notify();
                    }));
                let cancel = div()
                    .id(("toast-no", key))
                    .flex()
                    .items_center()
                    .h(px(30.))
                    .px_3p5()
                    .rounded(px(15.))
                    .border_1()
                    .border_color(theme::white(0.14))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::white(0.08)))
                    .child("Cancel")
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        if this.toasts.dismiss(id) {
                            cx.notify();
                        }
                    }));
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .child(cancel)
                    .child(yes)
            });
            let asks = buttons.is_some();
            let card = div()
                .id(("toast", key))
                .flex()
                .flex_col()
                .gap_2p5()
                .p_3p5()
                .rounded(px(14.))
                .bg(theme::bg_alpha(0.92))
                .border_1()
                .border_color(theme::white(0.1))
                .shadow_lg()
                .when(!asks, |toast| toast.cursor_pointer())
                .child(
                    div()
                        .flex()
                        .items_start()
                        .w_full()
                        .min_w_0()
                        .gap_3()
                        .child(
                            div()
                                .w(px(4.))
                                .h(px(18.))
                                .flex_none()
                                .rounded_full()
                                .bg(color),
                        )
                        // `min_w_0`, or the text keeps its one-line width and runs
                        // out of the toast instead of wrapping.
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .line_height(px(19.))
                                .child(toast.text.clone()),
                        ),
                )
                .children(buttons)
                // A notice goes when clicked; a question only through its buttons.
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    if !asks {
                        this.fade_toast(id, cx);
                    }
                }));
            let leaving = self.leaving_toasts.contains(&id);
            stack = stack.child(if leaving {
                // Slides a little to the right as it fades away.
                card.with_animation(
                    ("toast-out", key),
                    Animation::new(motion::QUICK),
                    |toast, delta| toast.relative().left(px(24. * delta)).opacity(1. - delta),
                )
                .into_any_element()
            } else {
                // Rises into place and fades in once when it appears.
                card.with_animation(
                    ("toast-in", key),
                    Animation::new(motion::SMOOTH).with_easing(ease_out_quint()),
                    |toast, delta| toast.relative().top(px(14. * (1. - delta))).opacity(delta),
                )
                .into_any_element()
            });
        }
        stack
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.nav.navigate(route);
        self.sync_screens(cx);
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.nav.back() {
            self.sync_screens(cx);
            cx.notify();
        }
    }

    /// Keeps exactly one detail screen (and its streams panel) while the current route is
    /// a detail, none otherwise; leaving drops both, which cancels their queries.
    fn sync_screens(&mut self, cx: &mut Context<Self>) {
        match self.nav.current().clone() {
            Route::Detail(media) => self.ensure_detail(media, cx),
            // The detail under the player stays, for Back.
            Route::Player => {}
            _ => {
                self.detail = None;
                self.streams = None;
            }
        }
        // Leaving the player stops the video.
        if self.nav.current() != &Route::Player && self.player.take().is_some() {
            self.leave_player = true;
            self.autoplay = None;
        }
        // Discover starts following its catalog when it first opens.
        if self.nav.current() == &Route::Discover {
            if let Some(action) = self.discover_pending.take() {
                self.follow_discover(action, cx);
            }
        }
        // The downloads list is polled only while it is on screen.
        if self.nav.current() == &Route::Downloads {
            self.ensure_downloads_feed(cx);
        } else {
            self.downloads_feed = None;
        }
    }

    fn ensure_downloads_feed(&mut self, cx: &mut Context<Self>) {
        if self.downloads_feed.is_some() {
            return;
        }
        let Some(bridge) = &self.bridge else {
            return;
        };
        let mut feed = bridge.downloads();
        self.downloads_feed = Some(cx.spawn(async move |this, cx| {
            while let Some(list) = feed.next().await {
                let applied = this.update(cx, |root, cx| {
                    root.downloads
                        .update(cx, |screen, cx| screen.apply(&list, cx));
                    root.look_up_download_posters(&list, cx);
                });
                if applied.is_err() {
                    break;
                }
            }
        }));
    }

    /// Downloads of titles the app has no poster for (not in Continue watching or the
    /// Library): their details are asked from the addons once, for the poster.
    fn look_up_download_posters(&mut self, list: &[DownloadInfo], cx: &mut Context<Self>) {
        let Some(bridge) = &self.bridge else {
            return;
        };
        for video in list.iter().filter_map(|item| item.video.as_ref()) {
            if self.poster_lookups.contains(video)
                || self.downloads.read(cx).poster_url(Some(video)).is_some()
            {
                continue;
            }
            self.poster_lookups.push(video.clone());
            let feeds: Vec<(MediaRef, ViewFeed)> = downloads::media_candidates(video)
                .into_iter()
                .map(|media| (media.clone(), bridge.meta(media)))
                .collect();
            cx.spawn(async move |this, cx| {
                for (media, mut feed) in feeds {
                    let poster = loop {
                        let Some(view) = feed.next().await else {
                            break None;
                        };
                        let View::Meta(meta) = &*view else {
                            continue;
                        };
                        match &meta.state {
                            Loadable::Ready(details) => break details.poster.clone(),
                            Loadable::Failed(_) => break None,
                            Loadable::Idle | Loadable::Loading => {}
                        }
                    };
                    if let Some(url) = poster {
                        let _ = this.update(cx, |root, cx| {
                            root.found_posters.push((media, url));
                            let found = root.found_posters.clone();
                            root.downloads
                                .update(cx, |screen, cx| screen.set_found_posters(found, cx));
                        });
                        return;
                    }
                }
            })
            .detach();
        }
    }

    /// Keep, Share, Delete and "Show in Finder" on the Downloads screen.
    fn download_action(&mut self, action: DownloadAction, cx: &mut Context<Self>) {
        let Some(bridge) = &self.bridge else {
            let reason = "Downloads need the engine; there are none in demo mode.".to_owned();
            self.toast(Toast::new(Severity::Warning, reason), cx);
            return;
        };
        match action {
            DownloadAction::OpenFolder => {
                let opened = bridge.downloads_dir().map_or_else(
                    || Err("This build downloads nothing, so there is no folder.".to_owned()),
                    |folder| player::open_folder(&folder),
                );
                if let Err(error) = opened {
                    self.toast(Toast::new(Severity::Warning, error), cx);
                }
            }
            DownloadAction::Keep { id, keep } => {
                let pending = bridge.set_keep(id, keep);
                self.after_download(pending, cx);
            }
            DownloadAction::Pause { id, paused } => {
                let pending = bridge.set_paused(id, paused);
                self.after_download(pending, cx);
            }
            DownloadAction::PauseAll => {
                let pending = bridge.set_all_paused(true);
                self.after_download(pending, cx);
            }
            DownloadAction::ResumeAll => {
                let pending = bridge.set_all_paused(false);
                self.after_download(pending, cx);
            }
            DownloadAction::Play { id, video } => {
                let pending = bridge.play_download(id);
                self.play_prepared(pending, video, cx);
            }
            DownloadAction::Remove(id) => {
                let pending = bridge.remove_download(id);
                self.after_download(pending, cx);
            }
        }
    }

    /// Hands a playback the engine prepares (a download, engine decision 049) to the
    /// player from Settings and says where it went.
    fn play_prepared(
        &mut self,
        pending: impl std::future::Future<Output = Result<Playback, String>> + 'static,
        video: Option<VideoRef>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let playback = pending.await;
            let _ = this.update(cx, |root, cx| {
                match playback.and_then(|playback| root.hand_over(&playback, video, None, cx)) {
                    // The player screen is the answer; nothing to say.
                    Ok(None) => {}
                    Ok(Some(text)) => root.toast(Toast::new(Severity::Info, text), cx),
                    Err(error) => root.toast(Toast::new(Severity::Error, error), cx),
                }
            });
        })
        .detach();
    }

    /// Plays what the engine prepared: in the built-in player when it is chosen (or
    /// Automatic) and libmpv is installed, otherwise in IINA, mpv or the system player,
    /// following mpv for progress. Returns the text for the user; `None` when the player
    /// screen opened. `video` lets the built-in player ask the addons for subtitles;
    /// `subtitle` is the one picked in the panel, shown from the start.
    fn hand_over(
        &mut self,
        playback: &Playback,
        video: Option<VideoRef>,
        subtitle: Option<PickedSubtitle>,
        cx: &mut Context<Self>,
    ) -> Result<Option<String>, String> {
        let (builtin, note) = player::wants_builtin(self.app_settings.player, video::available());
        if builtin && let Playback::Play(handle) = playback {
            self.open_video(handle, video, subtitle, cx)?;
            return Ok(None);
        }
        let started = player::start(playback, &self.app_settings)?;
        if let (Some(socket), Some(bridge)) = (started.progress.clone(), &self.bridge) {
            bridge.follow_player(socket);
        }
        Ok(Some(match note {
            Some(note) => format!("{note} {}", started.text),
            None => started.text,
        }))
    }

    /// The player asked for the next episode: its streams are asked for (in the panel,
    /// which the series' page shows on return) and the best one plays once they are in.
    fn play_next(&mut self, cx: &mut Context<Self>) {
        let playing = self.player.as_ref().and_then(|slot| slot.video.clone());
        let next = playing.and_then(|video| {
            self.detail
                .as_ref()
                .and_then(|slot| slot.screen.read(cx).next_after(&video))
        });
        let Some(next) = next else {
            self.back(cx);
            return;
        };
        if let Some(slot) = &self.detail {
            let video = next.video.clone();
            slot.screen
                .update(cx, |screen, cx| screen.select_episode(video, cx));
        }
        self.ensure_streams(next.video.clone(), next.title, cx);
        self.autoplay = Some(Autoplay {
            video: next.video,
            waited: false,
        });
        // After a few seconds the best stream found so far will do.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOPLAY_WAIT).await;
            let _ = this.update(cx, |root, cx| {
                if let Some(autoplay) = &mut root.autoplay {
                    autoplay.waited = true;
                }
                root.try_autoplay(cx);
            });
        })
        .detach();
        self.try_autoplay(cx);
    }

    /// Plays the next episode's best stream when it is known, or gives up when no addon
    /// has one.
    fn try_autoplay(&mut self, cx: &mut Context<Self>) {
        let Some(autoplay) = &self.autoplay else {
            return;
        };
        let Some(slot) = self
            .streams
            .as_ref()
            .filter(|slot| slot.video == autoplay.video)
        else {
            self.autoplay = None;
            return;
        };
        let (found, complete) = slot.screen.read(cx).autoplay_state();
        if found && (complete || autoplay.waited) {
            self.autoplay = None;
            slot.screen.update(cx, |screen, cx| screen.play_best(cx));
        } else if complete {
            self.autoplay = None;
            self.toast(
                Toast::new(
                    Severity::Warning,
                    "No addon has a playable stream for the next episode.".to_owned(),
                ),
                cx,
            );
            self.back(cx);
        }
    }

    /// Follows the catalog Discover picked, from its first page.
    fn follow_discover(&mut self, action: Action, cx: &mut Context<Self>) {
        let Action::DiscoverQuery {
            provider,
            content_type,
            catalog_id,
            extras,
        } = action
        else {
            return;
        };
        let Some(bridge) = &self.bridge else {
            return;
        };
        let feed = bridge.shelf(provider, content_type, catalog_id, extras);
        self.discover_query = Some(feed.query());
        self.discover_feed = Some(pump(feed, cx, apply_discover));
    }

    /// Opens the built-in player on a prepared stream, over the whole window. With the
    /// video known, the subtitle addons are asked too, and what they find is added to the
    /// playing video as it arrives.
    fn open_video(
        &mut self,
        handle: &PlayHandle,
        video: Option<VideoRef>,
        subtitle: Option<PickedSubtitle>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(bridge) = &self.bridge else {
            return Err("The engine is not running.".to_owned());
        };
        let (audio, subtitles) = self
            .preferences
            .as_ref()
            .map(|prefs| (tags(&prefs.audio_langs), tags(&prefs.subtitle_langs)))
            .unwrap_or_default();
        let title = player_title(&handle.title, video.as_ref().map(|video| video.id.as_str()));
        let (session, mut feed) = bridge.open_video(
            handle,
            &self.app_settings,
            audio,
            subtitles,
            &self.names,
            subtitle,
        )?;
        let playing = video.clone();
        // The episode after this one, when it was started from a series' page.
        let next = video.as_ref().and_then(|video| {
            self.detail
                .as_ref()
                .and_then(|slot| slot.screen.read(cx).next_after(video))
        });
        let subtitles =
            video.map(|video| pump(bridge.subtitles(video), cx, apply_player_subtitles));
        let retired = self.retired_frames.clone();
        let screen = cx.new(|cx| PlayerScreen::new(title, retired, cx));
        let subscription = cx
            .subscribe(&screen, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        let news = cx.spawn(async move |this, cx| {
            while feed.next().await {
                if this.update(cx, |root, cx| root.video_tick(cx)).is_err() {
                    break;
                }
            }
        });
        if let Some(next) = next {
            let autoplay = self.app_settings.autoplay_next;
            screen.update(cx, |screen, cx| {
                screen.receive(
                    PlayerMsg::Next {
                        label: next.label,
                        autoplay,
                    },
                    cx,
                );
            });
        }
        // While a torrent is played, its peers and speed go to the loading box: the item
        // of the downloads list that a player is reading.
        let torrent = self.bridge.as_ref().map(|bridge| {
            let mut downloads = bridge.downloads();
            let screen = screen.downgrade();
            cx.spawn(async move |_this, cx| {
                while let Some(list) = downloads.next().await {
                    let Some(item) = list.iter().find(|item| item.watching) else {
                        continue;
                    };
                    let state = TorrentState {
                        checking: item.activity.starting,
                        peers: item.activity.peers,
                        down_rate: item.activity.down_rate,
                    };
                    let sent = screen.update(cx, |screen, cx| {
                        screen.receive(PlayerMsg::Torrent(state), cx);
                    });
                    if sent.is_err() {
                        break;
                    }
                }
            })
        });
        // A new video replaces one that may still be playing.
        self.player = Some(PlayerSlot {
            session,
            video: playing,
            screen,
            _feed: news,
            _subtitles: subtitles,
            _torrent: torrent,
            _subscription: subscription,
        });
        if self.nav.current() != &Route::Player {
            self.nav.navigate(Route::Player);
            self.sync_screens(cx);
        }
        self.focus_player = true;
        cx.notify();
        Ok(())
    }

    /// The player has news: hands it and the newest frame to the player screen.
    fn video_tick(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = &self.player else {
            return;
        };
        let (msgs, frame) = slot.session.drain();
        let picture = frame.and_then(frame_image);
        slot.screen.update(cx, |screen, cx| {
            if let Some((image, width, height)) = picture {
                screen.show_frame(image, width, height, cx);
            }
            for msg in msgs {
                screen.receive(msg, cx);
            }
        });
    }

    /// Keys while the player is open go to it (space, arrows, `f`, `m`, …).
    fn player_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // On a title's page, with nothing else focused (the search field takes its own
        // keys), the arrows and Enter move through the streams panel.
        if matches!(self.nav.current(), Route::Detail(_)) && self.focus.is_focused(window) {
            if let Some(slot) = &self.streams {
                let key = event.keystroke.key.clone();
                let used = slot.screen.update(cx, |screen, cx| screen.key(&key, cx));
                if used {
                    cx.stop_propagation();
                }
            }
            return;
        }
        if self.nav.current() != &Route::Player {
            return;
        }
        if let Some(slot) = &self.player {
            slot.screen
                .update(cx, |screen, cx| screen.key(event, window, cx));
        }
    }

    /// Waits for a downloads command, shows its error, and asks for a fresh list at once.
    fn after_download(
        &mut self,
        pending: impl std::future::Future<Output = Result<(), String>> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let result = pending.await;
            let _ = this.update(cx, |root, cx| {
                if let Err(error) = result {
                    root.toast(Toast::new(Severity::Error, error), cx);
                }
                if root.nav.current() == &Route::Downloads {
                    root.downloads_feed = None;
                    root.ensure_downloads_feed(cx);
                }
            });
        })
        .detach();
    }

    fn ensure_detail(&mut self, media: MediaRef, cx: &mut Context<Self>) {
        if self.detail.as_ref().is_some_and(|slot| slot.media == media) {
            return;
        }
        // Another title: the old panel's streams belong to the old title.
        self.streams = None;
        let posters = self.posters.clone();
        let saved = self
            .bridge
            .is_some()
            .then(|| self.library_titles.contains(&media));
        let screen = cx.new(|cx| {
            let mut screen = DetailScreen::new(media.clone(), posters, cx);
            if let Some(saved) = saved {
                screen.set_in_library(saved, cx);
            }
            screen
        });
        let names = self.names.clone();
        screen.update(cx, |screen, cx| screen.set_names(names, cx));
        let subscription = cx
            .subscribe(&screen, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        let demo_view = self.demo.then(|| demo::meta(&media));
        let feed = self
            .bridge
            .as_ref()
            .map(|bridge| bridge.meta(media.clone()))
            .map(|feed| pump(feed, cx, apply_meta));
        let progress = self
            .bridge
            .as_ref()
            .map(|bridge| bridge.progress(media.clone()))
            .map(|feed| pump(feed, cx, apply_progress));
        self.detail = Some(DetailSlot {
            media,
            screen,
            _feed: feed,
            _progress: progress,
            _subscription: subscription,
        });
        if let Some(view) = demo_view {
            if let Some(slot) = &self.detail {
                slot.screen.update(cx, |screen, cx| screen.apply(&view, cx));
            }
            self.show_movie_streams(cx);
        }
    }

    /// A movie's streams show in the panel as soon as its details are in; a series waits
    /// for an episode.
    fn show_movie_streams(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = &self.detail else {
            return;
        };
        let Some((video, title)) = slot.screen.read(cx).movie_streams() else {
            return;
        };
        self.ensure_streams(video, title, cx);
    }

    fn ensure_streams(&mut self, video: VideoRef, title: String, cx: &mut Context<Self>) {
        if self
            .streams
            .as_ref()
            .is_some_and(|slot| slot.video == video)
        {
            return;
        }
        let show_unsupported = self.app_settings.show_unsupported;
        let screen = cx.new(|_| StreamsScreen::new(video.clone(), title.clone(), show_unsupported));
        let names = self.names.clone();
        screen.update(cx, |screen, cx| screen.set_names(names, cx));
        let subscription = cx
            .subscribe(&screen, |this: &mut Self, _screen, action: &Action, cx| {
                this.handle(action.clone(), cx)
            });
        if self.demo {
            let view = demo::streams(&video);
            screen.update(cx, |screen, cx| screen.apply(&view, cx));
        }
        let (explainer, feed) = match &self.bridge {
            Some(bridge) => {
                let feed = bridge.streams(video.clone());
                (Some(feed.explainer()), Some(pump(feed, cx, apply_streams)))
            }
            None => (None, None),
        };
        if self.demo {
            let view = demo::subtitles();
            screen.update(cx, |screen, cx| screen.apply_subtitles(&view, cx));
        }
        let (subtitles_explainer, subtitles) = self.subtitles_feed(video.clone(), cx);
        self.streams = Some(StreamsSlot {
            video,
            title,
            screen,
            explainer,
            _feed: feed,
            subtitles_explainer,
            _subtitles: subtitles,
            _subscription: subscription,
        });
    }

    /// A fresh subtitles query for the panel's Subtitles tab; nothing without an engine.
    fn subtitles_feed(
        &self,
        video: VideoRef,
        cx: &mut Context<Self>,
    ) -> (Option<Explainer>, Option<Task<()>>) {
        match &self.bridge {
            Some(bridge) => {
                let feed = bridge.subtitles(video);
                (
                    Some(feed.explainer()),
                    Some(pump(feed, cx, apply_panel_subtitles)),
                )
            }
            None => (None, None),
        }
    }

    /// "Why?" on the Subtitles tab: the engine's explanation of the subtitles query.
    fn explain_subtitles(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = &self.streams else {
            return;
        };
        let Some(explainer) = &slot.subtitles_explainer else {
            let text = "Demo data: no subtitle addon is installed in demo mode.".to_owned();
            slot.screen
                .update(cx, |screen, cx| screen.subtitles_why_arrived(text, cx));
            return;
        };
        let pending = explainer.explain();
        let screen = slot.screen.downgrade();
        cx.spawn(async move |_this, cx| {
            let text = pending.await;
            let _ = screen.update(cx, |screen, cx| screen.subtitles_why_arrived(text, cx));
        })
        .detach();
    }

    /// Play: the engine prepares the stream, then the bridge hands it to IINA, mpv or the
    /// system default (or the browser for external links). The result shows on the screen.
    fn play(
        &mut self,
        stream: StreamId,
        video: VideoRef,
        subtitle: Option<PickedSubtitle>,
        cx: &mut Context<Self>,
    ) {
        let Some(screen) = self.streams.as_ref().map(|slot| slot.screen.downgrade()) else {
            return;
        };
        let Some(bridge) = &self.bridge else {
            let text = if self.demo {
                "Playing is off in demo mode."
            } else {
                "The engine is not running."
            };
            let _ = screen.update(cx, |screen, cx| screen.played(Err(text.to_owned()), cx));
            return;
        };
        let pending = bridge.prepare(stream, video.clone());
        let ask_external = self.app_settings.ask_external;
        cx.spawn(async move |this, cx| {
            let playback = pending.await;
            // A web page instead of a video: ask first when Settings say so.
            if let Ok(Playback::External(url)) = &playback
                && ask_external
            {
                let url = url.clone();
                let _ = screen.update(cx, |screen, cx| screen.ask_external(url, cx));
                return;
            }
            let result = match playback {
                Ok(playback) => this
                    .update(cx, |root, cx| {
                        root.hand_over(&playback, Some(video), subtitle, cx)
                    })
                    .unwrap_or_else(|_| Err("The window is closed.".to_owned())),
                Err(error) => Err(error),
            };
            // The built-in player says nothing here: its screen is open.
            let result = result.map(|text| text.unwrap_or_else(|| "Playing in Duckly.".to_owned()));
            let _ = screen.update(cx, |screen, cx| screen.played(result, cx));
        })
        .detach();
    }

    /// "Try again": the current detail or streams screen is dropped (which cancels its
    /// query) and built again with a fresh one.
    fn reload(&mut self, cx: &mut Context<Self>) {
        match self.nav.current().clone() {
            Route::Home => {
                if let Some(bridge) = &self.bridge {
                    let feed = bridge.home();
                    self.home_query = Some(feed.query());
                    self.home_feed = Some(pump(feed, cx, apply_home));
                }
                return;
            }
            Route::Search => {
                if let Some(query) = self.search.read(cx).searched() {
                    self.search(query, cx);
                }
                return;
            }
            Route::Downloads => {
                self.downloads_feed = None;
                self.ensure_downloads_feed(cx);
                return;
            }
            Route::Discover => {
                self.discover.update(cx, |screen, cx| screen.reload(cx));
                return;
            }
            Route::Addons | Route::Library | Route::Settings | Route::Player => return,
            Route::Detail(_) => {
                self.detail = None;
                self.streams = None;
            }
        }
        self.sync_screens(cx);
        cx.notify();
    }

    /// "Why?" on the streams screen: the engine's explanation of the live query.
    fn explain(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = &self.streams else {
            return;
        };
        let Some(explainer) = &slot.explainer else {
            let text = "Demo data: one invented addon answered with the streams shown.".to_owned();
            slot.screen
                .update(cx, |screen, cx| screen.why_arrived(text, cx));
            return;
        };
        let pending = explainer.explain();
        let screen = slot.screen.downgrade();
        cx.spawn(async move |_this, cx| {
            let text = pending.await;
            let _ = screen.update(cx, |screen, cx| screen.why_arrived(text, cx));
        })
        .detach();
    }

    /// One text entry of the top bar, underlined in the accent when it is where the user is.
    fn nav_item(&self, route: Route, active: &Route, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = &route == active;
        let label = route.title();
        div()
            .id(label)
            .relative()
            .flex()
            .items_center()
            .h_full()
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if selected {
                theme::text()
            } else {
                theme::muted()
            })
            .cursor_pointer()
            .hover(|style| style.text_color(theme::text()))
            .child(label)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(2.))
                    .bg(if selected {
                        theme::accent()
                    } else {
                        theme::bg_clear()
                    }),
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                // Addons in the top bar also leaves an addon's page for the grid.
                if route == Route::Addons {
                    this.addons.update(cx, |addons, cx| addons.show_grid(cx));
                }
                this.go(route.clone(), cx)
            }))
    }

    /// A round icon button of the top bar (Downloads, Settings), lit when it is where the
    /// user is.
    fn icon_item(
        &self,
        route: Route,
        glyph: Icon,
        active: &Route,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = &route == active;
        div()
            .id(route.title())
            .size(px(40.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when(selected, |item| item.bg(theme::surface_hi()))
            .when(!selected, |item| {
                item.hover(|style| style.bg(theme::surface()))
            })
            .child(icon(
                glyph,
                20.,
                if selected {
                    theme::accent()
                } else {
                    theme::muted()
                },
            ))
            .on_click(cx.listener(move |this, _event, _window, cx| this.go(route.clone(), cx)))
    }

    /// The design's top bar: logo, Home / Library / Addons, the search field in the
    /// middle and Downloads and Settings as icons on the right. On macOS the traffic lights sit at its left end.
    fn top_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let active = self.nav.active_root().clone();
        let (input, lit) = {
            let search = self.search.read(cx);
            let focused = search.focus_handle(cx).is_focused(window);
            (search.input(), focused || search.has_text())
        };
        let left = if cfg!(target_os = "macos") { 96. } else { 48. };
        let mut nav = div().flex().gap_7().h_full();
        for route in [Route::Home, Route::Library, Route::Discover] {
            nav = nav.child(self.nav_item(route, &active, cx));
        }
        let search_box = div()
            .id("search-box")
            .flex()
            .items_center()
            .gap_3()
            // 460 px as designed, narrower when the window is small.
            .flex_1()
            .min_w(px(180.))
            .max_w(px(460.))
            .h(px(40.))
            .px_4()
            .rounded_full()
            .bg(theme::field())
            .border_1()
            .border_color(if lit {
                theme::accent()
            } else {
                theme::border_field()
            })
            .cursor_text()
            .child(icon(Icon::Search, 16., theme::muted()))
            .child(input)
            .child(tag(keys::search_hint()))
            // Clicking the field opens Search, where the results will be.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    if this.nav.current() != &Route::Search {
                        this.go(Route::Search, cx);
                    }
                    this.focus_search(window, cx);
                }),
            );
        div()
            .flex()
            .items_center()
            .gap_10()
            .flex_none()
            .h(px(64.))
            .pl(px(left))
            .pr_12()
            .border_b_1()
            .border_color(theme::border())
            // Dragging the bar moves the window on macOS, whose title bar it replaces.
            // Windows keeps its own title bar, and there a drag area here turns every
            // click on the bar's buttons into a window drag.
            .when(cfg!(target_os = "macos"), |bar| {
                bar.window_control_area(WindowControlArea::Drag)
            })
            .child(logo())
            .child(nav)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .child(search_box),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(self.icon_item(Route::Addons, Icon::Addons, &active, cx))
                    .child(self.icon_item(Route::Downloads, Icon::Downloads, &active, cx))
                    .child(self.icon_item(Route::Settings, Icon::Settings, &active, cx)),
            )
    }

    fn content(&self, cx: &App) -> AnyElement {
        match self.nav.current() {
            Route::Home => screen(&self.home),
            Route::Discover => screen(&self.discover),
            Route::Search => screen(&self.search),
            Route::Library => screen(&self.library),
            Route::Addons => screen(&self.addons),
            Route::Settings => screen(&self.settings),
            Route::Downloads => screen(&self.downloads),
            Route::Player => match &self.player {
                Some(slot) => screen(&slot.screen),
                None => div().into_any_element(),
            },
            Route::Detail(_) => {
                let Some(slot) = &self.detail else {
                    return div().into_any_element();
                };
                let panel = match &self.streams {
                    Some(streams) => screen(&streams.screen),
                    // A series with no episode picked: no panel yet, the page is full width.
                    None if !slot.screen.read(cx).shows_panel() => {
                        return screen(&slot.screen);
                    }
                    None => placeholder_panel(slot.screen.read(cx).panel_hint()).into_any_element(),
                };
                // The panel floats over the right of the detail, whose backdrop shows
                // through it; the detail keeps its text clear of it.
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(screen(&slot.screen))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .bottom_0()
                            .flex()
                            // It slides in from the right edge when the title opens, or
                            // when a series' episode is first picked.
                            .child(motion::slide_in_right(
                                SharedString::from(format!("panel-{}", slot.media.id)),
                                div().flex().child(panel),
                                48.,
                            )),
                    )
                    .into_any_element()
            }
        }
    }
}

/// The Duckly mark (an amber ring and a light bar, drawn with two shapes as in the
/// design's SVG) and the word "duckly".
fn logo() -> Div {
    let mark = div()
        .relative()
        .size(px(26.))
        .flex_none()
        .child(
            div()
                .absolute()
                .left(px(2.))
                .top(px(8.))
                .size(px(15.))
                .rounded_full()
                .border_4()
                .border_color(theme::accent()),
        )
        .child(
            div()
                .absolute()
                .left(px(18.5))
                .top(px(3.))
                .w(px(4.))
                .h(px(20.))
                .rounded_full()
                .bg(theme::text()),
        );
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .child(mark)
        .child(
            div()
                .text_size(px(22.))
                .line_height(px(24.))
                .font_weight(FontWeight::BOLD)
                .child("duckly"),
        )
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Frames the player no longer shows, and posters that left the cache, leave the
        // GPU's atlas.
        let mut retired: Vec<Arc<RenderImage>> =
            self.retired_frames.borrow_mut().drain(..).collect();
        retired.extend(
            self.posters
                .update(cx, |posters, _cx| posters.take_retired()),
        );
        for image in retired {
            // An image that was never drawn is not in the atlas; nothing to free.
            let _ = window.drop_image(image);
        }
        if self.focus_player {
            self.focus_player = false;
            self.fullscreen_before
                .get_or_insert(crate::fullscreen::is_on(window));
            // The player's keys arrive through the root's key handler.
            self.focus.focus(window, cx);
        }
        if self.leave_player {
            self.leave_player = false;
            if self.fullscreen_before.take() == Some(false) && crate::fullscreen::is_on(window) {
                crate::fullscreen::toggle(window);
            }
        }
        let playing = self.nav.current() == &Route::Player;
        let banner = self.engine_error.as_ref().map(|error| {
            div().px_12().pt_4().child(notice(
                format!("The engine is not running: {error}"),
                theme::danger(),
            ))
        });
        let toasts = self.toast_stack(cx);
        // The player has the whole window.
        let top_bar = (!playing).then(|| self.top_bar(window, cx));
        let content = self.content(cx);
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.go(Route::Search, cx);
                this.focus_search(window, cx);
            }))
            // Esc leaves full screen first when the player is open.
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if this.nav.current() == &Route::Player && crate::fullscreen::is_on(window) {
                    crate::fullscreen::toggle(window);
                } else {
                    // On an addon's page Esc goes back to the grid first.
                    let left_page = this.nav.current() == &Route::Addons
                        && this.addons.update(cx, |addons, cx| addons.show_grid(cx));
                    if !left_page {
                        this.back(cx);
                    }
                }
            }))
            .on_key_down(cx.listener(Self::player_key))
            .on_action(cx.listener(|this, _: &Refresh, _window, cx| this.reload(cx)))
            // The mouse's side "back" button.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _event, _window, cx| this.back(cx)),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::bg())
            .child(background())
            .font_family(theme::SANS)
            .text_color(theme::text())
            .text_size(px(14.))
            .children(top_bar)
            .children(banner.filter(|_| !playing))
            // Each screen fades in and settles the last few pixels as it opens.
            .child(motion::rise_in(
                route_key(self.nav.current()),
                div().flex().flex_col().flex_1().min_h_0().child(content),
                if playing { 0. } else { 8. },
                motion::SMOOTH,
            ))
            .child(toasts)
    }
}

/// The id the screen transition runs under: a new one for each screen, and for each
/// title on the detail screen.
fn route_key(route: &Route) -> SharedString {
    match route {
        Route::Home => "route-home".into(),
        Route::Search => "route-search".into(),
        Route::Library => "route-library".into(),
        Route::Addons => "route-addons".into(),
        Route::Downloads => "route-downloads".into(),
        Route::Settings => "route-settings".into(),
        Route::Discover => "route-discover".into(),
        Route::Player => "route-player".into(),
        Route::Detail(media) => format!("route-detail-{}", media.id).into(),
    }
}

/// The window's background over its dark colour: a faint warm glow from the top left
/// and a fainter cool one from the bottom right, in the manner of Stremio's, quiet
/// enough to stay behind posters and text.
fn background() -> Div {
    let layer = || div().absolute().top_0().left_0().size_full();
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(layer().bg(linear_gradient(
            135.,
            linear_color_stop(theme::glow_warm(), 0.0),
            linear_color_stop(theme::bg_clear(), 0.55),
        )))
        .child(layer().bg(linear_gradient(
            315.,
            linear_color_stop(theme::glow_cool(), 0.0),
            linear_color_stop(theme::bg_clear(), 0.6),
        )))
}

/// Language tags as the built-in player takes them.
fn tags(langs: &[LangTag]) -> Vec<String> {
    langs.iter().map(|tag| tag.as_str().to_owned()).collect()
}

/// A frame from the built-in player as an image GPUI can draw (the bytes are already in
/// GPUI's order, blue-green-red-alpha), with its size.
fn frame_image(frame: VideoFrame) -> Option<(Arc<RenderImage>, u32, u32)> {
    let (width, height) = (frame.width, frame.height);
    let buffer = image::RgbaImage::from_raw(width, height, frame.bgra)?;
    let image = RenderImage::new(vec![image::Frame::new(buffer)]);
    Some((Arc::new(image), width, height))
}

/// A screen entity as an element of the root.
fn screen<V: Render>(entity: &Entity<V>) -> AnyElement {
    entity.clone().into_any_element()
}

/// Runs a GPUI task that hands every view of `feed` to `apply`. Dropping the task drops the
/// feed, which ends the bridge forwarder and cancels the engine query.
fn pump(
    mut feed: ViewFeed,
    cx: &mut Context<Root>,
    apply: fn(&mut Root, &View, &mut Context<Root>),
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(view) = feed.next().await {
            if this.update(cx, |root, cx| apply(root, &view, cx)).is_err() {
                break;
            }
        }
    })
}

fn apply_addons(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    let View::Addons(addons) = view else {
        return;
    };
    root.addons
        .update(cx, |screen, cx| screen.apply(addons, cx));
    root.discover
        .update(cx, |screen, cx| screen.set_addons(addons, cx));
    root.set_names(names_of(addons), cx);
    if !root.started {
        root.started = true;
        let untouched = root.nav.current() == &Route::Addons && !root.nav.can_back();
        if untouched && !addons.providers.is_empty() {
            root.go(Route::Home, cx);
        }
    }
}

/// Addon names by id, for status lines.
fn names_of(addons: &AddonsView) -> BTreeMap<ProviderId, String> {
    addons
        .providers
        .iter()
        .map(|addon| (addon.id.clone(), addon.name.clone()))
        .collect()
}

fn apply_discover(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let View::Shelf(shelf) = view {
        root.discover
            .update(cx, |screen, cx| screen.apply(shelf, cx));
    }
}

fn apply_streams(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let (View::Streams(streams), Some(slot)) = (view, &root.streams) {
        slot.screen
            .update(cx, |screen, cx| screen.apply(streams, cx));
    }
    root.try_autoplay(cx);
}

fn apply_library(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    let View::Library(items) = view else {
        return;
    };
    root.library_titles = items.items.iter().map(|item| item.media.clone()).collect();
    let cards = library::saved(items);
    let known = known_posters(cards.iter().map(|card| (&card.media, &card.poster)));
    root.downloads
        .update(cx, |screen, cx| screen.set_library_posters(known, cx));
    root.library
        .update(cx, |screen, cx| screen.set_saved(cards, cx));
    if let Some(slot) = &root.detail {
        let saved = root.library_titles.contains(&slot.media);
        slot.screen
            .update(cx, |screen, cx| screen.set_in_library(saved, cx));
    }
}

fn apply_preferences(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let View::Preferences(prefs) = view {
        let prefs = prefs.clone();
        root.preferences = Some(prefs.clone());
        root.settings
            .update(cx, |screen, cx| screen.preferences_arrived(prefs, cx));
    }
}

/// Subtitles the addons found for the panel's video: its Subtitles tab.
fn apply_panel_subtitles(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let (View::Subtitles(subtitles), Some(slot)) = (view, &root.streams) {
        slot.screen
            .update(cx, |screen, cx| screen.apply_subtitles(subtitles, cx));
    }
}

/// Subtitles the addons found for the playing video: added to it as they come.
fn apply_player_subtitles(root: &mut Root, view: &View, _cx: &mut Context<Root>) {
    if let (View::Subtitles(subtitles), Some(slot)) = (view, &root.player) {
        slot.session.add_subtitles(&subtitles.items, &root.names);
    }
}

/// Titles with a poster, for the Downloads screen to show.
fn known_posters<'a>(
    titles: impl Iterator<Item = (&'a MediaRef, &'a Option<Url>)>,
) -> Vec<(MediaRef, Url)> {
    titles
        .filter_map(|(media, poster)| Some((media.clone(), poster.clone()?)))
        .collect()
}

fn apply_continue(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let View::Continue(items) = view {
        let cards = library::cards(items);
        let known = known_posters(cards.iter().map(|card| (&card.media, &card.poster)));
        root.downloads
            .update(cx, |screen, cx| screen.set_continue_posters(known, cx));
        root.home
            .update(cx, |screen, cx| screen.set_continue(cards.clone(), cx));
        root.library
            .update(cx, |screen, cx| screen.set_continue(cards, cx));
    }
}

fn apply_search(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let View::Search(search) = view {
        root.search
            .update(cx, |screen, cx| screen.apply(search, cx));
    }
}

fn apply_home(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let View::Home(home) = view {
        root.home.update(cx, |screen, cx| screen.apply(home, cx));
    }
}

fn apply_progress(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    if let (View::Progress(progress), Some(slot)) = (view, &root.detail) {
        slot.screen
            .update(cx, |screen, cx| screen.apply_progress(progress, cx));
    }
}

fn apply_meta(root: &mut Root, view: &View, cx: &mut Context<Root>) {
    let View::Meta(meta) = view else {
        return;
    };
    if let Some(slot) = &root.detail {
        slot.screen.update(cx, |screen, cx| screen.apply(meta, cx));
    }
    root.show_movie_streams(cx);
}
