//! The Settings screen of the design. The app's own settings (start screen, player,
//! subtitle size, unsupported streams, external links) are kept in the app data folder
//! (decision 010). Quality and languages belong to the engine (engine decision 045): they
//! come from its Preferences view and go back with `SetPreferences`. Options the app does
//! not have yet are drawn switched off. Shortcuts and About are real.

use duckly::model::Preferences;
use duckly::protocol::Command;
use gpui::{
    Context, Div, ElementId, EventEmitter, FontWeight, IntoElement, Render, Stateful, Window, div,
    prelude::*, px,
};

use super::model::{
    LANGUAGES, QUALITIES, audio, fallback, language_name, subtitle, with_audio, with_fallback,
    with_quality, with_subtitle,
};
use crate::action::Action;
use crate::keys;
use crate::navigator::Route;
use crate::settings::{AppSettings, PlayerChoice, StartScreen, SubtitleSize};
use crate::theme;
use crate::widgets::button::{Kind, button, pill, switch, tag};
use crate::widgets::layout::heading;

/// The sections in the left column.
const SECTIONS: [&str; 6] = [
    "General",
    "Player",
    "Streaming",
    "Addons",
    "Shortcuts",
    "About",
];

/// A language picker that is open under its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Picker {
    Subtitle,
    Fallback,
    Audio,
}

/// The settings screen entity.
pub struct SettingsScreen {
    section: usize,
    settings: AppSettings,
    /// The engine's preferences; `None` until its view arrives (or without an engine).
    prefs: Option<Preferences>,
    picker: Option<Picker>,
}

impl Default for SettingsScreen {
    fn default() -> Self {
        // The design opens on Player.
        Self {
            section: 1,
            settings: AppSettings::default(),
            prefs: None,
            picker: None,
        }
    }
}

impl SettingsScreen {
    /// The engine's current preferences.
    pub fn preferences_arrived(&mut self, prefs: Preferences, cx: &mut Context<Self>) {
        if self.prefs.as_ref() != Some(&prefs) {
            self.prefs = Some(prefs);
            cx.notify();
        }
    }

    /// Sends new preferences to the engine; shown at once, confirmed by its view.
    fn set_prefs(&mut self, prefs: Preferences, cx: &mut Context<Self>) {
        self.prefs = Some(prefs.clone());
        self.picker = None;
        cx.emit(Action::Dispatch(Command::SetPreferences(prefs)));
        cx.notify();
    }

    fn toggle_picker(&mut self, picker: Picker, cx: &mut Context<Self>) {
        self.picker = if self.picker == Some(picker) {
            None
        } else {
            Some(picker)
        };
        cx.notify();
    }

    /// A dropdown showing `value`; opens its language list under the row.
    fn language_select(
        &self,
        picker: Picker,
        value: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let open = self.picker == Some(picker);
        select(value)
            .id(match picker {
                Picker::Subtitle => "pick-subtitle",
                Picker::Fallback => "pick-fallback",
                Picker::Audio => "pick-audio",
            })
            .cursor_pointer()
            .when(open, |select| select.border_color(theme::accent()))
            .on_click(cx.listener(move |this, _event, _window, cx| this.toggle_picker(picker, cx)))
    }

