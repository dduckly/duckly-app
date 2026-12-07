//! GPUI view of the addons screen: the install form, the installed addons and the
//! preview dialog. On the first run it explains addons and suggests none (spec 5.1).

use duckly::protocol::{AddonsView, HealthState, InstallPreview};
use gpui::{
    Context, Div, Entity, EventEmitter, FontWeight, IntoElement, MouseButton, Render, Stateful,
    Subscription, Window, div, prelude::*, px, rgba,
};

use super::model::{AddonRow, AddonsModel, Install, Msg, scope_kinds, scope_label};
use crate::action::Action;
use crate::theme;
use crate::widgets::button::{Kind, button, chip, loading_button};
use crate::widgets::skeleton;
use crate::widgets::notice::notice;
use crate::widgets::text_input::{InputEvent, TextInput};

/// The addons screen entity.
pub struct AddonsScreen {
    model: AddonsModel,
    input: Entity<TextInput>,
    _input_events: Subscription,
}

impl EventEmitter<Action> for AddonsScreen {}

impl AddonsScreen {
    /// An empty screen with an empty install field.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Addon manifest URL", cx));
        let input_events = cx.subscribe(&input, |this: &mut Self, _input, event, cx| {
            let msg = match event {
                InputEvent::Changed(text) => Msg::UrlChanged(text.clone()),
                InputEvent::Submit => Msg::Submit,
            };
            this.send(msg, cx);
        });
        Self {
            model: AddonsModel::default(),
            input,
            _input_events: input_events,
        }
    }

    /// Shows a new snapshot from the engine.
    pub fn apply(&mut self, view: &AddonsView, cx: &mut Context<Self>) {
        if self.model.apply(view) {
            cx.notify();
        }
    }

    /// The engine answered the manifest fetch.
    pub fn preview_arrived(
        &mut self,
        result: Result<InstallPreview, String>,
        cx: &mut Context<Self>,
    ) {
        self.send(Msg::PreviewArrived(result), cx);
    }

    /// The engine answered the confirmed install.
    pub fn install_finished(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.send(Msg::Installed(result), cx);
    }

    fn send(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let action = self.model.update(msg);
        if self.model.url().is_empty() && !self.input.read(cx).text().is_empty() {
            self.input.update(cx, |input, cx| input.clear(cx));
        }
        if action != Action::None {
            cx.emit(action);
        }
        cx.notify();
    }

    fn on(
        msg: Msg,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _event, _window, cx| this.send(msg.clone(), cx))
    }
}

impl Render for AddonsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page =
            div()
                .id("addons")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .restrict_scroll_to_axis()
                .flex()
                .flex_col()
                .gap_6()
                .px_8()
                .pt_2()
                .pb_10()
                .child(div().text_color(theme::muted()).max_w(px(640.)).child(
                    "Addons are the sources Duckly pulls catalogs, details and streams from.",
                ))
                .child(self.install_card(cx));
        if !self.model.is_loaded() {
            page = page.child(skeleton::rows("addons-sk", 2, 74.));
        } else if self.model.is_empty() {
            page = page.child(first_run());
        }
        for warning in self.model.overlap() {
            page = page.child(
                div()
                    .max_w(px(760.))
                    .child(notice(warning.clone(), theme::warn())),
            );
        }
        for (index, row) in self.model.rows().iter().enumerate() {
            let removing = self.model.removing() == Some(&row.id);
            let expanded = self.model.expanded() == Some(&row.id);
            let last = index + 1 == self.model.rows().len();
            page = page.child(addon_row(index, row, removing, expanded, last, cx));
        }
        let dialog = match self.model.install() {
            Install::Preview(preview) => Some(preview_dialog(preview, false, cx)),
            Install::Installing(preview) => Some(preview_dialog(preview, true, cx)),
            _ => None,
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(page)
            .children(dialog)
    }
}

