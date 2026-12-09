//! GPUI view of the built-in player (decision 012): the video over the whole window, the
//! title and Back on top, the seek bar and buttons below, and a side panel for audio and
//! subtitle tracks. The controls fade away while the video plays and come back when the
//! mouse moves.
//!
//! Frames arrive as images built from the player's pixels (never from a URL). Each new
//! frame retires the one before; the root removes retired frames from the GPU's atlas.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Bounds, Context, Corners, Div, EventEmitter, FontWeight, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, RenderImage,
    Stateful, Task, Window, WindowControlArea, canvas, div, point, prelude::*, px, relative, rgb,
    rgba, size,
};

use super::model::{self, Ending, KeyCommand, Msg, PlayerModel, Track, TrackKind};
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::icon::{Icon, icon, spinner};
use crate::widgets::layout::section_label;

/// The controls hide after this long without the mouse moving, while the video plays.
const HIDE_AFTER: Duration = Duration::from_secs(3);

/// Frames the player no longer shows, for the root to free in the GPU's atlas.
pub type Retired = Rc<RefCell<Vec<Arc<RenderImage>>>>;

/// Which bar the mouse is dragging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drag {
    Seek,
    Volume,
}

/// The frame on screen and its size in pixels.
struct Picture {
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
    /// It was drawn, so GPUI's atlas holds a copy that must be freed when it goes. A frame
    /// never drawn (the window was hidden, or frames came faster than redraws) is simply
    /// dropped, so a hidden window does not pile frames up.
    painted: Rc<Cell<bool>>,
}

impl Picture {
    /// Hands the frame to `retired` when the atlas holds it; drops it otherwise.
    fn retire(self, retired: &Retired) {
        if self.painted.get() {
            retired.borrow_mut().push(self.image);
        }
    }
}

/// Where a bar was drawn last, to turn a mouse position into a fraction of it.
type BarBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

/// The player screen entity.
pub struct PlayerScreen {
    model: PlayerModel,
    picture: Option<Picture>,
    retired: Retired,
    seek_bar: BarBounds,
    volume_bar: BarBounds,
    drag: Option<Drag>,
    /// Hides the controls after `HIDE_AFTER`; replaced (so cancelled) by every move.
    hide: Option<Task<()>>,
}

impl EventEmitter<Action> for PlayerScreen {}

impl PlayerScreen {
    /// A player for `title`. Old frames go to `retired`.
    pub fn new(title: String, retired: Retired, cx: &mut Context<Self>) -> Self {
        let mut screen = Self {
            model: PlayerModel::new(title),
            picture: None,
            retired,
            seek_bar: Rc::default(),
            volume_bar: Rc::default(),
            drag: None,
            hide: None,
        };
        screen.poke(cx);
        screen
    }

    /// A new frame from the player.
    pub fn show_frame(
        &mut self,
        image: Arc<RenderImage>,
        width: u32,
        height: u32,
        cx: &mut Context<Self>,
    ) {
        let picture = Picture {
            image,
            width: width as f32,
            height: height as f32,
            painted: Rc::default(),
        };
        match self.picture.replace(picture) {
            Some(old) => old.retire(&self.retired),
            // The first frame: the controls may hide from now on, so their timer starts
            // again (it may have run out while the stream was still opening).
            None => {
                self.model.update(Msg::FirstFrame);
                self.poke(cx);
            }
        }
        cx.notify();
    }

    /// News from the player.
    pub fn receive(&mut self, msg: Msg, cx: &mut Context<Self>) {
        self.send(msg, cx);
    }

