//! GPUI view of the built-in player (decision 012, design 06): the video over the whole
//! window, the title and Back on top, the seek bar and buttons in a glass card below, and a
//! glass panel for subtitle and audio tracks. The controls fade away while the video plays and come back when the
//! mouse moves.
//!
//! Frames arrive as images built from the player's pixels (never from a URL). Each new
//! frame retires the one before; the root removes retired frames from the GPU's atlas.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Bounds, ClickEvent, Context, Corners, Div, EventEmitter, FontWeight, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, RenderImage,
    Stateful, Task, Window, WindowControlArea, canvas, div, linear_color_stop, linear_gradient,
    point, prelude::*, px, relative, rgb, size,
};

use super::model::{self, Ending, KeyCommand, Msg, NextCard, PlayerModel, Track, TrackKind};
use crate::action::{Action, SubtitleStyle};
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::icon::{Icon, icon, spinner};
use crate::widgets::layout::section_label;
use crate::widgets::motion;

/// Width of the tracks panel.
const PANEL_WIDTH: f32 = 380.0;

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
    /// The last single click on the picture played or paused, so a double click (full
    /// screen) undoes that, as other players do.
    click_paused: bool,
    /// The tracks panel's tab.
    panel_tab: PanelTab,
}

/// The tabs of the tracks panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelTab {
    /// Subtitle tracks.
    Subtitles,
    /// Audio tracks and the sound's timing.
    Audio,
    /// The subtitles' timing, size, height and look, and the speed.
    Settings,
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
            click_paused: false,
            panel_tab: PanelTab::Subtitles,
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
            Some(KeyCommand::Fullscreen) => crate::fullscreen::toggle(window),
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

    /// Back and the title over a dark fade at the top (design 06).
    fn top(&self, fullscreen: bool, cx: &mut Context<Self>) -> Div {
        let left = if cfg!(target_os = "macos") && !fullscreen {
            96.
        } else {
            32.
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(88.))
            .pl(px(left))
            .pr_8()
            .flex()
            .items_center()
            .gap_3p5()
            .occlude()
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            // Dragging moves the window, but not one that fills the screen, and only on
            // macOS: on Windows a drag area takes the clicks of the buttons on it.
            .when(!fullscreen && cfg!(target_os = "macos"), |bar| {
                bar.window_control_area(WindowControlArea::Drag)
            })
            .child(
                round("player-back", Icon::Back, 20., false).on_click(cx.listener(
                    |this, _event, window, cx| {
                        if crate::fullscreen::is_on(window) {
                            crate::fullscreen::toggle(window);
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
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.model.title().to_owned()),
            )
    }

    /// The glass card at the bottom: the times around the seek bar, then Play, ±10 s,
    /// sound, and on the right the CC button and full screen.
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
        let times = div()
            .flex()
            .items_center()
            .gap_3p5()
            .font_family(theme::MONO)
            .text_size(px(12.))
            .text_color(theme::text_soft())
            .child(div().flex_none().child(self.model.elapsed_text()))
            .child(self.seek(cx).flex_1())
            .children(
                self.model
                    .remaining_text()
                    .map(|left| div().flex_none().child(left)),
            );
        let cc = div()
            .id("player-tracks")
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(36.))
            .max_w(px(240.))
            .pl_2()
            .pr_3()
            .rounded(px(18.))
            .bg(if self.model.panel_open() {
                theme::white(0.22)
            } else {
                theme::white(0.14)
            })
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(|style| style.bg(theme::white(0.22)))
            .child(
                div()
                    .flex_none()
                    .px(px(5.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .bg(theme::accent())
                    .text_color(theme::ink())
                    .font_family(theme::MONO)
                    .text_size(px(10.))
                    .child("CC"),
            )
            .child(div().truncate().child(self.model.subtitle_label()))
            .on_click(cx.listener(|this, _event, _window, cx| this.send(Msg::TogglePanel, cx)));
        let buttons = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .id("player-play")
                    .size(px(44.))
                    .mr_1p5()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme::text())
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::white(0.85)))
                    .child(icon(play, 18., theme::bg()))
                    .on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::TogglePause, cx)),
                    ),
            )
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
            .child(
                round("player-mute", speaker, 20., false).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ToggleMute, cx)),
                ),
            )
            .child(self.volume(cx))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(cc)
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
                        .on_click(cx.listener(
                            |_this, _event, window, _cx| crate::fullscreen::toggle(window),
                        )),
                    ),
            );
        // Room for the panel on the right while it is open, as in the design.
        let right = if self.model.panel_open() {
            PANEL_WIDTH + 16. + 24.
        } else {
            24.
        };
        div()
            .absolute()
            .left(px(24.))
            .right(px(right))
            .bottom(px(24.))
            .flex()
            .flex_col()
            .gap_3()
            .px_5()
            .py_4()
            .rounded(px(20.))
            .bg(theme::bg_alpha(0.72))
            .border_1()
            .border_color(theme::white(0.09))
            .shadow_lg()
            // The controls block the mouse from the picture, so dragging a bar over them
            // is followed here as well as on the whole screen.
            .occlude()
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| this.end_drag(cx)),
            )
            .child(times)
            .child(buttons)
    }

    fn seek(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let progress = self.model.progress();
        bar("player-seek", progress, &self.seek_bar, theme::accent(), 4.)
            .child(
                div()
                    .absolute()
                    .top(px(2.))
                    .left(relative(progress))
                    .ml(px(-7.))
                    .size(px(14.))
                    .rounded_full()
                    .bg(theme::text())
                    .shadow_md(),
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
            theme::text(),
            3.,
        )
        .w(px(72.))
        .ml_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                this.drag = Some(Drag::Volume);
                let fraction = fraction_at(&this.volume_bar, event.position);
                this.send(Msg::VolumeAt(fraction), cx);
            }),
        )
    }

    /// The glass panel on the right: subtitles ("Off" first), then the audio tracks.
    fn panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let subtitles = self.model.tracks(TrackKind::Subtitle);
        let audio = self.model.tracks(TrackKind::Audio);
        // An icon per tab, with a short word for subtitles and audio; Settings is the
        // gear alone.
        let mut tabs = div().flex().items_center().gap_1p5();
        for (index, (tab, glyph, label)) in [
            (PanelTab::Subtitles, Icon::Subtitles, Some("Subtitles")),
            (PanelTab::Audio, Icon::Volume, Some("Audio")),
            (PanelTab::Settings, Icon::Settings, None),
        ]
        .into_iter()
        .enumerate()
        {
            let lit = self.panel_tab == tab;
            let ink = if lit { theme::ink() } else { theme::text() };
            tabs = tabs.child(
                pill_button(("player-tab", index), "", lit)
                    .gap_1p5()
                    .child(icon(glyph, 14., ink))
                    .children(label.map(|label| div().text_size(px(11.)).child(label)))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.panel_tab = tab;
                        cx.notify();
                    })),
            );
        }
        let header = div()
            .flex()
            .items_center()
            .gap_2p5()
            .px(px(18.))
            .pt(px(18.))
            .pb(px(14.))
            .child(tabs)
            .child(
                div()
                    .id("player-tracks-done")
                    .ml_auto()
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px_4()
                    .rounded(px(16.))
                    .bg(theme::accent())
                    .text_color(theme::ink())
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::accent_hi()))
                    .child("Done")
                    .on_click(
                        cx.listener(|this, _event, _window, cx| this.send(Msg::TogglePanel, cx)),
                    ),
            );
        let mut list = div()
            // One scroll position per tab.
            .id(("player-tracks-list", self.panel_tab as usize))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px_3()
            .pt_1()
            .pb_2p5()
            .border_t_1()
            .border_color(theme::white(0.07));
        match self.panel_tab {
            PanelTab::Subtitles => {
                let count = subtitles.len();
                list = list.child(
                    div()
                        .px_2p5()
                        .pt_2()
                        .pb_1()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(match count {
                            0 => "No subtitles yet".to_owned(),
                            1 => "1 subtitle".to_owned(),
                            count => format!("{count} subtitles"),
                        }),
                );
                list = list.child(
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
                for (index, track) in subtitles.into_iter().enumerate() {
                    list = list.child(self.track_row(("subtitle", index), track, cx));
                }
            }
            PanelTab::Audio => {
                list = list.child(
                    div()
                        .px_2p5()
                        .pt_2()
                        .pb_1()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(match audio.len() {
                            0 => "No audio tracks yet".to_owned(),
                            1 => "1 audio track".to_owned(),
                            count => format!("{count} audio tracks"),
                        }),
                );
                for (index, track) in audio.into_iter().enumerate() {
                    list = list.child(self.track_row(("audio", index), track, cx));
                }
                list = list
                    .child(div().pt_4().pb_1().px_2p5().child(section_label("SOUND")))
                    .child(stepper(
                        "audio-timing",
                        "Timing",
                        self.model.audio_delay_text(),
                        "0.0 s",
                        Msg::AudioDelayBy(-model::SUBTITLE_STEP),
                        Msg::AudioDelayBy(model::SUBTITLE_STEP),
                        Some(Msg::ResetAudioDelay),
                        cx,
                    ));
            }
            PanelTab::Settings => {
                list = list
                    .child(
                        div()
                            .pt_3()
                            .pb_1()
                            .px_2p5()
                            .child(section_label("SUBTITLES")),
                    )
                    .child(self.subtitle_look(cx))
                    .child(div().pt_4().pb_1().px_2p5().child(section_label("SPEED")))
                    .child(self.speeds(cx));
            }
        }
        div()
            .id("player-tracks-panel")
            .absolute()
            .top(px(16.))
            .right(px(16.))
            .bottom(px(16.))
            .w(px(PANEL_WIDTH))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(20.))
            .bg(theme::bg_alpha(0.72))
            .border_1()
            .border_color(theme::white(0.09))
            .shadow_lg()
            .occlude()
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(header)
            .child(list)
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
    /// Subtitles' timing, size, height and look.
    fn subtitle_look(&self, cx: &mut Context<Self>) -> Div {
        let look = self.model.subtitle_look();
        let size = (look.scale != 100).then(|| format!("{}%", look.scale));
        let height = (look.position != 100).then(|| format!("{}%", look.position));
        let mut styles = div().flex().gap_1p5().px_2p5().py_2();
        for (index, (style, label)) in [
            (SubtitleStyle::Outline, "Outline"),
            (SubtitleStyle::Yellow, "Yellow"),
            (SubtitleStyle::Boxed, "Box"),
        ]
        .into_iter()
        .enumerate()
        {
            styles = styles.child(
                pill_button(("subtitle-style", index), label, look.style == style).on_click(
                    cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::SubtitleStyle(style), cx)
                    }),
                ),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(stepper(
                "subtitle-timing",
                "Timing",
                self.model.subtitle_delay_text(),
                "0.0 s",
                Msg::SubtitleDelayBy(-model::SUBTITLE_STEP),
                Msg::SubtitleDelayBy(model::SUBTITLE_STEP),
                Some(Msg::ResetSubtitleDelay),
                cx,
            ))
            .child(stepper(
                "subtitle-size",
                "Size",
                size,
                "100%",
                Msg::SubtitleSizeBy(-10),
                Msg::SubtitleSizeBy(10),
                None,
                cx,
            ))
            .child(stepper(
                "subtitle-height",
                "Height",
                height,
                "Bottom",
                Msg::SubtitlePositionBy(5),
                Msg::SubtitlePositionBy(-5),
                None,
                cx,
            ))
            .child(styles)
    }

    /// The playback speeds, the current one lit.
    fn speeds(&self, cx: &mut Context<Self>) -> Div {
        let current = self.model.speed_percent();
        let mut row = div().flex().flex_wrap().gap_1p5().px_2p5().py_2();
        for (index, percent) in model::SPEEDS.into_iter().enumerate() {
            row = row.child(
                pill_button(
                    ("speed", index),
                    model::speed_text(percent),
                    current == percent,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.send(Msg::PlaySpeed(percent), cx)
                })),
            );
        }
        row
    }

    /// The keyboard shortcuts over the video; a click anywhere closes them.
    fn help(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut rows = div().flex().flex_col().gap_2();
        for (keys, what) in model::SHORTCUTS {
            rows = rows.child(
                div()
                    .flex()
                    .gap_4()
                    .child(
                        div()
                            .w(px(150.))
                            .flex_none()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(theme::accent())
                            .child(keys),
                    )
                    .child(div().text_size(px(13.)).child(what)),
            );
        }
        div()
            .id("player-help")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::black(0.55))
            .occlude()
            .on_click(cx.listener(|this, _event, _window, cx| this.send(Msg::ToggleHelp, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .rounded(px(18.))
                    .bg(theme::bg_alpha(0.92))
                    .border_1()
                    .border_color(theme::white(0.1))
                    .shadow_lg()
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Keyboard shortcuts"),
                    )
                    .child(rows),
            )
    }

    /// "Next episode" in the last half minute: its name, a button that plays it (with
    /// the seconds until it starts by itself) and a close button.
    fn next_card(&self, card: NextCard, cx: &mut Context<Self>) -> Div {
        let play_label = match card.in_seconds {
            Some(seconds) => format!("Play now · {seconds} s"),
            None => "Play now".to_owned(),
        };
        let wrapper = div().absolute().right(px(32.)).bottom(px(132.));
        wrapper.child(
            div()
                .id("next-episode")
                .w(px(320.))
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(16.))
                .bg(theme::bg_alpha(0.86))
                .border_1()
                .border_color(theme::white(0.12))
                .shadow_lg()
                .occlude()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(11.))
                                .text_color(theme::muted())
                                .child("NEXT EPISODE"),
                        )
                        .child(
                            div()
                                .id("next-close")
                                .cursor_pointer()
                                .child(icon(Icon::Close, 14., theme::muted()))
                                .on_click(cx.listener(|this, _event, _window, cx| {
                                    this.send(Msg::DismissNext, cx)
                                })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_clamp(2)
                        .child(card.label),
                )
                .child(button("next-play", play_label, Kind::Primary).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::PlayNext, cx)),
                )),
        )
    }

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
                                if crate::fullscreen::is_on(window) {
                                    crate::fullscreen::toggle(window);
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
        let fullscreen = crate::fullscreen::is_on(window);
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
            // One click plays or pauses (or closes the panel); a double click enters or
            // leaves full screen and takes back the pause of its first click.
            .on_click(cx.listener(
                |this, event: &ClickEvent, window, cx| match event.click_count() {
                    1 => {
                        this.click_paused = !this.model.panel_open();
                        let msg = if this.click_paused {
                            Msg::TogglePause
                        } else {
                            Msg::TogglePanel
                        };
                        this.send(msg, cx);
                    }
                    2 => {
                        if std::mem::take(&mut this.click_paused) {
                            this.send(Msg::TogglePause, cx);
                        }
                        crate::fullscreen::toggle(window);
                        cx.notify();
                    }
                    _ => {}
                },
            ));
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
        // Dark fades behind the title and the controls, as in the design.
        let fades = controls.then(|| {
            [
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(140.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::black(0.7), 0.0),
                        linear_color_stop(theme::black(0.0), 1.0),
                    )),
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(240.))
                    .bg(linear_gradient(
                        0.,
                        linear_color_stop(theme::black(0.75), 0.0),
                        linear_color_stop(theme::black(0.0), 1.0),
                    )),
            ]
        });
        // The controls and the tracks panel fade in each time they come back.
        let top = controls
            .then(|| motion::fade_in("controls-top", self.top(fullscreen, cx), motion::QUICK));
        let bottom = (controls && failed.is_none()).then(|| {
            motion::fade_in(
                "controls-bottom",
                self.bottom(fullscreen, cx),
                motion::QUICK,
            )
        });
        let panel = self
            .model
            .panel_open()
            .then(|| motion::fade_in("tracks-panel", self.panel(cx), motion::QUICK));
        let failure = failed.map(|reason| self.failure(&reason, cx));
        let help = self
            .model
            .help_open()
            .then(|| motion::fade_in("player-help-in", self.help(cx), motion::QUICK));
        let next = self
            .model
            .next_card()
            .map(|card| motion::fade_in("next-card", self.next_card(card, cx), motion::SMOOTH));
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
            .children(
                fades
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(index, fade)| motion::fade_in(("fade", index), fade, motion::QUICK)),
            )
            .children(waiting)
            .children(top)
            .children(bottom)
            .children(panel)
            .children(next)
            .children(help)
            .children(failure)
    }
}

