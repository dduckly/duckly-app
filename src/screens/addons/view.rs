//! GPUI view of the addons screen (design screens 03 and 04).
//!
//! - The grid: "Addons" with its count, filter pills with counts, the manifest field with
//!   Install, and the installed addons as equal cards (logo, name, version, a description
//!   of at most three lines, what it provides and an On/Off button).
//! - A card opens the addon's page: a large logo and the whole description, Configure,
//!   On/Off and Remove, what it provides and adds to Home, its health, and its settings.
//! - The install preview dialog.
//!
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
use crate::widgets::layout::heading;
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
        let page = match self.model.opened() {
            Some((index, row)) => {
                let row = row.clone();
                self.detail_page(index, &row, cx)
            }
            None => self.grid_page(cx),
        };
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
    /// Back from an addon's page to the grid. True when there was a page to leave (the
    /// root asks on Esc and when Addons is clicked in the top bar).
    pub fn show_grid(&mut self, cx: &mut Context<Self>) -> bool {
        if self.model.opened().is_none() {
            return false;
        }
        self.send(Msg::Close, cx);
        true
    }

    fn logo(&self, row: &AddonRow, cx: &Context<Self>) -> Option<Arc<Image>> {
        row.logo
            .as_ref()
            .and_then(|url| self.posters.read(cx).get(url))
    }

    fn want_logos(&self, urls: Vec<Url>, cx: &mut Context<Self>) {
        if !urls.is_empty() {
            self.posters.update(cx, |posters, cx| posters.want(urls, cx));
        }
    }

    /// Design screen 03.
    fn grid_page(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut page = div()
            .id("addons")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_7()
            .px_12()
            .pt_10()
            .pb_12()
            .child(self.header(cx))
            .children(self.install_status());
        if !self.model.is_loaded() {
            page = page.child(skeleton::cards("addons-sk", 3));
        } else if self.model.is_empty() {
            page = page.child(first_run());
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
        let cards: Vec<(usize, AddonRow, Option<Arc<Image>>)> = shown
            .into_iter()
            .map(|(index, row)| (index, row.clone(), self.logo(row, cx)))
            .collect();
        self.want_logos(logos, cx);
        // Cards in a row share its height (the grid stretches them), as in the design.
        let mut grid = div().grid().grid_cols(3).gap_4();
        for (index, row, logo) in cards {
            grid = grid.child(addon_card(index, &row, logo, cx));
        }
        page.child(grid)
    }

    /// Design screen 04.
    fn detail_page(&mut self, index: usize, row: &AddonRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let logo = self.logo(row, cx);
        self.want_logos(row.logo.iter().cloned().collect(), cx);
        let removing = self.model.removing() == Some(&row.id);
        let last = index + 1 == self.model.rows().len();
        let position = format!("{} of {}", index + 1, self.model.rows().len());
        div()
            .id("addon-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_9()
            .px_12()
            .pt_8()
            .pb_12()
            .child(
                div().flex().child(
                    link("addon-back", "← Addons").on_click(Self::on(Msg::Close, cx)),
                ),
            )
            .child(detail_hero(index, row, logo, removing, cx))
            .child(
                div()
                    .flex()
                    .gap_12()
                    .items_start()
                    .child(detail_facts(row))
                    .child(settings_panel(index, row, last, &position, cx)),
            )
    }

    /// "Addons" with its count, the filter pills, and the manifest field with Install.
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let submit = if self.model.busy() {
            loading_button("install", "Fetching…")
        } else {
            outline_pill("install", "Install").on_click(Self::on(Msg::Submit, cx))
        };
        let count = self.model.rows().len();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_3()
                    .child(heading("Addons"))
                    .child(
                        div()
                            .pb(px(7.))
                            .font_family(theme::MONO)
                            .text_size(px(13.))
                            .text_color(theme::muted())
                            .child(count.to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(self.filters(cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(div().flex().w(px(360.)).child(self.input.clone()))
                            .child(submit),
                    ),
            )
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
    }

    /// The result of the last install.
    fn install_status(&self) -> Option<Div> {
        match self.model.install() {
            Install::Failed(message) => Some(notice(message.clone(), theme::danger())),
            Install::Installed(name) => Some(notice(format!("{name} is installed."), theme::ok())),
            _ => None,
        }
    }

    /// The design's 30 px pills, each with a mono count.
    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let mut pills = div().flex().flex_wrap().gap_2();
        for (index, filter) in Filter::ALL.into_iter().enumerate() {
            let count = self.model.count(filter);
            // "Off" only matters when something is switched off.
            if filter == Filter::Off && count == 0 && self.model.filter() != Filter::Off {
                continue;
            }
            pills = pills.child(
                filter_pill(
                    ("addons-filter", index),
                    filter.label(),
                    count,
                    filter == self.model.filter(),
                )
                .on_click(Self::on(Msg::Filter(filter), cx)),
            );
        }
        pills
    }
}

/// A 30 px filter pill with a count after the label.
fn filter_pill(
    id: impl Into<ElementId>,
    label: &'static str,
    count: usize,
    selected: bool,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(30.))
        .px(px(14.))
        .rounded(px(15.))
        .text_size(px(13.))
        .cursor_pointer()
        .child(label)
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(11.))
                .opacity(0.6)
                .child(count.to_string()),
        );
    if selected {
        base.bg(theme::text())
            .text_color(theme::bg())
            .font_weight(FontWeight::MEDIUM)
    } else {
        base.border_1()
            .border_color(theme::border_pill())
            .text_color(theme::secondary())
            .hover(|style| style.border_color(theme::muted()).text_color(theme::text()))
    }
}

