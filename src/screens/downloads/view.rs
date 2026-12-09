//! GPUI view of the Downloads screen: the torrents the engine downloaded to play them,
//! with progress, speed and peers, Keep, Share and Delete, and a button that shows the
//! folder in the file manager.

use std::sync::Arc;

use duckly::model::{DownloadInfo, MediaRef, Url};
use gpui::{
    Context, Div, Entity, EventEmitter, FontWeight, Image, IntoElement, Render, Stateful,
    Subscription, Window, div, prelude::*, px, relative,
};

use super::model::{DownloadRow, DownloadsModel, Msg, Tone, poster_for};
use crate::posters::Posters;
use crate::widgets::poster;
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button};
use crate::widgets::icon::{Icon, icon};
use crate::widgets::layout::heading;
use crate::widgets::notice::notice;
use crate::widgets::skeleton;

/// The Downloads screen entity.
pub struct DownloadsScreen {
    model: DownloadsModel,
    /// Where the files are, as text.
    folder: Option<String>,
    /// No engine (demo mode, or it failed to start): nothing will arrive.
    offline: bool,
    /// Poster images, shared by the screens.
    posters: Entity<Posters>,
    /// Posters of titles the app knows, from Continue watching and from the Library: a
    /// download shows the one of the title it was played as.
    continue_posters: Vec<(MediaRef, Url)>,
    library_posters: Vec<(MediaRef, Url)>,
    _posters_changed: Subscription,
}

impl EventEmitter<Action> for DownloadsScreen {}

impl DownloadsScreen {
    /// An empty screen drawing its posters from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        Self {
            model: DownloadsModel::default(),
            folder: None,
            offline: false,
            posters,
            continue_posters: Vec::new(),
            library_posters: Vec::new(),
            _posters_changed: posters_changed,
        }
    }

    /// Posters of the titles in Continue watching.
    pub fn set_continue_posters(&mut self, known: Vec<(MediaRef, Url)>, cx: &mut Context<Self>) {
        if known != self.continue_posters {
            self.continue_posters = known;
            cx.notify();
        }
    }

    /// Posters of the saved titles.
    pub fn set_library_posters(&mut self, known: Vec<(MediaRef, Url)>, cx: &mut Context<Self>) {
        if known != self.library_posters {
            self.library_posters = known;
            cx.notify();
        }
    }

    /// The poster image of a download, asking for it when it is not loaded yet.
    fn poster(&self, row: &DownloadRow, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let url = poster_for(row.video.as_ref(), &self.continue_posters)
            .or_else(|| poster_for(row.video.as_ref(), &self.library_posters))?;
        let image = self.posters.read(cx).get(&url);
        if image.is_none() {
            self.posters
                .update(cx, |posters, cx| posters.want(vec![url], cx));
        }
        image
    }

    /// A fresh list from the engine. Redraws only when something visible changed.
    pub fn apply(&mut self, list: &[DownloadInfo], cx: &mut Context<Self>) {
        let before = self.model.rows().to_vec();
        let first = !self.model.is_loaded();
        self.model.update(Msg::Loaded(list.to_vec()));
        if first || before != self.model.rows() {
            cx.notify();
        }
    }

    /// The downloads folder, shown under the title.
    pub fn set_folder(&mut self, folder: String) {
        self.folder = Some(folder);
    }

    /// There is no engine, so the screen says that instead of loading forever.
    pub fn set_offline(&mut self) {
        self.offline = true;
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }
}

impl DownloadsScreen {
    /// "Pause all" and "Continue all" when they have something to do, and the folder.
    fn header_buttons(&self, cx: &mut Context<Self>) -> Div {
        let loaded = self.model.is_loaded() && !self.offline;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .when(loaded && self.model.any_running(), |row| {
                row.child(outline("pause-all", "Pause all").on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::PauseAll, cx)),
                ))
            })
            .when(loaded && self.model.any_paused(), |row| {
                row.child(outline("resume-all", "Continue all").on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ResumeAll, cx)),
                ))
            })
            .child(
                outline("open-folder", folder_label()).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::OpenFolder, cx)),
                ),
            )
    }
}

/// "Show in Finder" in the words of each platform.
fn folder_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Show in Finder"
    } else if cfg!(target_os = "windows") {
        "Show in Explorer"
    } else {
        "Open folder"
    }
}

impl Render for DownloadsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = if self.model.is_loaded() {
            self.model.summary().to_owned()
        } else {
            "Torrents Duckly downloaded to play them.".to_owned()
        };
        let count = self
            .model
            .is_loaded()
            .then(|| self.model.rows().len().to_string());
        let header = div()
            .flex()
            .items_end()
            .justify_between()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_3()
                            .child(heading("Downloads"))
                            .children(count.map(|count| {
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(px(14.))
                                    .text_color(theme::muted())
                                    .child(count)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .min_w_0()
                            .text_size(px(14.))
                            .text_color(theme::secondary())
                            .child(div().flex_none().child(line))
                            .children(self.folder.clone().map(|folder| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2p5()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .size(px(3.))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(theme::muted()),
                                    )
                                    .child(
                                        div()
                                            .font_family(theme::MONO)
                                            .text_size(px(12.))
                                            .text_color(theme::muted())
                                            .truncate()
                                            .child(folder),
                                    )
                            })),
                    ),
            )
            .child(self.header_buttons(cx));
        let page = div()
            .id("downloads")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_7()
            .px_12()
            .pt_10()
            .pb_12()
            .child(header);
        if self.offline {
            return page.child(notice(
                "Downloads need the engine; there are none in demo mode.",
                theme::muted(),
            ));
        }
        if !self.model.is_loaded() {
            return page.child(skeleton::rows("downloads-sk", 3, 128.));
        }
        if self.model.rows().is_empty() {
            return page.child(empty());
        }
        let removing = self.model.removing().map(str::to_owned);
        let mut list = div().flex().flex_col().gap_3();
        let rows = self.model.rows().to_vec();
        for (index, row) in rows.iter().enumerate() {
            let asking = removing.as_deref() == Some(row.id.as_str());
            let image = self.poster(row, cx);
            list = list.child(download_row(index, row, asking, image, cx));
        }
        page.child(list).child(
            div()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child("Downloads are removed after you finish watching, unless you keep them."),
        )
    }
}