    /// The language list of an open picker, as pills.
    fn language_list(&self, picker: Picker, cx: &mut Context<Self>) -> Option<Div> {
        let prefs = self.prefs.as_ref()?;
        if self.picker != Some(picker) {
            return None;
        }
        let current = match picker {
            Picker::Subtitle => subtitle(prefs),
            Picker::Fallback => fallback(prefs),
            Picker::Audio => audio(prefs),
        };
        let mut list = div().flex().flex_wrap().gap_1p5().pb(px(18.));
        if picker == Picker::Fallback {
            list = list.child(pill("lang-none", "None", current.is_none(), true).on_click(
                cx.listener(|this, _event, _window, cx| {
                    if let Some(prefs) = &this.prefs {
                        let next = with_fallback(prefs, None);
                        this.set_prefs(next, cx);
                    }
                }),
            ));
        }
        for (index, (code, name)) in LANGUAGES.iter().enumerate() {
            let code: &'static str = code;
            list = list.child(
                pill(("lang", index), *name, current == Some(code), true).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        if let Some(prefs) = &this.prefs {
                            let next = match picker {
                                Picker::Subtitle => with_subtitle(prefs, code),
                                Picker::Fallback => with_fallback(prefs, Some(code)),
                                Picker::Audio => with_audio(prefs, code),
                            };
                            this.set_prefs(next, cx);
                        }
                    },
                )),
            );
        }
        Some(list)
    }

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
            .px_5()
            .py_10()
            .border_r_1()
            .border_color(theme::white(0.07))
            .child(
                div()
                    .pl(px(14.))
                    .pb_5()
                    .child(heading("Settings").text_size(px(34.)).line_height(px(38.))),
            );
        for (index, label) in SECTIONS.iter().enumerate() {
            let selected = index == self.section;
            nav = nav.child(
                div()
                    .id(("settings-section", index))
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(px(12.))
                    .text_size(px(14.))
                    .cursor_pointer()
                    .when(selected, |item| {
                        item.bg(theme::white(0.08)).font_weight(FontWeight::MEDIUM)
                    })
                    .when(!selected, |item| {
                        item.text_color(theme::secondary())
                            .hover(|style| style.bg(theme::white(0.04)))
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
                .px(px(14.))
                .font_family(theme::MONO)
                .text_size(px(11.))
                .text_color(theme::faint())
                .child(format!(
                    "Duckly {} · settings stored locally",
                    env!("CARGO_PKG_VERSION")
                )),
        );
        let body = match self.section {
            0 => self.general(cx),
            1 => self.player(cx),
            2 => self.streaming(cx),
            3 => addons(cx),
            4 => shortcuts(),
            _ => about(),
        };
        div().flex().flex_1().min_h_0().child(nav).child(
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
                segment(
                    ("start", index),
                    label,
                    self.settings.start_screen == choice,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.change(|settings| settings.start_screen = choice, cx)
                })),
            );
        }
        page().child(group(
            "Appearance",
            vec![
                row(
                    "Theme",
                    Some("The design has one theme"),
                    off(fixed(&["Dark"])),
                ),
                row(
                    "Interface language",
                    Some("Only English for now"),
                    off(select("English".to_owned())),
                ),
                row(
                    "Start screen",
                    Some("Automatic: Home once an addon is installed, Addons before that"),
                    control,
                ),
            ],
        ))
    }

    fn player(&self, cx: &mut Context<Self>) -> Div {
        let players = [
            PlayerChoice::Automatic,
            PlayerChoice::BuiltIn,
            PlayerChoice::Iina,
            PlayerChoice::Mpv,
            PlayerChoice::System,
        ];
        let mut player = segments();
        for (index, (choice, label)) in players
            .into_iter()
            .zip(["Automatic", "Duckly", "IINA", "mpv", "System"])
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
        let sizes = [
            SubtitleSize::Small,
            SubtitleSize::Medium,
            SubtitleSize::Large,
        ];
        let mut size = segments();
        for (index, (choice, label)) in sizes
            .into_iter()
            .zip(["Small", "Medium", "Large"])
            .enumerate()
        {
            size = size.child(
                segment(
                    ("sub-size", index),
                    label,
                    self.settings.subtitle_size == choice,
                )
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.change(|settings| settings.subtitle_size = choice, cx)
                })),
            );
        }
        // The design's order: subtitles first, then playback.
        page()
            .child(group(
                "Subtitles",
                vec![
                    row(
                        "Preferred language",
                        Some("Picked automatically when available from your subtitle addons"),
                        self.language_row(Picker::Subtitle, cx),
                    )
                    .children(self.language_list(Picker::Subtitle, cx)),
                    row(
                        "Fallback language",
                        Some("Used when the preferred one isn't found"),
                        self.language_row(Picker::Fallback, cx),
                    )
                    .children(self.language_list(Picker::Fallback, cx)),
                    row("Text size", Some("In Duckly and mpv"), size),
                ],
            ))
            .child(group(
                "Playback",
                vec![
                    row(
                        "Player",
                        Some(
                            "Automatic: Duckly's own player when libmpv is there, else IINA, \
                             then mpv, then the system player. Duckly and mpv report progress \
                             for Continue watching",
                        ),
                        player,
                    ),
                    row(
                        "Preferred quality",
                        Some("Streams matching this are listed first"),
                        self.quality(cx),
                    ),
                    row(
                        "Audio language",
                        Some("Streams with this audio rank higher"),
                        self.language_row(Picker::Audio, cx),
                    )
                    .children(self.language_list(Picker::Audio, cx)),
                    row(
                        "Autoplay next episode",
                        Some("Duckly's player starts the next episode at the end"),
                        self.autoplay(cx),
                    ),
                    row(
                        "Hardware-accelerated decoding",
                        Some("Duckly's player uses it when the system offers it safely"),
                        off(switch(true)),
                    ),
                ],
            ))
    }

    /// Quality segments from the engine's preferences, or switched off without them.
    fn quality(&self, cx: &mut Context<Self>) -> Div {
        let Some(prefs) = &self.prefs else {
            return off(fixed(&["4K", "1080p", "720p", "Auto"]));
        };
        let mut control = segments();
        for (index, (label, quality)) in QUALITIES.iter().enumerate() {
            let quality = *quality;
            control = control.child(
                segment(("quality", index), label, prefs.quality == quality).on_click(cx.listener(
                    move |this, _event, _window, cx| {
                        if let Some(prefs) = &this.prefs {
                            let next = with_quality(prefs, quality);
                            this.set_prefs(next, cx);
                        }
                    },
                )),
            );
        }
        control
    }

    /// A language dropdown for `picker`, or a switched-off one without preferences.
    fn language_row(&self, picker: Picker, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(prefs) = &self.prefs else {
            return off(select("English".to_owned())).into_any_element();
        };
        let code = match picker {
            Picker::Subtitle => subtitle(prefs),
            Picker::Fallback => fallback(prefs),
            Picker::Audio => audio(prefs),
        };
        let value = code.map_or_else(|| "None".to_owned(), language_name);
        self.language_select(picker, value, cx).into_any_element()
    }

    /// The autoplay switch.
    fn autoplay(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.settings.autoplay_next;
        switch(on)
            .id("autoplay-next")
            .cursor_pointer()
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.change(|settings| settings.autoplay_next = !on, cx)
            }))
    }

    fn streaming(&self, cx: &mut Context<Self>) -> Div {
        let unsupported = self.settings.show_unsupported;
        let ask = self.settings.ask_external;
        let delete = self.settings.delete_watched;
        let mut cache = segments();
        for (index, (gb, label)) in crate::settings::CACHE_SIZES
            .into_iter()
            .zip(["5 GB", "10 GB", "20 GB", "50 GB"])
            .enumerate()
        {
            cache = cache.child(
                segment(("cache", index), label, self.settings.cache_gb == gb).on_click(
                    cx.listener(move |this, _event, _window, cx| {
                        this.change(|settings| settings.cache_gb = gb, cx)
                    }),
                ),
            );
        }
        page().child(group(
            "Streams",
            vec![
                row(
                    "Show streams this build cannot play",
                    Some("They are listed, dimmed, under the playable ones"),
                    switch(unsupported)
                        .id("unsupported")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.change(|settings| settings.show_unsupported = !unsupported, cx)
                        })),
                ),
                row(
                    "Delete downloads after watching",
                    Some("A download watched to the end goes a few minutes later, unless you keep it"),
                    switch(delete)
                        .id("delete-watched")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.change(|settings| settings.delete_watched = !delete, cx)
                        })),
                ),
                row(
                    "Downloads cache",
                    Some("Most space downloads you do not keep may take. Applies when Duckly starts again"),
                    cache,
                ),
                row(
                    "Ask before opening external links",
                    Some("Some addons offer a web page instead of a video"),
                    switch(ask)
                        .id("ask-external")
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.change(|settings| settings.ask_external = !ask, cx)
                        })),
                ),
            ],
        ))
    }
}

