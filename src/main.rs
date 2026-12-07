//! Duckly desktop app: a GPUI shell over the duckly engine.
//!
//! Run `cargo run -- --demo` to see the screens with synthetic data.

#![forbid(unsafe_code)]

mod action;
mod demo;
mod navigator;
mod root;
mod screens;
mod theme;
mod widgets;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};

use crate::root::Root;

fn main() {
    tracing_subscriber::fmt().with_target(false).init();
    let demo = std::env::args().skip(1).any(|arg| arg == "--demo");

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(960.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Duckly".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(18.), px(20.))),
            }),
            ..Default::default()
        };
        let opened = cx.open_window(options, |_window, cx| cx.new(|cx| Root::new(demo, cx)));
        if let Err(error) = opened {
            tracing::error!(%error, "could not open the window");
            cx.quit();
            return;
        }
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
