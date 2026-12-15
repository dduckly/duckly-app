//! GPUI view of the detail screen, the design's "Title detail": the backdrop fills the
//! whole screen, with the title, facts, description and credits over its lower left
//! corner, then seasons and episodes for a series. The streams panel is the streams
//! screen; the root lays it over the right side, so the backdrop shows through it, and
//! this screen keeps its text clear of it.

use std::collections::BTreeMap;
use std::sync::Arc;

use duckly::model::{MediaRef, ProviderId};
use duckly::protocol::{Command, MetaView};
use gpui::{
    Context, Div, Entity, EventEmitter, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    Pixels, Point, Render, RenderImage, ScrollHandle, Stateful, Subscription, Window, anchored,
    deferred, div, linear_color_stop, linear_gradient, prelude::*, px,
};

use super::model::{DetailModel, Details, EPISODES_STEP, Episode, Msg, State, Watch};
use crate::action::Action;
use crate::posters::Posters;
use crate::theme;
use crate::widgets::button::{Kind, button, icon_button, pill, tag};
use crate::widgets::icon::{Icon, icon};
use crate::widgets::layout::{on_baseline, title_line};
use crate::widgets::motion;
use crate::widgets::notice::notice;
use crate::widgets::poster;
use crate::widgets::skeleton;
use crate::widgets::status_list::status_list;

/// Least height of the area where the title sits at the bottom; it fills the window
/// when the window is taller.
const HERO_HEIGHT: f32 = 600.0;

/// Room kept on the right for the streams panel: its width, its margin and a gap.
const PANEL_SPACE: f32 = crate::screens::streams::PANEL_WIDTH + 16.0 + 48.0;

/// Height of the root's top bar, which sits above this screen.
const TOP_BAR: f32 = 64.0;

/// The detail screen entity for one title.
pub struct DetailScreen {
    model: DetailModel,
    /// Scroll position, to draw more episodes near the bottom.
    page_scroll: ScrollHandle,
    /// Poster and backdrop images, shared by the screens.
    posters: Entity<Posters>,
    /// The title shown, for the library button.
    media: MediaRef,
    /// Saved in the library; `None` without an engine (the button is off).
    in_library: Option<bool>,
    /// The right-click menu of an episode: its index and where the click was.
    episode_menu: Option<(usize, Point<Pixels>)>,
    _posters_changed: Subscription,
}

impl DetailScreen {
    /// A screen for `media` waiting for the engine, drawing its images from `posters`.
    pub fn new(media: MediaRef, posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        Self {
            model: DetailModel::default(),
            page_scroll: ScrollHandle::new(),
            posters,
            media,
            in_library: None,
            episode_menu: None,
            _posters_changed: posters_changed,
        }
    }

    /// Whether the title is in the library, from the engine's library view.
    pub fn set_in_library(&mut self, saved: bool, cx: &mut Context<Self>) {
        if self.in_library != Some(saved) {
            self.in_library = Some(saved);
            cx.notify();
        }
    }

    /// "+ Add to library" / "In library": asks the engine, shows the change at once.
    fn toggle_library(&mut self, cx: &mut Context<Self>) {
        let Some(saved) = self.in_library else {
            return;
        };
        let command = if saved {
            Command::LibraryRemove(self.media.clone())
        } else {
            Command::LibraryAdd(self.media.clone())
        };
        self.in_library = Some(!saved);
        cx.emit(Action::Dispatch(command));
        cx.notify();
    }

    /// Scrolled: near the bottom, draw the next episodes.
    fn page_scrolled(&mut self, cx: &mut Context<Self>) {
        if self.model.hidden_episodes() == 0 {
            return;
        }
        let offset = self.page_scroll.offset();
        let max = self.page_scroll.max_offset();
        if max.y + offset.y <= px(600.) {
            self.model.update(Msg::MoreEpisodes);
            cx.notify();
        }
    }