fn page() -> Div {
    div().flex().flex_col().gap_8()
}

/// A titled card of settings (design 08): a mono uppercase label, then the rows in a
/// rounded card with hairlines between them.
fn group(label: &'static str, rows: Vec<Div>) -> Div {
    let mut card = div()
        .flex()
        .flex_col()
        .rounded(px(16.))
        .bg(theme::white(0.035))
        .border_1()
        .border_color(theme::white(0.08));
    for (index, row) in rows.into_iter().enumerate() {
        card = card.child(row.when(index > 0, |row| {
            row.border_t_1().border_color(theme::white(0.07))
        }));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .pl(px(20.))
                .font_family(theme::MONO)
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(label.to_uppercase()),
        )
        .child(card)
}

/// A control that does nothing yet: drawn faded.
fn off(control: Div) -> Div {
    control.opacity(0.45)
}

/// One preference: name and help on the left, a control on the right. A row may get
/// more below it with `.children(..)` (an open language list).
fn row(name: &'static str, help: Option<&'static str>, control: impl IntoElement) -> Div {
    div().flex().flex_col().px(px(20.)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_6()
            .py(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    )
                    .children(help.map(|help| {
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(help)
                    })),
            )
            .child(div().flex_none().child(control)),
    )
}

/// A closed dropdown showing its value: the design's 36 px pill.
fn select(value: String) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2p5()
        .h(px(36.))
        .min_w(px(170.))
        .pl_4()
        .pr(px(14.))
        .rounded(px(18.))
        .bg(theme::white(0.05))
        .border_1()
        .border_color(theme::white(0.1))
        .text_size(px(13.))
        .child(value)
        .child(div().text_color(theme::muted()).child("▾"))
}

