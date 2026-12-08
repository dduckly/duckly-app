//! The Settings screen of the design. The app's own settings (start screen, player,
//! subtitle size, unsupported streams, external links) work and are kept in the app data
//! folder. The ranking preferences belong to the engine (engine decision 045) and are
//! shown switched off until the engine offers them; so are the options the app does not
//! have yet. Shortcuts and About are real.

use gpui::{
    Context, Div, ElementId, EventEmitter, FontWeight, IntoElement, Render, Stateful, Window,
    div, prelude::*, px,
};

use crate::action::Action;
use crate::keys;
use crate::navigator::Route;
use crate::settings::{AppSettings, PlayerChoice, StartScreen, SubtitleSize};
use crate::theme;
use crate::widgets::button::{Kind, button, tag};
use crate::widgets::layout::{heading, section_label};

/// The sections in the left column.
const SECTIONS: [&str; 6] = [
    "General",
    "Player",
    "Streaming",
    "Addons",
    "Shortcuts",
    "About",
];

/// Why a ranking preference is switched off.
const NEEDS_ENGINE: &str = "Comes with the engine's preferences (decision 045)";

/// The settings screen entity.
pub struct SettingsScreen {
    section: usize,
    settings: AppSettings,
}

impl Default for SettingsScreen {
    fn default() -> Self {
        // The design opens on Player.
        Self {
            section: 1,
            settings: AppSettings::default(),
        }
    }
}

impl SettingsScreen {
    /// The settings as loaded at start.
    pub fn set_settings(&mut self, settings: AppSettings) {
        self.settings = settings;
    }

    /// Changes one setting and asks the root to keep it.
    fn change(&mut self, edit: impl FnOnce(&mut AppSettings), cx: &mut Context<Self>) {
        edit(&mut self.settings);
        cx.emit(Action::SaveSettings(self.settings.clone()));
        cx.notify();
    }
}

impl EventEmitter<Action> for SettingsScreen {}

impl Render for SettingsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut nav = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_none()
            .w(px(280.))
            .h_full()
            .px_6()
            .py_10()
            .border_r_1()
            .border_color(theme::border())
            .child(div().pl_3().pb_5().child(heading("Settings")));
        for (index, label) in SECTIONS.iter().enumerate() {
            let selected = index == self.section;
            nav = nav.child(
                div()
                    .id(("settings-section", index))
                    .px_3()
                    .py_2p5()
                    .rounded(px(8.))
                    .text_size(px(15.))
                    .cursor_pointer()
                    .when(selected, |item| {
                        item.bg(theme::surface_hi()).font_weight(FontWeight::MEDIUM)
                    })
                    .when(!selected, |item| {
                        item.text_color(theme::secondary())
                            .hover(|style| style.bg(theme::surface()))
                    })
                    .child(*label)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.section = index;
                        cx.notify();
                    })),
            );
        }
        nav = nav.child(
            div()
                .mt_auto()
                .px_3()
                .font_family(theme::MONO)
                .text_size(px(11.))
                .text_color(theme::faint())
                .child(format!("Duckly {}", env!("CARGO_PKG_VERSION"))),
        );
        let body = match self.section {
            0 => self.general(cx),
            1 => self.player(cx),
            2 => self.streaming(cx),
            3 => addons(cx),
            4 => shortcuts(),
            _ => about(),
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(nav)
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .px_16()
                    .py_12()
                    .child(body.max_w(px(820.))),
            )
    }
}

impl SettingsScreen {
    fn general(&self, cx: &mut Context<Self>) -> Div {
        let start = [
            StartScreen::Automatic,
            StartScreen::Home,
            StartScreen::Library,
            StartScreen::Addons,
        ];
        let mut control = segments();
        for (index, (choice, label)) in start
            .into_iter()
            .zip(["Automatic", "Home", "Library", "Addons"])
            .enumerate()
        {
            control = control.child(
                segment(("start", index), label, self.settings.start_screen == choice).on_click(
                    cx.listener(move |this, _event, _window, cx| {
                        this.change(|settings| settings.start_screen = choice, cx)
                    }),
                ),
            );
        }
        page().child(
            group("APPEARANCE")
                .child(row(
                    "Theme",
                    Some("The design has one theme"),
                    off(fixed(&["Dark"])),
                ))
                .child(row(
                    "Interface language",
                    Some("Only English for now"),
                    off(select("English")),
                ))
                .child(row(
                    "Start screen",
                    Some("Automatic: Home once an addon is installed, Addons before that"),
                    control,
                )),
        )
    }

