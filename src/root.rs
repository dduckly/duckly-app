//! The root view: sidebar, top bar and the screen of the current route.
//! It executes the `Action`s the screens return.

use duckly::model::MediaRef;
use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, Render, Subscription, Window,
    WindowControlArea, div, linear_color_stop, linear_gradient, prelude::*, px,
};

use crate::action::Action;
use crate::demo;
use crate::navigator::{Navigator, Route};
use crate::screens::addons::AddonsScreen;
use crate::screens::detail::DetailScreen;
use crate::screens::home::HomeScreen;
use crate::theme;
use crate::widgets::button::{Kind, button};

/// The open detail screen. Dropping it drops the subscription with it.
struct DetailSlot {
    media: MediaRef,
    screen: Entity<DetailScreen>,
    _subscription: Subscription,
}

/// The window's root view.
pub struct Root {
    nav: Navigator,
    demo: bool,
    home: Entity<HomeScreen>,
    addons: Entity<AddonsScreen>,
    detail: Option<DetailSlot>,
    _subscriptions: Vec<Subscription>,
}

impl Root {
    /// With `demo` the screens show synthetic data; without it the app starts empty on the
    /// Addons screen, as the spec requires.
    pub fn new(demo: bool, cx: &mut Context<Self>) -> Self {
        let home = cx.new(|_| HomeScreen::default());
        let addons = cx.new(|_| AddonsScreen::default());
        let home_subscription = cx.subscribe(
            &home,
            |this: &mut Self, _screen, action: &Action, cx| this.handle(action.clone(), cx),
        );
        if demo {
            home.update(cx, |screen, cx| screen.apply(&demo::home(), cx));
            addons.update(cx, |screen, cx| screen.apply(&demo::addons(), cx));
        }
        let start = if demo { Route::Home } else { Route::Addons };
        Self {
            nav: Navigator::new(start),
            demo,
            home,
            addons,
            detail: None,
            _subscriptions: vec![home_subscription],
        }
    }

    fn handle(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::None => {}
            Action::Navigate(route) => self.go(route, cx),
        }
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.nav.navigate(route);
        self.sync_detail(cx);
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.nav.back() {
            self.sync_detail(cx);
            cx.notify();
        }
    }

    /// Keeps exactly one detail screen while the current route is a detail, none otherwise.
    fn sync_detail(&mut self, cx: &mut Context<Self>) {
        let wanted = match self.nav.current() {
            Route::Detail(media) => Some(media.clone()),
            _ => None,
        };
        let Some(media) = wanted else {
            self.detail = None;
            return;
        };
        if self.detail.as_ref().is_some_and(|slot| slot.media == media) {
            return;
        }
        let screen = cx.new(|_| DetailScreen::default());
        let subscription = cx.subscribe(
            &screen,
            |this: &mut Self, _screen, action: &Action, cx| this.handle(action.clone(), cx),
        );
        if self.demo {
            let view = demo::meta(&media);
            screen.update(cx, |screen, cx| screen.apply(&view, cx));
        }
        self.detail = Some(DetailSlot {
            media,
            screen,
            _subscription: subscription,
        });
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.nav.active_root().clone();
        let logo = div()
            .w(px(40.))
            .h(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.))
            .text_size(px(20.))
            .font_weight(FontWeight::BOLD)
            .bg(linear_gradient(
                135.,
                linear_color_stop(theme::accent_hi(), 0.0),
                linear_color_stop(theme::accent(), 1.0),
            ))
            .child("D");
        let mut items = div().flex().flex_col().items_center().gap_2();
        for (glyph, route) in [
            ("⌂", Route::Home),
            ("⌕", Route::Search),
            ("✦", Route::Addons),
        ] {
            let selected = route == active;
            let label = route.title();
            items = items.child(
                div()
                    .id(label)
                    .w(px(64.))
                    .py_2()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .rounded(px(14.))
                    .cursor_pointer()
                    .when(selected, |item| {
                        item.bg(theme::accent_soft()).text_color(theme::text())
                    })
                    .when(!selected, |item| {
                        item.text_color(theme::muted())
                            .hover(|style| style.bg(theme::surface_hi()))
                    })
                    .child(div().text_size(px(20.)).child(glyph))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.go(route.clone(), cx);
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_6()
            .flex_none()
            .w(px(88.))
            .pt_12()
            .bg(theme::surface())
            .border_r_1()
            .border_color(theme::border())
            .child(logo)
            .child(items)
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div()
            .flex()
            .items_center()
            .gap_4()
            .flex_none()
            .h(px(64.))
            .px_8()
            .window_control_area(WindowControlArea::Drag);
        if self.nav.can_back() {
            bar = bar.child(
                button("back", "← Back", Kind::Ghost)
                    .on_click(cx.listener(|this, _event, _window, cx| this.back(cx))),
            );
        }
        bar.child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.nav.current().title()),
        )
        .child(div().flex_1())
        .child(
            div()
                .id("search-pill")
                .w(px(320.))
                .px_4()
                .py_2()
                .rounded_full()
                .bg(theme::surface())
                .border_1()
                .border_color(theme::border())
                .text_size(px(13.))
                .text_color(theme::muted())
                .cursor_pointer()
                .hover(|style| style.border_color(theme::accent()))
                .child("⌕  Search titles")
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.go(Route::Search, cx);
                })),
        )
    }

    fn content(&self) -> AnyElement {
        match self.nav.current() {
            Route::Home => self.home.clone().into_any_element(),
            Route::Addons => self.addons.clone().into_any_element(),
            Route::Search => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .text_color(theme::muted())
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child("Search"),
                )
                .child("Search with live results arrives in step A4.1.")
                .into_any_element(),
            Route::Detail(_) => match &self.detail {
                Some(slot) => slot.screen.clone().into_any_element(),
                None => div().into_any_element(),
            },
        }
    }
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .bg(theme::bg())
            .text_color(theme::text())
            .text_size(px(14.))
            .child(self.sidebar(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(self.top_bar(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .child(self.content()),
                    ),
            )
    }
}
