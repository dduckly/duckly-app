//! GPUI view of the Downloads screen: the torrents the engine downloaded to play them,
//! with progress, speed and peers, Keep, Share and Delete, and a button that shows the
//! folder in the file manager.

use duckly::model::DownloadInfo;
use gpui::{
    Context, Div, EventEmitter, FontWeight, IntoElement, Render, Stateful, Window, div, prelude::*,
    px, relative,
};

use super::model::{DownloadRow, DownloadsModel, Msg, Tone};
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button, pill};
use crate::widgets::layout::heading;
use crate::widgets::notice::notice;
use crate::widgets::skeleton;

/// The Downloads screen entity.
#[derive(Default)]
pub struct DownloadsScreen {
    model: DownloadsModel,
    /// Where the files are, as text.
    folder: Option<String>,
    /// No engine (demo mode, or it failed to start): nothing will arrive.
    offline: bool,
}

impl EventEmitter<Action> for DownloadsScreen {}

impl DownloadsScreen {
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
                row.child(button("pause-all", "Pause all", Kind::Ghost).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::PauseAll, cx)),
                ))
            })
            .when(loaded && self.model.any_paused(), |row| {
                row.child(button("resume-all", "Continue all", Kind::Ghost).on_click(
                    cx.listener(|this, _event, _window, cx| this.send(Msg::ResumeAll, cx)),
                ))
            })
            .child(button("open-folder", folder_label(), Kind::Ghost).on_click(
                cx.listener(|this, _event, _window, cx| this.send(Msg::OpenFolder, cx)),
            ))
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
        let header =
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap_6()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .min_w_0()
                        .child(heading("Downloads"))
                        .child(
                            div()
                                .text_size(px(15.))
                                .text_color(theme::muted())
                                .child(line),
                        )
                        .children(self.folder.clone().map(|folder| {
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(theme::faint())
                                .truncate()
                                .child(folder)
                        })),
                )
                .child(self.header_buttons(cx));
        let page = div()
            .id("downloads")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_8()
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
            return page.child(skeleton::rows("downloads-sk", 3, 96.));
        }
        if self.model.rows().is_empty() {
            return page.child(empty());
        }
        let removing = self.model.removing().map(str::to_owned);
        let mut list = div().flex().flex_col().gap_3();
        for (index, row) in self.model.rows().iter().enumerate() {
            let asking = removing.as_deref() == Some(row.id.as_str());
            list = list.child(download_row(index, row, asking, cx));
        }
        page.child(list)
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

/// A quiet text button.
fn link(id: impl Into<gpui::ElementId>, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .text_size(px(13.))
        .text_color(theme::muted())
        .cursor_pointer()
        .hover(|style| style.text_color(theme::text()))
        .child(label)
}

fn download_row(
    index: usize,
    row: &DownloadRow,
    asking: bool,
    cx: &mut Context<DownloadsScreen>,
) -> Div {
    let color = match row.tone {
        Tone::Good => theme::secondary(),
        Tone::Neutral => theme::muted(),
        Tone::Bad => theme::danger(),
    };
    let share = f32::from(row.progress) / 1000.0;
    let bar = div()
        .h(px(4.))
        .w_full()
        .rounded_full()
        .bg(theme::raised())
        .child(
            div()
                .h_full()
                .w(relative(share))
                .rounded_full()
                .bg(theme::accent()),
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
        let keep_label = if row.kept { "Kept" } else { "Keep" };
        let pause_label = if row.paused { "Continue" } else { "Pause" };
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                button(("play", index), "Play", Kind::Primary)
                    .h(px(28.))
                    .text_size(px(12.))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::Play(index), cx)
                    })),
            )
            .child(
                button(("pause", index), pause_label, Kind::Ghost)
                    .h(px(28.))
                    .text_size(px(12.))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.send(Msg::TogglePause(index), cx)
                    })),
            )
            .child(pill(("keep", index), keep_label, row.kept, true).on_click(
                cx.listener(move |this, _event, _window, cx| this.send(Msg::ToggleKeep(index), cx)),
            ))
            .child(link(("delete", index), "Delete").on_click(
                cx.listener(move |this, _event, _window, cx| this.send(Msg::AskRemove(index), cx)),
            ))
    };
    let note = if row.kept {
        "Kept after watching"
    } else {
        "Removed after watching"
    };
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p(px(20.))
        .rounded(px(12.))
        .bg(theme::surface())
        .border_1()
        .border_color(if row.watching {
            theme::accent_line()
        } else {
            theme::border_card()
        })
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(row.title.clone()),
                        )
                        .children(row.file.clone().map(|file| {
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(11.))
                                .text_color(theme::muted())
                                .truncate()
                                .child(file)
                        })),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::secondary())
                        .child(row.size.clone()),
                ),
        )
        .child(bar)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(color)
                                .truncate()
                                .child(row.status.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::faint())
                                .child(note),
                        ),
                )
                .child(actions),
        )
}