impl AddonsScreen {
    fn install_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.model.busy();
        let submit = if busy {
            loading_button("install", "Fetching…")
        } else {
            button("install", "Install", Kind::Primary).on_click(Self::on(Msg::Submit, cx))
        };
        let local = self.model.local();
        let local_switch = div()
            .id("local")
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(theme::muted())
            .child(
                div()
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if local {
                        theme::accent()
                    } else {
                        theme::border()
                    })
                    .when(local, |box_| {
                        box_.bg(theme::accent())
                            .child(div().size(px(6.)).rounded_full().bg(theme::text()))
                    }),
            )
            .child("Runs on this computer or my local network (allows http and private addresses)")
            .on_click(Self::on(Msg::ToggleLocal, cx));
        let status = match self.model.install() {
            Install::Failed(message) => Some(notice(message.clone(), theme::danger())),
            Install::Installed(name) => Some(notice(format!("{name} is installed."), theme::ok())),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .max_w(px(760.))
            .p_5()
            .rounded(px(16.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Add an addon"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.input.clone())
                    .child(submit),
            )
            .child(local_switch)
            .children(status)
    }
}

fn first_run() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .max_w(px(760.))
        .text_color(theme::muted())
        .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(theme::text()).child("No addons installed"))
        .child("Duckly ships with none and suggests none. Paste the manifest address of an addon you trust; you will see what it offers before anything is installed.")
}