/// An outlined pill button ("Install", "Configure", "On").
fn outline_pill(id: impl Into<ElementId>, label: impl Into<gpui::SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(36.))
        .px(px(18.))
        .rounded_full()
        .border_1()
        .border_color(theme::border_button())
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(theme::surface_hi()).border_color(theme::muted()))
        .child(label.into())
}

/// The On/Off button of a card: outlined "On" while it works, accent "Off" when it
/// is switched off, so a switched-off addon stands out.
fn power_pill(id: impl Into<ElementId>, enabled: bool, height: f32) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_1p5()
        .h(px(height))
        .px(px(14.))
        .rounded_full()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer();
    if enabled {
        base.border_1()
            .border_color(theme::border_button())
            .hover(|style| style.bg(theme::surface_hi()))
            .child(div().size(px(6.)).rounded_full().bg(theme::ok()))
            .child("On")
    } else {
        base.bg(theme::surface_hi())
            .text_color(theme::muted())
            .hover(|style| style.text_color(theme::text()))
            .child("Off")
    }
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

/// A quiet text button.
fn link(id: impl Into<ElementId>, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .text_size(px(13.))
        .text_color(theme::muted())
        .cursor_pointer()
        .hover(|style| style.text_color(theme::text()))
        .child(label)
}

/// One card of the grid (design 03). The whole card opens the addon's page; the
/// On/Off button switches it without opening anything.
fn addon_card(
    index: usize,
    row: &AddonRow,
    logo: Option<Arc<Image>>,
    cx: &mut Context<AddonsScreen>,
) -> impl IntoElement {
    let (color, _) = health_text(row);
    let note = match (&row.configure, row.enabled) {
        (Configure::Required(_), _) => Some(("Needs setup", theme::warn())),
        (_, true) if row.health == HealthState::Down => Some(("Down", theme::danger())),
        _ => None,
    };
    let top = div()
        .flex()
        .items_center()
        .gap_3p5()
        .child(poster::logo_block(&row.name, 48., logo))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(row.name.clone()),
                        )
                        .children(row.local.then(|| tag("local"))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .text_color(theme::muted())
                        .child(div().size(px(6.)).flex_none().rounded_full().bg(color))
                        .child(format!("v{}", row.version.trim_start_matches('v'))),
                ),
        );
    let description = div()
        .h(px(63.))
        .overflow_hidden()
        .text_size(px(14.))
        .line_height(px(21.))
        .text_color(theme::secondary())
        .child(
            row.short_description()
                .unwrap_or_else(|| "No description.".to_owned()),
        );
    let provides = row.provides().join(" · ");
    let footer = div()
        .flex()
        .items_center()
        .gap_3()
        .pt_3p5()
        .border_t_1()
        .border_color(theme::border_card())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(if provides.is_empty() {
                    "Provides nothing".to_owned()
                } else {
                    provides
                }),
        )
        .children(note.map(|(text, color)| {
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(color)
                .child(text)
        }))
        .child(
            power_pill(("toggle", index), row.enabled, 32.).on_click(cx.listener(
                move |this, _event, _window, cx| {
                    cx.stop_propagation();
                    this.send(Msg::ToggleEnabled(index), cx);
                },
            )),
        );
    div()
        .id(("addon-card", index))
        .flex()
        .flex_col()
        .gap(px(14.))
        .min_w_0()
        .p(px(20.))
        .rounded(px(16.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_card())
        .cursor_pointer()
        .hover(|style| style.border_color(theme::border_button()))
        .on_click(AddonsScreen::on(Msg::Open(index), cx))
        .child(top.when(!row.enabled, |top| top.opacity(0.6)))
        .child(description.when(!row.enabled, |text| text.opacity(0.6)))
        .child(footer)
}

