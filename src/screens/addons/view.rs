//! GPUI view of the addons screen: the title with the manifest field and "Install from
//! URL", filter pills, the installed addons as a grid of cards, and the preview dialog.
//! There is no "Discover" tab: Duckly ships with no addons and suggests none (spec 5.1).

use std::sync::Arc;

use duckly::model::Url;
use duckly::protocol::{AddonsView, HealthState, InstallPreview};
use gpui::{
    Context, Div, ElementId, Entity, EventEmitter, FontWeight, Image, IntoElement, MouseButton,
    Render, Rgba, Stateful, Subscription, Window, div, prelude::*, px,
};

use super::model::{
    AddonRow, AddonsModel, Configure, Filter, Install, Msg, scope_kinds, scope_label,
};
use crate::action::Action;
use crate::posters::Posters;
use crate::theme;
use crate::widgets::button::{Kind, button, chip, loading_button, pill, tag};
use crate::widgets::layout::{heading, tab};
use crate::widgets::notice::notice;
use crate::widgets::poster;
use crate::widgets::skeleton;
use crate::widgets::text_input::{InputEvent, TextInput};

/// The addons screen entity.
pub struct AddonsScreen {
    model: AddonsModel,
    input: Entity<TextInput>,
    /// Logos come through the same image cache as posters.
    posters: Entity<Posters>,
    _input_events: Subscription,
    _posters_changed: Subscription,
}

impl EventEmitter<Action> for AddonsScreen {}

impl AddonsScreen {
    /// An empty screen with an empty install field, drawing logos from `posters`.
    pub fn new(posters: Entity<Posters>, cx: &mut Context<Self>) -> Self {
        let posters_changed = cx.observe(&posters, |_this, _posters, cx| cx.notify());
        let input = cx.new(|cx| TextInput::new("Paste addon manifest URL…", cx).mono());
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
            posters,
            _input_events: input_events,
            _posters_changed: posters_changed,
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
        let mut page = div()
            .id("addons")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_8()
            .px_12()
            .pt_10()
            .pb_12()
            .child(self.header(cx))
            .child(self.install_options(cx));
        if !self.model.is_loaded() {
            page = page.child(skeleton::cards("addons-sk", 3));
        } else if self.model.is_empty() {
            page = page.child(first_run());
        } else {
            page = page.child(self.filters(cx));
        }
        for warning in self.model.overlap() {
            page = page.child(notice(warning.clone(), theme::warn()));
        }
        let shown = self.model.shown();
        if self.model.is_loaded() && !self.model.is_empty() && shown.is_empty() {
            page = page.child(notice("No addon matches this filter.", theme::muted()));
        }
        let logos: Vec<Url> = shown
            .iter()
            .filter_map(|(_, row)| row.logo.clone())
            .collect();
        if !logos.is_empty() {
            self.posters
                .update(cx, |posters, cx| posters.want(logos, cx));
        }
        let mut grid = div().grid().grid_cols(3).gap_5().items_start();
        let count = self.model.rows().len();
        for (index, row) in shown {
            let removing = self.model.removing() == Some(&row.id);
            let expanded = self.model.expanded() == Some(&row.id);
            let last = index + 1 == count;
            let logo = row
                .logo
                .as_ref()
                .and_then(|url| self.posters.read(cx).get(url));
            let card = Card {
                index,
                removing,
                expanded,
                last,
            };
            grid = grid.child(addon_card(card, row, logo, cx));
        }
        page = page.child(grid);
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
    /// "Addons", the Installed tab, and the manifest field with its button.
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.model.busy();
        let submit = if busy {
            loading_button("install", "Fetching…")
        } else {
            square_button("install", "Install from URL").on_click(Self::on(Msg::Submit, cx))
        };
        let installed = format!("Installed · {}", self.model.rows().len());
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(heading("Addons"))
                    .child(
                        div()
                            .flex()
                            .gap_7()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(tab("addons-installed", installed, true)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(div().flex().w(px(380.)).child(self.input.clone()))
                    .child(submit),
            )
    }

    /// The "local addon" switch and the result of the last install.
    fn install_options(&self, cx: &mut Context<Self>) -> Div {
        let status = match self.model.install() {
            Install::Failed(message) => Some(notice(message.clone(), theme::danger())),
            Install::Installed(name) => Some(notice(format!("{name} is installed."), theme::ok())),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex().justify_end().child(
                    check_row(
                        "local",
                        self.model.local(),
                        "Runs on this computer or my local network (allows http and private \
                         addresses)",
                    )
                    .on_click(Self::on(Msg::ToggleLocal, cx)),
                ),
            )
            .children(status)
    }

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let mut pills = div().flex().gap_2();
        for (index, filter) in Filter::ALL.into_iter().enumerate() {
            pills = pills.child(
                pill(
                    ("addons-filter", index),
                    filter.label(),
                    filter == self.model.filter(),
                    false,
                )
                .on_click(Self::on(Msg::Filter(filter), cx)),
            );
        }
        pills
    }
}