    /// Which addon is called what, for status lines.
    pub fn set_names(&mut self, names: BTreeMap<ProviderId, String>, cx: &mut Context<Self>) {
        self.model.set_names(names);
        cx.notify();
    }

    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &MetaView, cx: &mut Context<Self>) {
        self.model.apply(view);
        cx.notify();
    }

    /// What of the title was watched, from the engine.
    pub fn apply_progress(
        &mut self,
        view: &duckly::protocol::ProgressView,
        cx: &mut Context<Self>,
    ) {
        if self.model.apply_progress(view) {
            cx.notify();
        }
    }

    /// The episode after `video`, for the player's "Next episode".
    pub fn next_after(&self, video: &duckly::model::VideoRef) -> Option<super::NextEpisode> {
        self.model.next_after(video)
    }

    /// Marks `video` as the episode whose streams the panel shows.
    pub fn select_episode(&mut self, video: duckly::model::VideoRef, cx: &mut Context<Self>) {
        self.model.select(video);
        cx.notify();
    }

    /// The movie's video and title once loaded, for the streams panel.
    pub fn movie_streams(&self) -> Option<(duckly::model::VideoRef, String)> {
        self.model.movie_streams()
    }

    /// False for a series while no episode is picked: the streams panel stays away and
    /// the page takes the whole width.
    pub fn shows_panel(&self) -> bool {
        !self.model.waits_for_episode()
    }

    /// What the streams panel says while it has no streams to show.
    pub fn panel_hint(&self) -> &'static str {
        match self.model.state() {
            State::Loading => "Streams are asked for once the details are in.",
            State::Failed(_) => "Without details there is nothing to ask streams for.",
            State::Ready(_) if self.model.movie_streams().is_some() => "Asking for streams…",
            State::Ready(_) => "Pick an episode to see its streams.",
        }
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }
}

impl EventEmitter<Action> for DetailScreen {}

impl Render for DetailScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = window.viewport_size().height - px(TOP_BAR);
        let hero_height = if room > px(HERO_HEIGHT) {
            room
        } else {
            px(HERO_HEIGHT)
        };
        let mut backdrop = None;
        let page = div()
            .id("detail")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .on_scroll(cx.listener(|this, _event, _window, cx| this.page_scrolled(cx)))
            .flex()
            .flex_col();
        let page = match self.model.state() {
            State::Loading => page
                .child(div().pt_10().child(back_link(cx)).px_12())
                .child(skeleton::hero("detail-sk"))
                .child(padded(status_list(self.model.statuses()))),
            State::Failed(text) => page
                .child(div().pt_10().px_12().child(back_link(cx)))
                .child(padded(notice(
                    format!("Could not load the details: {text}"),
                    theme::danger(),
                )))
                .children(
                    self.model
                        .hint()
                        .map(|hint| padded(notice(hint, theme::text()))),
                )
                .child(padded(div().child(
                    button("retry", "Try again", Kind::Ghost).on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::Retry, cx)),
                    ),
                )))
                .child(padded(status_list(self.model.statuses()))),
            State::Ready(details) => {
                // The background, or the poster when the addon sent no background.
                let url = details
                    .background
                    .clone()
                    .or_else(|| details.poster.clone());
                if let Some(url) = url.clone() {
                    self.posters
                        .update(cx, |posters, cx| posters.want(vec![url], cx));
                }
                // The stills of the episodes on screen come with it.
                let episodes_shown = self.model.visible_episodes();
                let wanted: Vec<_> = url
                    .iter()
                    .cloned()
                    .chain(episodes_shown.iter().filter_map(|e| e.thumbnail.clone()))
                    .collect();
                if !wanted.is_empty() {
                    self.posters
                        .update(cx, |posters, cx| posters.want(wanted, cx));
                }
                let posters = self.posters.read(cx);
                backdrop = url.as_ref().and_then(|url| posters.get(url));
                let stills: Vec<_> = episodes_shown
                    .iter()
                    .map(|e| e.thumbnail.as_ref().and_then(|url| posters.get(url)))
                    .collect();
                let room = if self.shows_panel() {
                    PANEL_SPACE
                } else {
                    48.0
                };
                let movie_watch = details.movie.as_ref().map(|video| self.model.watch(video));
                // The title and its facts settle into place as the details arrive.
                page.child(motion::rise_in(
                    "hero",
                    hero(details, hero_height, self.in_library, movie_watch, room, cx),
                    16.,
                    motion::SMOOTH,
                ))
                .child(episodes(&self.model, self.episode_menu, stills, room, cx))
            }
        };
        // The backdrop and its fades stay put behind the page, under the panel too.
        div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(theme::placeholder_low())
            .children(backdrop.map(poster::backdrop))
            .children(fades())
            .child(page)
    }
}