/// A round 40 px icon button; `lit` marks an open panel. The caller adds `.on_click(..)`.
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
        .when(lit, |el| el.bg(theme::white(0.12)))
        .hover(|style| style.bg(theme::white(0.1)))
        .child(icon(
            glyph,
            size,
            if lit {
                theme::accent()
            } else {
                theme::text_soft()
            },
        ))
}

/// A thin bar (`thickness` px) filled to `fraction` in `fill`, 18 px tall to be easy to
/// hit. It remembers where it was drawn in `bounds`.
fn bar(
    id: &'static str,
    fraction: f32,
    bounds: &BarBounds,
    fill: gpui::Rgba,
    thickness: f32,
) -> Stateful<Div> {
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
                .h(px(thickness))
                .rounded(px(2.))
                .bg(theme::white(0.18))
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction))
                        .rounded(px(2.))
                        .bg(fill),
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

/// One track in the panel: a radio, its name and a quieter line (design 06).
fn row(
    id: (&'static str, usize),
    label: String,
    detail: Option<String>,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .px_2p5()
        .py(px(10.))
        .rounded(px(12.))
        .cursor_pointer()
        .when(selected, |row| row.bg(theme::accent_soft()))
        .hover(|style| style.bg(theme::white(0.06)))
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_2()
                .border_color(if selected {
                    theme::accent()
                } else {
                    theme::white(0.3)
                })
                .child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .when(selected, |dot| dot.bg(theme::accent())),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(label),
                )
                .children(detail.map(|detail| {
                    div()
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(detail)
                })),
        )
}