/// The design's square outlined button ("Install from URL").
fn square_button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(40.))
        .px(px(18.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border_button())
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_hi()).border_color(theme::muted()))
        .child(label)
}

fn first_run() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .max_w(px(760.))
        .py_10()
        .text_color(theme::muted())
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child("No addons installed"),
        )
        .child(
            "Duckly ships with none and suggests none. Paste the manifest address of an addon \
             you trust; you will see what it offers before anything is installed.",
        )
}

fn health_text(row: &AddonRow) -> (Rgba, String) {
    let (color, state) = match row.health {
        HealthState::Healthy => (theme::ok(), "Healthy"),
        HealthState::Degraded => (theme::warn(), "Degraded"),
        HealthState::Down => (theme::danger(), "Down"),
    };
    (
        color,
        format!(
            "{state} · {}% ok · {} ms",
            row.success_percent, row.latency_ms
        ),
    )
}

/// What the addon may be asked for: everything, or the allowed kinds.
fn scopes_text(row: &AddonRow) -> String {
    let allowed: Vec<&str> = scope_kinds()
        .iter()
        .filter(|kind| row.allows(kind))
        .map(scope_label)
        .collect();
    if allowed.len() == scope_kinds().len() {
        "Receives every request".to_owned()
    } else if allowed.is_empty() {
        "Receives nothing".to_owned()
    } else {
        format!("Receives {}", allowed.join(" · "))
    }
}

/// A quiet text button inside a card.
fn link(id: impl Into<ElementId>, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .text_size(px(13.))
        .text_color(theme::muted())
        .cursor_pointer()
        .hover(|style| style.text_color(theme::text()))
        .child(label)
}

/// Where a card sits and what is open on it.
struct Card {
    /// Index in the model's rows, which messages carry.
    index: usize,
    /// "Remove?" is asked.
    removing: bool,
    /// Its settings are open.
    expanded: bool,
    /// Lowest priority (no "Move down").
    last: bool,
}

fn addon_card(
    card: Card,
    row: &AddonRow,
    logo: Option<Arc<Image>>,
    cx: &mut Context<AddonsScreen>,
) -> impl IntoElement {
    let Card {
        index,
        removing,
        expanded,
        last,
    } = card;
    let (color, health) = health_text(row);
    let top = div()
        .flex()
        .items_center()
        .gap_3p5()
        .child(poster::logo_block(&row.name, 52., logo))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(row.name.clone()),
                        )
                        .children(row.local.then(|| tag("local"))),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(format!("v{}", row.version.trim_start_matches('v'))),
                ),
        );
    let provides = row.provides();
    let body = div()
        .flex()
        .flex_col()
        .gap_2p5()
        .text_size(px(14.))
        .text_color(theme::secondary())
        .children(
            row.description
                .as_ref()
                .map(|text| div().line_height(px(21.)).child(text.clone())),
        )
        .when(!provides.is_empty(), |body| {
            body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .children(provides.into_iter().map(chip)),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
                .child(health),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(scopes_text(row)),
        );
    let bottom: Div = if removing {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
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
        let toggle = if row.enabled {
            pill(("toggle", index), "On", true, false)
        } else {
            pill(("toggle", index), "Off", false, false)
        };
        let configure = match &row.configure {
            Configure::None => None,
            Configure::Optional(_) => Some(
                link(("configure", index), "Configure")
                    .on_click(AddonsScreen::on(Msg::Configure(index), cx))
                    .into_any_element(),
            ),
            Configure::Required(_) => Some(
                button(("configure", index), "Configure first", Kind::Primary)
                    .h(px(30.))
                    .text_size(px(13.))
                    .on_click(AddonsScreen::on(Msg::Configure(index), cx))
                    .into_any_element(),
            ),
        };
        div()
            .flex()
            .items_center()
            .gap_4()
            .children(configure)
            .child(
                link(
                    ("settings", index),
                    if expanded { "Close" } else { "Settings" },
                )
                .on_click(AddonsScreen::on(Msg::ToggleSettings(index), cx)),
            )
            .child(
                link(("remove", index), "Remove")
                    .on_click(AddonsScreen::on(Msg::AskRemove(index), cx)),
            )
            .child(div().flex_1())
            .child(toggle.on_click(AddonsScreen::on(Msg::ToggleEnabled(index), cx)))
    };
    let settings = expanded.then(|| settings_panel(index, row, last, cx));
    div()
        .flex()
        .flex_col()
        .gap_4()
        .min_w_0()
        .p(px(22.))
        .rounded(px(12.))
        .bg(theme::surface())
        .border_1()
        .border_color(if expanded {
            theme::border_button()
        } else {
            theme::border_card()
        })
        .child(top)
        .child(body.when(!row.enabled, |body| body.opacity(0.6)))
        .child(
            div()
                .pt_3p5()
                .border_t_1()
                .border_color(theme::border_card())
                .child(bottom),
        )
        .children(settings)
}

