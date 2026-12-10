//! Duckly desktop app: a GPUI shell over the duckly engine.
//!
//! `cargo run` starts the real engine (data in the platform app-support folder).
//! `cargo run -- --demo` shows the screens with synthetic data instead.

#![forbid(unsafe_code)]
// A window app, not a console program: Windows opens no console window next to it. Logs
// then go nowhere on Windows; run from a terminal on macOS or Linux to see them.
#![windows_subsystem = "windows"]

mod action;
mod assets;
mod bridge;
mod demo;
mod fullscreen;
mod image_cache;
mod keys;
mod languages;
mod navigator;
mod outcomes;
mod posters;
mod root;
mod screens;
mod settings;
mod splice;
mod theme;
mod toasts;
mod widgets;

use gpui::{
    App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size,
};

use crate::assets::Assets;
use crate::bridge::Bridge;
use crate::root::{Boot, Root};

fn main() {
    tracing_subscriber::fmt().with_target(false).init();
    let demo = std::env::args().skip(1).any(|arg| arg == "--demo");

    // The engine starts before the window, on its own tokio runtime (decision 003).
    let boot = if demo {
        Boot::Demo
    } else {
        let data_dir = bridge::data_dir();
        if data_dir.is_none() {
            tracing::warn!("no data folder on this platform; keeping everything in memory");
        }
        match Bridge::start(data_dir) {
            Ok(bridge) => Boot::Engine(Box::new(bridge)),
            Err(error) => {
                tracing::error!(%error, "engine start failed");
                Boot::Failed(error.to_string())
            }
        }
    };

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.), px(600.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Duckly".into()),
                    // macOS draws the traffic lights over the left end of our top bar,
                    // centered in its 64 px. Elsewhere a transparent title bar would hide
                    // the close/minimize buttons.
                    appears_transparent: cfg!(target_os = "macos"),
                    traffic_light_position: Some(point(px(20.), px(25.))),
                }),
                ..Default::default()
            };
            // The design's fonts. If the platform refuses them, GPUI falls back to its
            // own sans-serif font, so the app still works.
            if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
                tracing::warn!(%error, "bundled fonts could not be loaded");
            }
            keys::register(cx);
            let opened = cx.open_window(options, |window, cx| {
                let root = cx.new(|cx| Root::new(boot, cx));
                // Shortcuts work from the first frame, before anything is clicked.
                let focus = root.read(cx).focus_handle();
                focus.focus(window, cx);
                root
            });
            if let Err(error) = opened {
                tracing::error!(%error, "could not open the window");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx, _closed| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