fn addon_row(
    index: usize,
    row: &AddonRow,
    removing: bool,
    expanded: bool,
    last: bool,
    cx: &mut Context<AddonsScreen>,
) -> impl IntoElement {
    let actions: Div = if removing {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::danger())
                    .child(format!("Remove {}?", row.name)),
            )
            .child(
                button(("keep", index), "Keep", Kind::Ghost)
                    .on_click(AddonsScreen::on(Msg::CancelRemove, cx)),
            )
            .child(
                danger_button(("remove-yes", index), "Remove")
                    .on_click(AddonsScreen::on(Msg::ConfirmRemove, cx)),
            )
    } else {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                button(
                    ("toggle", index),
                    if row.enabled { "On" } else { "Off" },
                    if row.enabled {
                        Kind::Primary
                    } else {
                        Kind::Ghost
                    },
                )
                .on_click(AddonsScreen::on(Msg::ToggleEnabled(index), cx)),
            )
            .child(
                button(
                    ("settings", index),
                    if expanded { "Close" } else { "Settings" },
                    Kind::Ghost,
                )
                .on_click(AddonsScreen::on(Msg::ToggleSettings(index), cx)),
            )
            .child(
                button(("remove", index), "Remove", Kind::Ghost)
                    .on_click(AddonsScreen::on(Msg::AskRemove(index), cx)),
            )
    };
    let line = div()
        .flex()
        .items_center()
        .gap_4()
        .p_4()
        .rounded(px(14.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .when(!row.enabled, |row| row.opacity(0.7))
        .child(health_dot(row.health))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_2()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(row.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .child(row.version.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(format!(
                            "{}% ok · {} ms",
                            row.success_percent, row.latency_ms
                        )),
                ),
        )
        .children(row.local.then(|| chip("local")))
        .child(actions);
    let settings = expanded.then(|| settings_panel(index, row, last, cx));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .max_w(px(760.))
        .child(line)
        .children(settings)
}

/// Per-addon settings: refresh, which resources it may receive, and the file hash.
fn settings_panel(
    index: usize,
    row: &AddonRow,
    last: bool,
    cx: &mut Context<AddonsScreen>,
) -> Div {
    let up = if index == 0 {
        button(("up", index), "Move up", Kind::Disabled)
    } else {
        button(("up", index), "Move up", Kind::Ghost)
            .on_click(AddonsScreen::on(Msg::MoveUp(index), cx))
    };
    let down = if last {
        button(("down", index), "Move down", Kind::Disabled)
    } else {
        button(("down", index), "Move down", Kind::Ghost)
            .on_click(AddonsScreen::on(Msg::MoveDown(index), cx))
    };
    let mut scopes = div().flex().flex_wrap().items_center().gap_2().child(
        div()
            .w(px(96.))
            .flex_none()
            .text_size(px(13.))
            .text_color(theme::muted())
            .child("Receives"),
    );
    for (position, kind) in scope_kinds().into_iter().enumerate() {
        let allowed = row.allows(&kind);
        let label = scope_label(&kind);
        let kind_style = if allowed { Kind::Primary } else { Kind::Ghost };
        scopes = scopes.child(
            button(("scope", index * 8 + position), label, kind_style)
                .on_click(AddonsScreen::on(Msg::ToggleScope(index, kind), cx)),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_4()
        .p_4()
        .rounded(px(14.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .child(scopes)
        .child(
            check_row(
                ("hash", index),
                row.send_video_hash,
                "Send the video file hash: better subtitle matches, but it tells the addon which file you play",
            )
            .on_click(AddonsScreen::on(Msg::ToggleHash(index), cx)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(96.))
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme::muted())
                        .child("Priority"),
                )
                .child(up)
                .child(down)
                .child(div().flex_1())
                .child(
                    button(("refresh", index), "Refresh manifest", Kind::Ghost)
                        .on_click(AddonsScreen::on(Msg::Refresh(index), cx)),
                ),
        )
}

/// A checkbox with a label; the caller adds `.on_click(..)`.
fn check_row(id: impl Into<gpui::ElementId>, checked: bool, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(theme::muted())
        .child(
            div()
                .size(px(16.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if checked {
                    theme::accent()
                } else {
                    theme::border()
                })
                .when(checked, |mark| {
                    mark.bg(theme::accent())
                        .child(div().size(px(6.)).rounded_full().bg(theme::text()))
                }),
        )
        .child(label)
}

fn danger_button(id: impl Into<gpui::ElementId>, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(36.))
        .px_4()
        .rounded_full()
        .bg(theme::danger())
        .text_color(theme::bg())
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(label)
}

fn health_dot(state: HealthState) -> Div {
    let color = match state {
        HealthState::Healthy => theme::ok(),
        HealthState::Degraded => theme::warn(),
        HealthState::Down => theme::danger(),
    };
    div().size(px(10.)).flex_none().rounded_full().bg(color)
}

fn chips(label: &str, values: &[String]) -> Option<Div> {
    (!values.is_empty()).then(|| {
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .w(px(84.))
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child(label.to_owned()),
            )
            .children(values.iter().map(|value| chip(value.clone())))
    })
}

fn lines(values: &[String], color: gpui::Rgba) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .children(values.iter().map(|value| {
            div()
                .text_size(px(13.))
                .text_color(color)
                .child(format!("• {value}"))
        }))
}

/// The preview of an addon before it is installed. A backdrop over the whole screen
/// swallows clicks, so nothing behind it can be pressed.
fn preview_dialog(
    preview: &InstallPreview,
    installing: bool,
    cx: &mut Context<AddonsScreen>,
) -> Stateful<Div> {
    let blocked = !preview.errors.is_empty();
    let confirm = if installing {
        loading_button("confirm", "Installing…")
    } else if blocked {
        button("confirm", "Install", Kind::Disabled)
    } else {
        button("confirm", "Install", Kind::Primary).on_click(AddonsScreen::on(Msg::Confirm, cx))
    };
    let cancel = if installing {
        button("cancel", "Cancel", Kind::Disabled)
    } else {
        button("cancel", "Cancel", Kind::Ghost).on_click(AddonsScreen::on(Msg::Cancel, cx))
    };
    let card = div()
        .flex()
        .flex_col()
        .gap_4()
        .w(px(520.))
        .p_6()
        .rounded(px(18.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border())
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .child(preview.name.clone()),
                )
                .child(
                    div()
                        .text_color(theme::muted())
                        .child(preview.version.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .text_size(px(13.))
                .child(div().text_color(theme::muted()).child("From"))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(preview.domain.clone()),
                ),
        )
        .children(chips("Provides", &preview.resources))
        .children(chips("Types", &preview.types))
        .when(!preview.warnings.is_empty(), |card| {
            card.child(lines(&preview.warnings, theme::warn()))
        })
        .when(blocked, |card| {
            card.child(lines(&preview.errors, theme::danger()))
        })
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .pt_2()
                .child(cancel)
                .child(confirm),
        );
    div()
        .id("preview-backdrop")
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .right_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x05040acc))
        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation()
        })
        .on_mouse_up(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation()
        })
        .on_scroll(|_event, _window, cx| cx.stop_propagation())
        .child(card)
}