    /// A key pressed while the player is open (the root forwards them).
    pub fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        // Shortcuts with modifiers belong to the app (⌘Q, ⌘K, …).
        if modifiers.platform || modifiers.control || modifiers.alt {
            return;
        }
        match model::key(&keystroke.key) {
            Some(KeyCommand::Fullscreen) => window.toggle_fullscreen(),
            Some(KeyCommand::Msg(msg)) => {
                self.send(msg, cx);
                self.poke(cx);
            }
            None => {}
        }
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }

    /// The user did something: show the controls, and hide them again later.
    fn poke(&mut self, cx: &mut Context<Self>) {
        if !self.model.controls_visible() {
            self.model.update(Msg::Activity);
            cx.notify();
        }
        let timer = cx.background_executor().timer(HIDE_AFTER);
        self.hide = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |screen, cx| {
                screen.model.update(Msg::Idle);
                cx.notify();
            });
        }));
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take() == Some(Drag::Seek) {
            self.send(Msg::ScrubEnd, cx);
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        match self.drag {
            Some(drag) if event.pressed_button == Some(MouseButton::Left) => {
                let msg = match drag {
                    Drag::Seek => Msg::ScrubMove(fraction_at(&self.seek_bar, event.position)),
                    Drag::Volume => Msg::VolumeAt(fraction_at(&self.volume_bar, event.position)),
                };
                self.send(msg, cx);
            }
            // The button was let go outside the window.
            Some(_) => self.end_drag(cx),
            None => {}
        }
        self.poke(cx);
    }

    /// Title and Back. On macOS it starts after the traffic lights, which stay visible.
    fn top(&self, fullscreen: bool, cx: &mut Context<Self>) -> Div {
        let left = if cfg!(target_os = "macos") && !fullscreen {
            96.
        } else {
            24.
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(64.))
            .pl(px(left))
            .pr_6()
            .flex()
            .items_center()
            .gap_3()
            .bg(theme::bg_alpha(0.6))
            .occlude()
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .window_control_area(WindowControlArea::Drag)
            .child(
                round("player-back", Icon::Back, 22., false).on_click(cx.listener(
                    |this, _event, window, cx| {
                        if window.is_fullscreen() {
                            window.toggle_fullscreen();
                        }
                        this.send(Msg::Close, cx);
                    },
                )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.model.title().to_owned()),
            )
    }

    /// The seek bar, then play, ±10 s, volume, time, tracks and full screen.
    fn bottom(&self, fullscreen: bool, cx: &mut Context<Self>) -> Div {
        let play = if self.model.paused() {
            Icon::Play
        } else {
            Icon::Pause
        };
        let speaker = if self.model.silent() {
            Icon::Muted
        } else {
            Icon::Volume
        };
        let buttons =
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(round("player-play", play, 24., false).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::TogglePause, cx)),
                ))
                .child(
                    round("player-back10", Icon::Rewind, 20., false).on_click(cx.listener(
                        |this, _event, _window, cx| this.send(Msg::SeekBy(-model::SEEK_STEP), cx),
                    )),
                )
                .child(
                    round("player-fwd10", Icon::Forward, 20., false).on_click(cx.listener(
                        |this, _event, _window, cx| this.send(Msg::SeekBy(model::SEEK_STEP), cx),
                    )),
                )
                .child(round("player-mute", speaker, 20., false).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ToggleMute, cx)),
                ))
                .child(self.volume(cx))
                .child(
                    div()
                        .ml_4()
                        .font_family(theme::MONO)
                        .text_size(px(13.))
                        .text_color(theme::secondary())
                        .child(self.model.time_text()),
                )
                .child(div().flex_1())
                .child(
                    round(
                        "player-tracks",
                        Icon::Subtitles,
                        20.,
                        self.model.panel_open(),
                    )
                    .on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::TogglePanel, cx)),
                    ),
                )
                .child(
                    round(
                        "player-fullscreen",
                        if fullscreen {
                            Icon::ExitFullscreen
                        } else {
                            Icon::Fullscreen
                        },
                        20.,
                        false,
                    )
                    .on_click(cx.listener(|_this, _event, window, _cx| window.toggle_fullscreen())),
                );
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .flex_col()
            .gap_2()
            .px_6()
            .pt_4()
            .pb_5()
            .bg(theme::bg_alpha(0.72))
            // The controls block the mouse from the picture, so dragging a bar over them
            // is followed here as well as on the whole screen.
            .occlude()
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| this.end_drag(cx)),
            )
            .child(self.seek(cx))
            .child(buttons)
    }

    fn seek(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let progress = self.model.progress();
        bar("player-seek", progress, &self.seek_bar)
            .w_full()
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(relative(progress))
                    .ml(px(-6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(theme::accent()),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    this.drag = Some(Drag::Seek);
                    let fraction = fraction_at(&this.seek_bar, event.position);
                    this.send(Msg::ScrubStart(fraction), cx);
                }),
            )
    }

    fn volume(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        bar(
            "player-volume",
            self.model.volume_fraction(),
            &self.volume_bar,
        )
        .w(px(96.))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.drag = Some(Drag::Volume);
                let fraction = fraction_at(&this.volume_bar, event.position);
                this.send(Msg::VolumeAt(fraction), cx);
            }),
        )
    }

    /// Audio tracks, then subtitles with "Off" first.
    fn panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut panel = div()
            .id("player-tracks-panel")
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(340.))
            .flex()
            .flex_col()
            .gap_1()
            .px_5()
            .pt(px(80.))
            .pb_6()
            .bg(theme::panel())
            .border_l_1()
            .border_color(theme::border())
            .overflow_y_scroll()
            .occlude()
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(section_label("AUDIO"));
        let audio = self.model.tracks(TrackKind::Audio);
        if audio.is_empty() {
            panel = panel.child(quiet("No audio tracks yet."));
        }
        for (index, track) in audio.into_iter().enumerate() {
            panel = panel.child(self.track_row(("audio", index), track, cx));
        }
        panel = panel
            .child(div().h(px(20.)))
            .child(section_label("SUBTITLES"))
            .child(
                row(
                    ("subtitle-off", 0_usize),
                    "Off".to_owned(),
                    None,
                    self.model.subtitles_off(),
                )
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.send(Msg::Select(TrackKind::Subtitle, None), cx)
                })),
            );
        for (index, track) in self
            .model
            .tracks(TrackKind::Subtitle)
            .into_iter()
            .enumerate()
        {
            panel = panel.child(self.track_row(("subtitle", index), track, cx));
        }
        panel
    }

    fn track_row(
        &self,
        id: (&'static str, usize),
        track: &Track,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (kind, track_id) = (track.kind, track.id);
        row(
            id,
            model::track_label(track),
            model::track_detail(track),
            track.selected,
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            this.send(Msg::Select(kind, Some(track_id)), cx)
        }))
    }

    /// Why the video cannot play, with Back.
    fn failure(&self, reason: &str, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::scrim())
            .occlude()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_4()
                    .max_w(px(520.))
                    .p_8()
                    .rounded(px(16.))
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::border_card())
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("This video could not be played"),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_color(theme::muted())
                            .child(reason.to_owned()),
                    )
                    .child(
                        button("player-failed-back", "Back", Kind::Primary).on_click(cx.listener(
                            |this, _event, window, cx| {
                                if window.is_fullscreen() {
                                    window.toggle_fullscreen();
                                }
                                this.send(Msg::Close, cx);
                            },
                        )),
                    ),
            )
    }
}