    fn player(&self, cx: &mut Context<Self>) -> Div {
        let players = [
            PlayerChoice::Automatic,
            PlayerChoice::Iina,
            PlayerChoice::Mpv,
            PlayerChoice::System,
        ];
        let mut player = segments();
        for (index, (choice, label)) in players
            .into_iter()
            .zip(["Automatic", "IINA", "mpv", "System"])
            .enumerate()
        {
            player = player.child(
                segment(("player", index), label, self.settings.player == choice).on_click(
                    cx.listener(move |this, _event, _window, cx| {
                        this.change(|settings| settings.player = choice, cx)
                    }),
                ),
            );
        }
        let sizes = [SubtitleSize::Small, SubtitleSize::Medium, SubtitleSize::Large];
        let mut size = segments();
        for (index, (choice, label)) in sizes
            .into_iter()
            .zip(["Small", "Medium", "Large"])
            .enumerate()
        {
            size = size.child(
                segment(("sub-size", index), label, self.settings.subtitle_size == choice)
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.change(|settings| settings.subtitle_size = choice, cx)
                    })),
            );
        }
        page()
            .child(
                group("PLAYBACK")
                    .child(row(
                        "Player",
                        Some(
                            "Automatic: IINA, then mpv, then the system player. Only mpv \
                             reports progress for Continue watching",
                        ),
                        player,
                    ))
                    .child(row(
                        "Preferred quality",
                        Some(NEEDS_ENGINE),
                        off(fixed(&["4K", "1080p", "720p", "Auto"])),
                    ))
                    .child(row(
                        "Autoplay next episode",
                        Some("Not in the app yet"),
                        off(switch(false)),
                    )),
            )
            .child(
                group("SUBTITLES")
                    .child(row("Text size", Some("In mpv"), size))
                    .child(row(
                        "Preferred language",
                        Some(NEEDS_ENGINE),
                        off(select("English")),
                    ))
                    .child(row(
                        "Fallback language",
                        Some(NEEDS_ENGINE),
                        off(select("None")),
                    )),
            )
    }

    fn streaming(&self, cx: &mut Context<Self>) -> Div {
        let unsupported = self.settings.show_unsupported;
        let ask = self.settings.ask_external;
        page().child(
            group("STREAMS")
                .child(row(
                    "Show streams this build cannot play",
                    Some("They are listed, dimmed, under the playable ones"),
                    switch(unsupported).id("unsupported").cursor_pointer().on_click(
                        cx.listener(move |this, _event, _window, cx| {
                            this.change(|settings| settings.show_unsupported = !unsupported, cx)
                        }),
                    ),
                ))
                .child(row(
                    "Ask before opening external links",
                    Some("Some addons offer a web page instead of a video"),
                    switch(ask).id("ask-external").cursor_pointer().on_click(cx.listener(
                        move |this, _event, _window, cx| {
                            this.change(|settings| settings.ask_external = !ask, cx)
                        },
                    )),
                )),
        )
    }
}

fn page() -> Div {
    div().flex().flex_col().gap_10()
}

fn group(label: &'static str) -> Div {
    div().flex().flex_col().child(section_label(label))
}

/// A control that does nothing yet: drawn faded.
fn off(control: Div) -> Div {
    control.opacity(0.45)
}

/// One preference: name and help on the left, a control on the right.
fn row(name: &'static str, help: Option<&'static str>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_6()
        .py(px(18.))
        .border_b_1()
        .border_color(theme::border())
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .children(help.map(|help| {
                    div()
                        .text_size(px(13.))
                        .text_color(theme::muted())
                        .child(help)
                })),
        )
        .child(div().flex_none().child(control))
}