/// The top of an addon's page (design 04): logo, name, version, the whole
/// description, and its buttons.
fn detail_hero(
    index: usize,
    row: &AddonRow,
    logo: Option<Arc<Image>>,
    removing: bool,
    cx: &mut Context<AddonsScreen>,
) -> Div {
    let (color, health) = health_text(row);
    let configure = match &row.configure {
        Configure::None => None,
        Configure::Optional(_) => Some(
            outline_pill(("configure", index), "Configure")
                .h(px(44.))
                .on_click(AddonsScreen::on(Msg::Configure(index), cx)),
        ),
        Configure::Required(_) => Some(
            outline_pill(("configure", index), "Configure first")
                .h(px(44.))
                .bg(theme::accent())
                .text_color(theme::ink())
                .border_color(theme::accent())
                .on_click(AddonsScreen::on(Msg::Configure(index), cx)),
        ),
    };
    let actions: Div = if removing {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(theme::danger())
                    .pr_2()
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
            .gap_3()
            .children(configure)
            .child(
                power_pill(("toggle", index), row.enabled, 44.)
                    .px(px(20.))
                    .on_click(AddonsScreen::on(Msg::ToggleEnabled(index), cx)),
            )
            .child(
                outline_pill(("remove", index), "Remove")
                    .h(px(44.))
                    .text_color(theme::danger())
                    .on_click(AddonsScreen::on(Msg::AskRemove(index), cx)),
            )
    };
    div()
        .flex()
        .items_start()
        .gap_8()
        .child(poster::logo_block(&row.name, 112., logo))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(44.))
                                .line_height(px(50.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(row.name.clone()),
                        )
                        .children(row.local.then(|| tag("local"))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(format!("v{}", row.version.trim_start_matches('v')))
                        .child("·")
                        .child(div().size(px(7.)).rounded_full().bg(color))
                        .child(health),
                )
                .children(row.description.as_ref().map(|text| {
                    div()
                        .max_w(px(720.))
                        .text_size(px(16.))
                        .line_height(px(25.))
                        .text_color(theme::secondary())
                        .child(text.clone())
                }))
                .child(div().pt_3().child(actions)),
        )
}

/// The left column of an addon's page: what it provides, what it adds to Home and
/// which kinds of titles it handles.
fn detail_facts(row: &AddonRow) -> Div {
    let provides = row.provides();
    let mut pills = div().flex().flex_wrap().gap_2();
    for label in &provides {
        pills = pills.child(fact_pill(label.clone(), false));
    }
    if !row.serves(&duckly::model::ResourceKind::Stream) {
        pills = pills.child(fact_pill("No streams".to_owned(), true));
    }
    let rows = if row.home_rows.is_empty() {
        div()
            .text_size(px(13.))
            .text_color(theme::muted())
            .child("Nothing; it has no rows for Home.")
    } else {
        let mut list = div()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .border_1()
            .border_color(theme::border_card())
            .bg(theme::surface());
        for (position, name) in row.home_rows.iter().enumerate() {
            let (title, kind) = name
                .rsplit_once(" · ")
                .map_or((name.as_str(), ""), |(title, kind)| (title, kind));
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .when(position > 0, |line| {
                        line.border_t_1().border_color(theme::border_card())
                    })
                    .child(
                        div()
                            .text_size(px(14.))
                            .truncate()
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(theme::MONO)
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .child(kind.to_owned()),
                    ),
            );
        }
        list
    };
    div()
        .flex()
        .flex_col()
        .gap_4()
        .w(px(400.))
        .flex_none()
        .child(label_line("PROVIDES"))
        .child(pills)
        .when(!row.types.is_empty(), |column| {
            column
                .child(label_line("HANDLES"))
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(theme::secondary())
                        .child(row.types.join(" · ")),
                )
        })
        .child(label_line("ADDS TO HOME"))
        .child(rows)
}

/// A 28 px read-only pill; `missing` is the dashed "No streams".
fn fact_pill(label: String, missing: bool) -> Div {
    let base = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(28.))
        .px_3()
        .rounded_full()
        .text_size(px(13.));
    if missing {
        base.border_1()
            .border_color(theme::border_pill())
            .text_color(theme::muted())
            .child(label)
    } else {
        base.bg(theme::surface_hi())
            .text_color(theme::text_soft())
            .child(label)
    }
}

/// The right column of an addon's page: which resources it may receive, the file
/// hash, priority and refresh.
fn settings_panel(
    index: usize,
    row: &AddonRow,
    last: bool,
    position: &str,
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
    let mut scopes = div().flex().flex_wrap().gap_1p5();
    for (number, kind) in scope_kinds().into_iter().enumerate() {
        let allowed = row.allows(&kind);
        let label = scope_label(&kind);
        scopes = scopes.child(
            pill(("scope", index * 8 + number), label, allowed, true)
                .on_click(AddonsScreen::on(Msg::ToggleScope(index, kind), cx)),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_4()
        .flex_1()
        .min_w_0()
        .max_w(px(560.))
        .p(px(24.))
        .rounded(px(16.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_card())
        .child(label_line("RECEIVES"))
        .child(scopes)
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(scopes_text(row)),
        )
        .child(
            check_row(
                ("hash", index),
                row.send_video_hash,
                "Send the video file hash: better subtitle matches, but it tells the addon \
                 which file you play",
            )
            .on_click(AddonsScreen::on(Msg::ToggleHash(index), cx)),
        )
        .child(label_line("PRIORITY"))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(up)
                .child(down)
                .child(
                    div()
                        .pl_2()
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(position.to_owned()),
                ),
        )
        .child(label_line("MANIFEST"))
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