impl Drop for PlayerScreen {
    fn drop(&mut self) {
        // The last frame leaves the atlas too.
        if let Some(picture) = self.picture.take() {
            picture.retire(&self.retired);
        }
    }
}

impl Render for PlayerScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fullscreen = window.is_fullscreen();
        let failed = match self.model.ending() {
            Some(Ending::Failed(reason)) => Some(reason.clone()),
            _ => None,
        };
        let controls = self.model.controls_visible() || failed.is_some();
        let picture = self.picture.as_ref().map(|picture| {
            (
                picture.image.clone(),
                picture.width,
                picture.height,
                picture.painted.clone(),
            )
        });
        // The frame, whole and centred, black around it.
        let video = canvas(
            |_bounds, _window, _cx| {},
            move |bounds, (), window, _cx| {
                let Some((image, width, height, painted)) = picture else {
                    return;
                };
                let (x, y, w, h) = model::contain(
                    (f32::from(bounds.size.width), f32::from(bounds.size.height)),
                    (width, height),
                );
                let target = Bounds {
                    origin: point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                    size: size(px(w), px(h)),
                };
                // A frame that cannot be drawn is skipped; the next one comes shortly.
                // Either way it may sit in the atlas now, so it is freed when it goes.
                let _ = window.paint_image(bounds, target, Corners::all(px(0.)), image, 0, false);
                painted.set(true);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        // A click on the picture pauses or plays (or closes the panel).
        let surface = div()
            .id("player-surface")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_click(cx.listener(|this, _event, _window, cx| {
                let msg = if this.model.panel_open() {
                    Msg::TogglePanel
                } else {
                    Msg::TogglePause
                };
                this.send(msg, cx);
            }));
        // What the player waits for, in a small box in the middle: loading, seeking or
        // buffering (with how full the cache is).
        let waiting = self.model.waiting_text().map(|text| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_5()
                        .py_3()
                        .rounded(px(12.))
                        .bg(theme::bg_alpha(0.8))
                        .border_1()
                        .border_color(theme::border_card())
                        .child(spinner("player-waiting", 20., theme::accent()))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(text),
                        ),
                )
        });
        let top = controls.then(|| self.top(fullscreen, cx));
        let bottom = (controls && failed.is_none()).then(|| self.bottom(fullscreen, cx));
        let panel = self.model.panel_open().then(|| self.panel(cx));
        let failure = failed.map(|reason| self.failure(&reason, cx));
        div()
            .id("player")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x000000))
            .text_color(theme::text())
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| this.end_drag(cx)),
            )
            .child(video)
            .child(surface)
            .children(waiting)
            .children(top)
            .children(bottom)
            .children(panel)
            .children(failure)
    }
}