fn padded(inner: Div) -> Div {
    div().px_12().pt_5().child(inner)
}

fn back_link(cx: &mut Context<DetailScreen>) -> Stateful<Div> {
    div()
        .id("detail-back")
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(14.))
        .text_color(theme::muted())
        .cursor_pointer()
        .hover(|style| style.text_color(theme::text()))
        .child(icon(Icon::Back, 14., theme::muted()))
        .child("Back")
        .on_click(cx.listener(|_this, _event, _window, cx| cx.emit(Action::Back)))
}

/// Fades that keep the text readable over any image: dark on the left, dark at the
/// bottom, as the design's two gradients do.
fn fades() -> [Div; 2] {
    [
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(linear_gradient(
                90.,
                linear_color_stop(theme::bg_alpha(0.95), 0.28),
                linear_color_stop(theme::bg_alpha(0.12), 0.9),
            )),
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(linear_gradient(
                0.,
                linear_color_stop(theme::bg(), 0.0),
                linear_color_stop(theme::bg_clear(), 0.4),
            )),
    ]
}

fn hero(
    details: &Details,
    height: gpui::Pixels,
    in_library: Option<bool>,
    movie_watch: Option<Watch>,
    room: f32,
    cx: &mut Context<DetailScreen>,
) -> Div {
    // A movie can be marked watched (or not) here; an episode in its row.
    let watched = movie_watch.map(|watch| {
        let control = if watch.is_watched() {
            icon_button("movie-watched", Icon::Check, "Watched", Kind::Ghost)
        } else {
            button("movie-watched", "Mark as watched", Kind::Ghost)
        };
        control.h(px(44.)).on_click(
            cx.listener(|this, _event, _window, cx| this.send(Msg::ToggleMovieWatched, cx)),
        )
    });
    let library = match in_library {
        None => button("library", "+ Add to library", Kind::Disabled),
        // An icon, not "✓": some fonts draw that character as an emoji.
        Some(true) => icon_button("library", Icon::Check, "In library", Kind::Ghost)
            .on_click(cx.listener(|this, _event, _window, cx| this.toggle_library(cx))),
        Some(false) => button("library", "+ Add to library", Kind::Ghost)
            .on_click(cx.listener(|this, _event, _window, cx| this.toggle_library(cx))),
    };
    let mut facts = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_3p5()
        .text_size(px(15.))
        .text_color(theme::secondary());
    if let Some(rating) = &details.rating {
        facts = facts.child(
            div()
                .text_color(theme::accent())
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("★ {rating}")),
        );
    }
    for fact in &details.facts {
        facts = facts.child(fact.clone());
    }
    if !details.genres.is_empty() {
        facts = facts.child(details.genres.join(" · "));
    }
    let description = details.description.as_ref().map(|text| {
        div()
            .max_w(px(560.))
            .text_size(px(17.))
            .line_height(px(26.))
            .text_color(theme::secondary())
            .child(text.clone())
    });
    let credits = div()
        .flex()
        .flex_col()
        .gap_1()
        .text_size(px(14.))
        .text_color(theme::muted())
        .children(credit("Directed by", &details.directors, 2))
        .children(credit("Starring", &details.cast, 4));
    let hero = div()
        .relative()
        .flex()
        .flex_col()
        .justify_end()
        .gap(px(22.))
        .min_h(height)
        .pl_12()
        .pr(px(room))
        .pt_10()
        .pb_12();
    hero.child(div().relative().child(back_link(cx)))
        .child(
            div()
                .relative()
                .text_size(px(72.))
                .line_height(px(72.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(details.title.clone()),
        )
        .child(facts.relative())
        .children(description.map(|text| text.relative()))
        .child(credits.relative())
        .child(
            div()
                .relative()
                .flex()
                .gap_2p5()
                .pt_1p5()
                .child(library.h(px(44.)))
                .children(watched)
                .children(details.trailer.clone().map(|url| {
                    button("trailer", "Trailer", Kind::Ghost)
                        .h(px(44.))
                        .on_click(cx.listener(move |_this, _event, _window, cx| {
                            cx.emit(Action::OpenLink(url.clone()))
                        }))
                })),
        )
        .child(
            div()
                .relative()
                .flex()
                .gap_1()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child("Metadata from")
                .child(
                    div()
                        .text_color(theme::text_soft())
                        .child(details.source.clone()),
                ),
        )
}

/// "Directed by A, B" with the names brighter than the label; at most `limit` names.
fn credit(label: &'static str, names: &[String], limit: usize) -> Option<Div> {
    if names.is_empty() {
        return None;
    }
    let shown: Vec<&str> = names.iter().take(limit).map(String::as_str).collect();
    Some(
        div()
            .flex()
            .gap_1()
            .child(label)
            .child(div().text_color(theme::text_soft()).child(shown.join(", "))),
    )
}

/// Seasons and episodes; `stills` holds the image of each visible episode, when it has
/// arrived; `room` is kept free on the right for the streams panel.
fn episodes(
    model: &DetailModel,
    menu: Option<(usize, Point<Pixels>)>,
    stills: Vec<Option<Arc<RenderImage>>>,
    room: f32,
    cx: &mut Context<DetailScreen>,
) -> Div {
    let mut body = div()
        .flex()
        .flex_col()
        .gap_6()
        .pl_12()
        .pr(px(room))
        .pt_8()
        .pb_12();
    let seasons = model.seasons();
    if seasons.is_empty() {
        return body;
    }
    let selected = model.selected_season();
    let season_watched = model.season_watched();
    let mark_season =
        button(
            "mark-season",
            if season_watched {
                "Mark season as unwatched"
            } else {
                "Mark season as watched"
            },
            Kind::Ghost,
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            this.send(Msg::MarkSeason(!season_watched), cx)
        }));
    let up_next = model.up_next().map(|episode| episode.video.clone());
    let mut pills = div().flex().flex_wrap().gap_2();
    for (index, season) in seasons.iter().copied().enumerate() {
        pills = pills.child(
            pill(
                ("season", index),
                season_label(season),
                Some(season) == selected,
                false,
            )
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.send(Msg::SelectSeason(season), cx)
            })),
        );
    }
    // One list per season, so another season's episodes come in afresh, one after
    // another; episodes added by "Show more" come in the same way.
    let mut list = div()
        .id(("season-episodes", selected.unwrap_or(0)))
        .flex()
        .flex_col()
        .gap_2();
    for (index, episode) in model.visible_episodes().into_iter().enumerate() {
        let chosen = model.is_selected(episode);
        let still = stills.get(index).cloned().flatten();
        let watch = model.watch(&episode.video);
        let next = up_next.as_ref() == Some(&episode.video);
        let row =
            episode_row(index, episode, chosen, watch, next, still)
                .children(watch.is_watched().then(watched_mark))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.send(Msg::OpenEpisode(index), cx)
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |_this, event: &MouseDownEvent, window, cx| {
                        let position = event.position;
                        // After the open menu's "pressed outside" has closed it.
                        cx.defer_in(window, move |this, _window, cx| {
                            this.episode_menu = Some((index, position));
                            cx.notify();
                        });
                    }),
                );
        let step = index % EPISODES_STEP;
        list = list.child(motion::rise_in_nth(("episode-in", index), row, step));
    }
    if let Some((index, position)) = menu {
        let watched = model
            .visible_episodes()
            .get(index)
            .is_some_and(|e| model.watch(&e.video).is_watched());
        list = list.child(episode_menu(index, position, watched, cx));
    }
    let hidden = model.hidden_episodes();
    if hidden > 0 {
        list = list.child(
            div().pt_2().child(
                button(
                    "more-episodes",
                    format!("Show {hidden} more episodes"),
                    Kind::Ghost,
                )
                .on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::MoreEpisodes, cx)),
                ),
            ),
        );
    }
    body = body
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(title_line(24.)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Episodes"),
                )
                .child(
                    on_baseline(div(), 24., title_line(24.), 13.)
                        .text_color(theme::muted())
                        .child("Pick one to see its streams"),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(pills.flex_1().min_w_0())
                .child(mark_season.flex_none()),
        )
        .child(list);
    body
}

