//! The Settings screen of the design. Shortcuts and About are real. The preferences are a
//! layout only: the app writes nothing to disk (spec 10) and the engine has no settings
//! for them yet, so they are drawn switched off with a line that says so.

use gpui::{
    Context, Div, EventEmitter, FontWeight, IntoElement, Render, Window, div, prelude::*, px,
};

use crate::action::Action;
use crate::keys;
use crate::navigator::Route;
use crate::theme;
use crate::widgets::button::{Kind, button, tag};
use crate::widgets::layout::{heading, section_label};
use crate::widgets::notice::notice;

/// The sections in the left column.
const SECTIONS: [&str; 6] = [
    "General",
    "Player",
    "Streaming",
    "Addons",
    "Shortcuts",
    "About",
];

/// The settings screen entity.
pub struct SettingsScreen {
    section: usize,
}

impl Default for SettingsScreen {
    fn default() -> Self {
        // The design opens on Player.
        Self { section: 1 }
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
                        item.bg(theme::surface_hi())
                            .font_weight(FontWeight::MEDIUM)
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
                .child(format!(
                    "Duckly {} · nothing stored by the app",
                    env!("CARGO_PKG_VERSION")
                )),
        );
        let body = match self.section {
            0 => general(),
            1 => player(),
            2 => streaming(),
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

/// The line on every preference page: nothing here is saved yet.
fn preview_note() -> Div {
    notice(
        "Preview: Duckly does not save preferences yet, so these are switched off.",
        theme::muted(),
    )
}

fn page() -> Div {
    div().flex().flex_col().gap_10()
}

fn group(label: &'static str) -> Div {
    div().flex().flex_col().child(section_label(label))
}

/// One preference: name and help on the left, a control on the right.
fn row(name: &'static str, help: Option<&'static str>, control: Div) -> Div {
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
        .child(control.flex_none().opacity(0.5))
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

/// A segmented control with `selected` highlighted.
fn segmented(options: &[&'static str], selected: usize) -> Div {
    let mut control = div()
        .flex()
        .p(px(3.))
        .rounded(px(8.))
        .bg(theme::surface())
        .border_1()
        .border_color(theme::border_field())
        .text_size(px(13.));
    for (index, option) in options.iter().enumerate() {
        let segment = div().px_4().py(px(7.)).rounded(px(6.)).child(*option);
        control = control.child(if index == selected {
            segment.bg(theme::raised()).font_weight(FontWeight::MEDIUM)
        } else {
            segment.text_color(theme::secondary())
        });
    }
    control
}

/// An on/off switch.
fn switch(on: bool) -> Div {
    let knob = div()
        .absolute()
        .top(px(3.))
        .size(px(18.))
        .rounded_full();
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

fn general() -> Div {
    page().child(preview_note()).child(
        group("APPEARANCE")
            .child(row("Theme", None, segmented(&["Dark", "Light", "System"], 0)))
            .child(row("Interface language", None, select("English")))
            .child(row(
                "Start screen",
                Some("Home once an addon with catalogs is installed, Addons before that"),
                select("Automatic"),
            )),
    )
}

fn player() -> Div {
    page()
        .child(preview_note())
        .child(
            group("SUBTITLES")
                .child(row(
                    "Preferred language",
                    Some("Picked automatically when available from your subtitle addons"),
                    select("English"),
                ))
                .child(row(
                    "Fallback language",
                    Some("Used when the preferred one isn't found"),
                    select("None"),
                ))
                .child(row("Text size", None, segmented(&["Small", "Medium", "Large"], 1))),
        )
        .child(
            group("PLAYBACK")
                .child(row(
                    "Player",
                    Some("Streams open in IINA or mpv when installed, otherwise the system player"),
                    select("Automatic"),
                ))
                .child(row(
                    "Preferred quality",
                    Some("Streams matching this are listed first"),
                    segmented(&["4K", "1080p", "720p", "Auto"], 3),
                ))
                .child(row("Autoplay next episode", None, switch(false))),
        )
}

fn streaming() -> Div {
    page().child(preview_note()).child(
        group("STREAMS")
            .child(row(
                "Show streams this build cannot play",
                Some("Torrents and other kinds that need a gateway are listed, but not played"),
                switch(false),
            ))
            .child(row(
                "Ask before opening external links",
                Some("Some addons offer a web page instead of a video"),
                switch(true),
            )),
    )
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
            .child(line("Data", "kept by the engine in data.db".to_owned()))
            .child(line("Built-in addons", "none".to_owned()))
            .child(line(
                "Fonts",
                "Instrument Sans, JetBrains Mono (SIL OFL)".to_owned(),
            )),
    )
}