/// Per-addon settings: which resources it may receive, the file hash, priority and
/// refresh.
fn settings_panel(index: usize, row: &AddonRow, last: bool, cx: &mut Context<AddonsScreen>) -> Div {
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
    let mut scopes = div().flex().flex_wrap().gap_1p5();
    for (position, kind) in scope_kinds().into_iter().enumerate() {
        let allowed = row.allows(&kind);
        let label = scope_label(&kind);
        scopes = scopes.child(
            pill(("scope", index * 8 + position), label, allowed, true)
                .on_click(AddonsScreen::on(Msg::ToggleScope(index, kind), cx)),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_4()
        .pt_3p5()
        .border_t_1()
        .border_color(theme::border_card())
        .child(label_line("RECEIVES"))
        .child(scopes)
        .child(
            check_row(
                ("hash", index),
                row.send_video_hash,
                "Send the video file hash: better subtitle matches, but it tells the addon \
                 which file you play",
            )
            .on_click(AddonsScreen::on(Msg::ToggleHash(index), cx)),
        )
        .when(!row.home_rows.is_empty(), |panel| {
            panel.child(label_line("ADDS TO HOME")).child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_size(px(13.))
                    .text_color(theme::secondary())
                    .children(row.home_rows.iter().map(|name| div().child(name.clone()))),
            )
        })
        .child(label_line("PRIORITY"))
        .child(div().flex().flex_wrap().gap_2().child(up).child(down))
        .child(
            div().child(
                button(("refresh", index), "Refresh manifest", Kind::Ghost)
                    .on_click(AddonsScreen::on(Msg::Refresh(index), cx)),
            ),
        )
}

fn label_line(text: &'static str) -> Div {
    div()
        .font_family(theme::MONO)
        .text_size(px(11.))
        .text_color(theme::muted())
        .child(text)
}

/// A checkbox with a label; the caller adds `.on_click(..)`.
fn check_row(id: impl Into<ElementId>, checked: bool, label: &'static str) -> Stateful<Div> {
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
                    theme::border_button()
                })
                .when(checked, |mark| {
                    mark.bg(theme::accent())
                        .child(div().size(px(6.)).rounded_full().bg(theme::ink()))
                }),
        )
        .child(label)
}

fn danger_button(id: impl Into<ElementId>, label: &'static str) -> Stateful<Div> {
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

fn lines(values: &[String], color: Rgba) -> Div {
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
        .w(px(540.))
        .p_6()
        .rounded(px(14.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_card())
        .child(
            div()
                .flex()
                .items_center()
                .gap_3p5()
                .child(poster::logo_block(&preview.name, 52., None))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(preview.name.clone()),
                        )
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .child(format!("{} · {}", preview.version, preview.domain)),
                        ),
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
        .bg(theme::scrim())
        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation()
        })
        .on_mouse_up(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation()
        })
        .on_scroll(|_event, _window, cx| cx.stop_propagation())
        .child(card)
}