fn season_label(season: u32) -> String {
    if season == 0 {
        "Specials".to_owned()
    } else {
        format!("Season {season}")
    }
}

/// One episode: its still (or its number while there is none), number and title, and
/// its description.
fn episode_row(
    index: usize,
    episode: &Episode,
    chosen: bool,
    watch: Watch,
    up_next: bool,
    still: Option<Arc<RenderImage>>,
) -> Stateful<Div> {
    let number = episode
        .episode
        .map_or_else(|| "–".to_owned(), |number| format!("E{number}"));
    // A watched episode's still fades; a started one shows how far along it is.
    let picture = div()
        .relative()
        .flex_none()
        .child(
            poster::still(160., 90., &number, still).when(watch.is_watched(), |s| s.opacity(0.45)),
        )
        .when_some(started(watch), |frame, percent| {
            frame.child(
                div()
                    .absolute()
                    .left(px(6.))
                    .right(px(6.))
                    .bottom(px(6.))
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(theme::scrim())
                    .child(
                        div()
                            .h_full()
                            .rounded(px(2.))
                            .bg(theme::accent())
                            .w(gpui::relative(f32::from(percent) / 100.)),
                    ),
            )
        });
    div()
        .id(("episode", index))
        .flex()
        .items_start()
        .gap_4()
        .p_2p5()
        .rounded(px(12.))
        .border_1()
        .cursor_pointer()
        .when(chosen, |row| {
            row.bg(theme::accent_soft())
                .border_color(theme::accent_line())
        })
        .when(!chosen, |row| {
            row.bg(theme::field())
                .border_color(theme::field())
                .hover(|style| style.bg(theme::surface_hi()))
        })
        .child(picture)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .pt_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(tag(number))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .when(watch.is_watched(), |title| title.text_color(theme::muted()))
                                .child(episode.title.clone()),
                        )
                        .when(up_next, |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::accent())
                                    .child("Up next"),
                            )
                        }),
                )
                .children(episode.overview.as_ref().map(|text| {
                    div()
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_color(theme::muted())
                        .line_clamp(3)
                        .child(text.clone())
                })),
        )
}