fn empty() -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .py_24()
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Nothing downloaded"),
        )
        .child(
            div()
                .max_w(px(600.))
                .text_center()
                .text_color(theme::muted())
                .child(
                    "Torrent streams are downloaded while they play. Unless you keep one, it \
                 is removed again after watching to free the space.",
                ),
        )
}

/// The design's 36 px outlined pill. The caller adds `.on_click(..)`.
fn outline(id: impl Into<gpui::ElementId>, label: impl Into<gpui::SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(36.))
        .px_4()
        .rounded(px(18.))
        .border_1()
        .border_color(theme::white(0.14))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme::white(0.06)))
        .child(label.into())
}

/// A small on/off switch, 34 × 20.
fn small_switch(on: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .when(on, |track| track.justify_end())
        .w(px(34.))
        .h(px(20.))
        .px(px(2.))
        .rounded(px(10.))
        .bg(if on {
            theme::accent()
        } else {
            theme::white(0.16)
        })
        .child(div().size(px(16.)).rounded_full().bg(theme::text()))
}

/// One download (design 09): a poster place, the title, file and size, the progress
/// bar, the status and "Keep after watching"; Play, Pause or Continue, and Delete.
fn download_row(
    index: usize,
    row: &DownloadRow,
    asking: bool,
    image: Option<Arc<Image>>,
    cx: &mut Context<DownloadsScreen>,
) -> Div {
    let color = match row.tone {
        Tone::Good => theme::accent(),
        Tone::Neutral => theme::secondary(),
        Tone::Bad => theme::danger(),
    };
    // "Downloading · 2.1 MiB/s · 34 peers": the state in colour, the rest quiet.
    let (state, rest) = row
        .status
        .split_once(" · ")
        .map_or((row.status.as_str(), ""), |(state, rest)| (state, rest));
    let share = f32::from(row.progress) / 1000.0;
    let bar = div()
        .h(px(4.))
        .w_full()
        .rounded(px(2.))
        .bg(theme::white(0.1))
        .child(
            div()
                .h_full()
                .w(relative(share))
                .rounded(px(2.))
                .bg(if row.paused {
                    theme::muted()
                } else {
                    theme::accent()
                }),
        );
    let actions: Div = if asking {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::danger())
                    .child("Delete the files?"),
            )
            .child(
                button(("keep-files", index), "Keep them", Kind::Ghost).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::CancelRemove, cx)),
                ),
            )
            .child(
                button(("delete-yes", index), "Delete", Kind::Primary).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ConfirmRemove, cx)),
                ),
            )
    } else {
        let pause_label = if row.paused { "Continue" } else { "Pause" };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id(("play", index))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(36.))
                    .rounded_full()
                    .bg(theme::accent())
                    .text_color(theme::ink())
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::accent_hi()))
                    .child(icon(Icon::Play, 14., theme::ink()))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::Play(index), cx)
                    })),
            )
            .child(
                outline(("pause", index), pause_label)
                    .min_w(px(96.))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::TogglePause(index), cx)
                    })),
            )
            .child(
                div()
                    .id(("delete", index))
                    .size(px(36.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme::white(0.08)))
                    .child(icon(Icon::Trash, 16., theme::secondary()))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::AskRemove(index), cx)
                    })),
            )
    };
    let keep = div()
        .id(("keep", index))
        .ml_auto()
        .flex()
        .items_center()
        .gap_2p5()
        .cursor_pointer()
        .text_color(theme::secondary())
        .child("Keep after watching")
        .child(small_switch(row.kept))
        .on_click(
            cx.listener(move |this, _event, _window, cx| this.send(Msg::ToggleKeep(index), cx)),
        );
    div()
        .flex()
        .items_center()
        .gap_5()
        .pl_4()
        .pr_5()
        .py_4()
        .rounded(px(16.))
        .bg(theme::white(0.035))
        .border_1()
        .border_color(if row.watching {
            theme::accent_line()
        } else {
            theme::white(0.08)
        })
        .child(div().w(px(64.)).flex_none().child(poster::cover(&row.title, image)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_2p5()
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(row.title.clone()),
                        )
                        .children(row.watching.then(|| {
                            div()
                                .flex_none()
                                .text_size(px(13.))
                                .text_color(theme::muted())
                                .child("Playing now")
                        }))
                        .child(
                            div()
                                .ml_auto()
                                .flex_none()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(theme::text_soft())
                                .child(row.size.clone()),
                        ),
                )
                .children(row.file.clone().map(|file| {
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(file)
                }))
                .child(bar)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        .min_w_0()
                        .text_size(px(13.))
                        .child(
                            div()
                                .flex_none()
                                .text_color(color)
                                .font_weight(FontWeight::MEDIUM)
                                .child(state.to_owned()),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(theme::muted())
                                .child(rest.to_owned()),
                        )
                        .child(keep),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .pl_3()
                .border_l_1()
                .border_color(theme::white(0.07))
                .child(actions),
        )
}