/// The well of a segmented control.
fn segments() -> Div {
    div()
        .flex()
        .p(px(3.))
        .rounded(px(18.))
        .bg(theme::black(0.25))
        .border_1()
        .border_color(theme::white(0.07))
        .text_size(px(12.))
}

/// One clickable segment. The caller adds `.on_click(..)`.
fn segment(id: impl Into<ElementId>, label: &'static str, selected: bool) -> Stateful<Div> {
    let segment = div()
        .id(id)
        .px_3()
        .py(px(5.))
        .rounded(px(15.))
        .cursor_pointer()
        .child(label);
    if selected {
        segment
            .bg(theme::white(0.12))
            .font_weight(FontWeight::MEDIUM)
    } else {
        segment
            .text_color(theme::secondary())
            .hover(|style| style.text_color(theme::text()))
    }
}

/// A segmented control that cannot be changed, the last segment shown as chosen.
fn fixed(options: &[&'static str]) -> Div {
    let mut control = segments();
    for (index, option) in options.iter().enumerate() {
        let segment = div().px_3().py(px(5.)).rounded(px(15.)).child(*option);
        control = control.child(if index + 1 == options.len() {
            segment
                .bg(theme::white(0.12))
                .font_weight(FontWeight::MEDIUM)
        } else {
            segment.text_color(theme::secondary())
        });
    }
    control
}

fn addons(cx: &mut Context<SettingsScreen>) -> Div {
    page().child(group(
        "Addons",
        vec![row(
            "Installed addons",
            Some(
                "Install, order, switch off and remove addons on the Addons screen. Duckly \
                 ships with none and suggests none.",
            ),
            button("settings-addons", "Manage addons", Kind::Ghost).on_click(
                cx.listener(|_this, _event, _window, cx| cx.emit(Action::Navigate(Route::Addons))),
            ),
        )],
    ))
}

fn shortcuts() -> Div {
    let rows = keys::listing()
        .into_iter()
        .map(|(combo, what)| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(20.))
                .py_4()
                .child(div().text_size(px(14.)).child(what))
                .child(tag(combo))
        })
        .collect();
    page().child(group("Keyboard", rows))
}

fn about() -> Div {
    let line = |name: &'static str, value: String| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_6()
            .px(px(20.))
            .py_4()
            .child(div().text_size(px(14.)).child(name))
            .child(
                div()
                    .font_family(theme::MONO)
                    .text_size(px(12.))
                    .text_color(theme::secondary())
                    .child(value),
            )
    };
    page().child(group(
        "Duckly",
        vec![
            line("Version", env!("CARGO_PKG_VERSION").to_owned()),
            line(
                "Data",
                "data.db (engine) and app-settings.conf (this app)".to_owned(),
            ),
            line("Built-in addons", "none".to_owned()),
            line(
                "Fonts",
                "Instrument Sans, JetBrains Mono (SIL OFL)".to_owned(),
            ),
            line(
                "Player",
                "libmpv and FFmpeg (LGPL), see THIRD-PARTY-NOTICES".to_owned(),
            ),
            line("Copyright", "© 2026 Nikola Nedeljkovic".to_owned()),
        ],
    ))
}
