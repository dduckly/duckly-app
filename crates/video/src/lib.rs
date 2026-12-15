//! Plays video through libmpv for Duckly's built-in player (app decision 012).
//!
//! libmpv is loaded when it is first needed, from the app's folder or the package
//! managers' folders (see [`available`]); nothing links against it, so the app starts
//! without it and hands streams to an external player instead.
//!
//! A [`Player`] owns one mpv instance. mpv decodes (with hardware help where it can) and
//! draws each frame at the video's own size up to [`Options::max_size`]: on macOS and
//! Windows with its GPU renderer into an offscreen OpenGL framebuffer that is read back
//! (HDR tone mapping, good scaling), elsewhere (or when OpenGL fails) with its software
//! renderer. Either way the app gets the frame in memory, shows it as an image and scales
//! it to the window. Events (position, pause, the end, …) arrive through a [`Listener`].
//!
//! This is the only crate of the app that uses `unsafe`; every block says why it holds.

mod awake;
mod ffi;
mod fit;
#[cfg(any(target_os = "macos", windows))]
mod gl;
mod options;
mod os;
mod player;
mod tracks;

use std::fmt;
use std::sync::Arc;

pub use crate::awake::KeepAwake;
pub use crate::fit::frame_size;
pub use crate::options::{Options, Subtitle};
pub use crate::player::Player;
pub use crate::tracks::{Track, TrackKind};

/// How text subtitles look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SubtitleStyle {
    /// White with a black outline.
    #[default]
    Outline,
    /// Yellow with a black outline.
    Yellow,
    /// White on a dark box.
    Boxed,
}

/// Size, place and look of text subtitles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubtitleLook {
    /// 1.0 as the file has it.
    pub scale: f64,
    /// 100 is the bottom edge, 0 the top.
    pub position: u32,
    /// Colours.
    pub style: SubtitleStyle,
}

/// One rendered frame: `width * height` pixels, four bytes each in the order blue, green,
/// red, alpha (alpha is always 255), rows packed without padding.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    /// Pixels per row.
    pub width: u32,
    /// Rows.
    pub height: u32,
    /// The pixels.
    pub bgra: Vec<u8>,
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Frame({}x{})", self.width, self.height)
    }
}

/// How a playback ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// It played to the end.
    Finished,
    /// It was stopped before the end.
    Stopped,
    /// mpv could not play it; mpv's reason.
    Failed(String),
}

/// What happens while playing.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A new frame is ready: [`Player::take_frame`].
    Frame,
    /// The file is open; its tracks can be listed.
    Loaded,
    /// Position in seconds.
    Position(f64),
    /// Length in seconds.
    Duration(f64),
    /// Paused (`true`) or playing.
    Pause(bool),
    /// Waiting for the network (`true`) or playing on.
    Buffering(bool),
    /// Looking for a new position after a seek (`true`), or done.
    Seeking(bool),
    /// While buffering: how full the cache is that playback waits for, 0 to 100.
    CacheFill(u8),
    /// How fast the video arrives over the network, in bytes per second.
    Speed(u64),
    /// Volume, 0 to 100.
    Volume(f64),
    /// Muted or not.
    Mute(bool),
    /// Tracks were added, or another one was chosen: [`Player::tracks`].
    TracksChanged,
    /// The playback ended.
    Ended(End),
}

/// Receives [`Event`]s on mpv's threads. It must return quickly and never block.
pub type Listener = Arc<dyn Fn(Event) + Send + Sync>;

/// Why a video cannot be played here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No usable libmpv on this machine; the text says what was found.
    Unavailable(String),
    /// mpv refused something; mpv's reason.
    Mpv(String),
    /// A thread could not be started.
    Thread(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(f, "{reason}"),
            Self::Mpv(reason) => write!(f, "mpv: {reason}"),
            Self::Thread(reason) => write!(f, "could not start the player: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ffi::Missing> for Error {
    fn from(missing: ffi::Missing) -> Self {
        match missing {
            ffi::Missing::NotFound => Self::Unavailable("libmpv is not installed".to_owned()),
            ffi::Missing::Unusable(reason) => {
                Self::Unavailable(format!("libmpv cannot be used: {reason}"))
            }
        }
    }
}

/// Whether libmpv can be used here. Loads it on the first call (later calls are free).
pub fn available() -> Result<(), Error> {
    ffi::api().map(|_| ()).map_err(Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_libmpv_opening_fails_cleanly() {
        // The test machines have no libmpv unless DUCKLY_LIBMPV points at one.
        if available().is_ok() {
            return;
        }
        let listener: Listener = Arc::new(|_event| {});
        let opened = Player::open("https://a.invalid/v.mp4", &Options::default(), listener);
        assert!(matches!(opened, Err(Error::Unavailable(_))));
    }

    /// Run by the libmpv workflow against the library it just built (decision 013):
    /// `DUCKLY_LIBMPV=<path> cargo test -- --ignored`.
    #[test]
    #[ignore = "needs a libmpv; set DUCKLY_LIBMPV to one"]
    fn a_libmpv_starts_renders_and_reports_a_failed_address() {
        use std::sync::mpsc;
        use std::time::Duration;

        if let Err(error) = available() {
            panic!("libmpv does not load: {error}");
        }
        let (tx, rx) = mpsc::channel();
        let listener: Listener = Arc::new(move |event| {
            if let Event::Ended(end) = event {
                let _ = tx.send(end);
            }
        });
        // A tiny local server that answers every request with 404, so the file fails to
        // open at once on every system. (A closed port is not quick everywhere: Windows
        // retries the connection for many seconds.)
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port");
        let port = server.local_addr().expect("its address").port();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = [0_u8; 4096];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });
        let url = format!("http://127.0.0.1:{port}/missing.mp4");
        let player = Player::open(&url, &Options::default(), listener)
            .expect("mpv starts with its software renderer");
        let end = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("mpv reports the end");
        assert!(matches!(end, End::Failed(_)), "{end:?}");
        drop(player);
    }

    #[test]
    fn a_player_can_move_to_another_thread() {
        // The app drops a player on a background thread, so closing never blocks the UI.
        fn send<T: Send>() {}
        send::<Player>();
    }

    #[test]
    fn errors_read_well() {
        let error = Error::from(ffi::Missing::NotFound);
        assert_eq!(error.to_string(), "libmpv is not installed");
        assert_eq!(
            Error::Mpv("loading failed".to_owned()).to_string(),
            "mpv: loading failed"
        );
    }

    #[test]
    fn frames_print_their_size_only() {
        let frame = Frame {
            width: 16,
            height: 2,
            bgra: vec![0; 128],
        };
        assert_eq!(format!("{frame:?}"), "Frame(16x2)");
    }
}