/// A closed dropdown showing its value.
fn select(value: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2p5()
        .h(px(38.))
        .min_w(px(180.))
        .px_3p5()
        .rounded(px(8.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_field())
        .text_size(px(14.))
        .child(value)
        .child(div().text_color(theme::muted()).child("▾"))
}

/// The frame of a segmented control.
fn segments() -> Div {
    div()
        .flex()
        .p(px(3.))
        .rounded(px(8.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_field())
        .text_size(px(13.))
}

/// One clickable segment. The caller adds `.on_click(..)`.
fn segment(id: impl Into<ElementId>, label: &'static str, selected: bool) -> Stateful<Div> {
    let segment = div()
        .id(id)
        .px_4()
        .py(px(7.))
        .rounded(px(6.))
        .cursor_pointer()
        .child(label);
    if selected {
        segment.bg(theme::raised()).font_weight(FontWeight::MEDIUM)
    } else {
        segment
            .text_color(theme::secondary())
            .hover(|style| style.text_color(theme::text()))
    }
}

/// A segmented control that cannot be changed, first segment shown as chosen.
fn fixed(options: &[&'static str]) -> Div {
    let mut control = segments();
    for (index, option) in options.iter().enumerate() {
        let segment = div().px_4().py(px(7.)).rounded(px(6.)).child(*option);
        control = control.child(if index + 1 == options.len() || options.len() == 1 {
            segment.bg(theme::raised()).font_weight(FontWeight::MEDIUM)
        } else {
            segment.text_color(theme::secondary())
        });
    }
    control
}

/// An on/off switch.
fn switch(on: bool) -> Div {
    let knob = div().absolute().top(px(3.)).size(px(18.)).rounded_full();
    let knob = if on {
        knob.right(px(3.)).bg(theme::bg())
    } else {
        knob.left(px(3.)).bg(theme::secondary())
    };
    div()
        .relative()
        .w(px(44.))
        .h(px(24.))
        .rounded_full()
        .bg(if on { theme::accent() } else { theme::raised() })
        .child(knob)
}

fn addons(cx: &mut Context<SettingsScreen>) -> Div {
    page().child(
        group("ADDONS")
            .child(
                div()
                    .py(px(18.))
                    .text_size(px(15.))
                    .text_color(theme::secondary())
                    .child(
                        "Install, order, switch off and remove addons on the Addons screen. \
                         Duckly ships with none and suggests none.",
                    ),
            )
            .child(div().child(
                button("settings-addons", "Manage addons", Kind::Ghost).on_click(cx.listener(
                    |_this, _event, _window, cx| cx.emit(Action::Navigate(Route::Addons)),
                )),
            )),
    )
}

fn shortcuts() -> Div {
    let mut list = group("KEYBOARD");
    for (combo, what) in keys::listing() {
        list = list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .py_4()
                .border_b_1()
                .border_color(theme::border())
                .child(div().text_size(px(15.)).child(what))
                .child(tag(combo)),
        );
    }
    page().child(list)
}

fn about() -> Div {
    let line = |name: &'static str, value: String| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_6()
            .py_4()
            .border_b_1()
            .border_color(theme::border())
            .child(div().text_size(px(15.)).child(name))
            .child(
                div()
                    .font_family(theme::MONO)
                    .text_size(px(13.))
                    .text_color(theme::secondary())
                    .child(value),
            )
    };
    page().child(
        group("DUCKLY")
            .child(line("Version", env!("CARGO_PKG_VERSION").to_owned()))
            .child(line(
                "Data",
                "data.db (engine) and app-settings.conf (this app)".to_owned(),
            ))
            .child(line("Built-in addons", "none".to_owned()))
            .child(line(
                "Fonts",
                "Instrument Sans, JetBrains Mono (SIL OFL)".to_owned(),
            )),
    )
}