/// A round icon button; `lit` marks an open panel. The caller adds `.on_click(..)`.
fn round(id: &'static str, glyph: Icon, size: f32, lit: bool) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(40.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .when(lit, |el| el.bg(theme::surface_hi()))
        .hover(|style| style.bg(theme::surface_hi()))
        .child(icon(
            glyph,
            size,
            if lit { theme::accent() } else { theme::text() },
        ))
}

/// A thin bar filled to `fraction` in the accent, 18 px tall to be easy to hit. It
/// remembers where it was drawn in `bounds`.
fn bar(id: &'static str, fraction: f32, bounds: &BarBounds) -> Stateful<Div> {
    let bounds = bounds.clone();
    let measure = canvas(
        move |area, _window, _cx| bounds.set(Some(area)),
        |_area, (), _window, _cx| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .h(px(18.))
        .cursor_pointer()
        .child(measure)
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(rgba(0xffffff33))
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction))
                        .rounded_full()
                        .bg(theme::accent()),
                ),
        )
}

/// The fraction of a bar under the mouse.
fn fraction_at(bar: &BarBounds, position: Point<Pixels>) -> f64 {
    bar.get().map_or(0.0, |bounds| {
        model::fraction(
            f32::from(position.x - bounds.left()),
            f32::from(bounds.size.width),
        )
    })
}

/// One track in the panel, with the accent when it is the one playing.
fn row(
    id: (&'static str, usize),
    label: String,
    detail: Option<String>,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(2.))
        .px_3()
        .py_2()
        .rounded(px(8.))
        .border_1()
        .cursor_pointer()
        .when(selected, |row| {
            row.bg(theme::accent_soft())
                .border_color(theme::accent_line())
        })
        .when(!selected, |row| {
            row.border_color(theme::bg_clear())
                .hover(|style| style.bg(theme::surface_hi()))
        })
        .child(
            div()
                .text_size(px(14.))
                .text_color(if selected {
                    theme::text()
                } else {
                    theme::secondary()
                })
                .child(label),
        )
        .children(detail.map(|detail| {
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(detail)
        }))
}

/// A quiet line in the panel.
fn quiet(text: &'static str) -> Div {
    div()
        .px_3()
        .py_2()
        .text_size(px(13.))
        .text_color(theme::muted())
        .child(text)
}