/// How far a started episode is, for its bar; a started one of unknown length shows a
/// sliver.
fn started(watch: Watch) -> Option<u8> {
    match watch {
        Watch::Started(percent) => Some(percent.unwrap_or(3)),
        Watch::New | Watch::Watched => None,
    }
}

/// The quiet mark at the end of a watched episode's row; marking is in its right-click
/// menu.
fn watched_mark() -> Div {
    div()
        .flex_none()
        .self_center()
        .mr_4()
        .child(icon(Icon::Check, 18., theme::muted()))
}

/// An episode's right-click menu, where the click was: mark it watched or not.
fn episode_menu(
    index: usize,
    position: Point<Pixels>,
    watched: bool,
    cx: &mut Context<DetailScreen>,
) -> gpui::AnyElement {
    let label = if watched {
        "Mark as unwatched"
    } else {
        "Mark as watched"
    };
    deferred(
        anchored().position(position).snap_to_window().child(
            div()
                .on_mouse_down_out(cx.listener(|this, _event, _window, cx| {
                    this.episode_menu = None;
                    cx.notify();
                }))
                .occlude()
                .min_w(px(180.))
                .flex()
                .flex_col()
                .p_1p5()
                .rounded(px(12.))
                .bg(theme::bg_alpha(0.97))
                .border_1()
                .border_color(theme::white(0.1))
                .shadow_lg()
                .child(
                    div()
                        .id(("episode-menu", index))
                        .flex()
                        .items_center()
                        .h(px(32.))
                        .px_3()
                        .rounded(px(8.))
                        .text_size(px(13.))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme::white(0.08)))
                        .child(label)
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            cx.stop_propagation();
                            this.episode_menu = None;
                            this.send(Msg::ToggleWatched(index), cx)
                        })),
                ),
        ),
    )
    .with_priority(1)
    .into_any_element()
}