/// A label, a value between − and + buttons, and Reset while it is not the default.
#[allow(clippy::too_many_arguments)]
fn stepper(
    id: &'static str,
    label: &'static str,
    value: Option<String>,
    default: &'static str,
    minus: Msg,
    plus: Msg,
    reset: Option<Msg>,
    cx: &mut Context<PlayerScreen>,
) -> Div {
    let button = |suffix: &'static str, glyph: &'static str, msg: Msg| {
        div()
            .id((id, if suffix == "minus" { 0_usize } else { 1 }))
            .size(px(28.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(theme::white(0.14))
            .text_size(px(14.))
            .cursor_pointer()
            .hover(|style| style.bg(theme::white(0.08)))
            .active(|style| style.opacity(0.8))
            .child(glyph)
            .on_click(cx.listener(move |this, _event, _window, cx| this.send(msg.clone(), cx)))
    };
    let changed = value.is_some();
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2p5()
        .py_1p5()
        .child(
            div()
                .flex_1()
                .text_size(px(13.))
                .text_color(theme::secondary())
                .child(label),
        )
        .child(button("minus", "−", minus))
        .child(
            div()
                .w(px(64.))
                .flex()
                .justify_center()
                .font_family(theme::MONO)
                .text_size(px(12.))
                .text_color(if changed {
                    theme::accent()
                } else {
                    theme::muted()
                })
                .child(value.unwrap_or_else(|| default.to_owned())),
        )
        .child(button("plus", "+", plus))
        .child(
            div()
                .w(px(40.))
                .children(reset.filter(|_| changed).map(|msg| {
                    div()
                        .id((id, 2_usize))
                        .pl_1()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .cursor_pointer()
                        .hover(|style| style.text_color(theme::text()))
                        .child("Reset")
                        .on_click(
                            cx.listener(move |this, _event, _window, cx| {
                                this.send(msg.clone(), cx)
                            }),
                        )
                })),
        )
}

/// A small pill that can be lit, for the speeds and the subtitle looks.
fn pill_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    lit: bool,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(30.))
        .px_3()
        .rounded(px(15.))
        .border_1()
        .text_size(px(12.))
        .cursor_pointer()
        .map(|pill| {
            if lit {
                pill.bg(theme::text())
                    .text_color(theme::ink())
                    .border_color(theme::text())
            } else {
                pill.border_color(theme::white(0.14))
                    .hover(|style| style.bg(theme::white(0.08)))
            }
        })
        .when(!label.is_empty(), |pill| pill.child(label))
}
