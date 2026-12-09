//! External player launcher (spec section 7, decision 004).
//!
//! `choose` and `plan` are pure and tested: they build the program and its argument vector.
//! Only `start` touches the system: it looks for installed players and starts a process,
//! with the URL as one argument. Never a shell, never `sh -c`, only http and https.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use duckly::Playback;
use duckly::model::Url;
use duckly::protocol::PlayTarget;

use crate::settings::{AppSettings, PlayerChoice};

/// A player the app can hand a stream to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Player {
    /// IINA on macOS, started through `open -a IINA`.
    Iina,
    /// mpv at this path.
    Mpv(PathBuf),
    /// Whatever the system opens links with.
    SystemDefault,
}

/// What is installed on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    /// IINA is in an Applications folder.
    pub iina: bool,
    /// Where mpv is, if anywhere.
    pub mpv: Option<PathBuf>,
}

/// What a player can use besides the address. Only mpv takes these on its command line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    /// Title to show instead of the file name.
    pub title: Option<String>,
    /// Subtitle files to load (http and https only; others are skipped).
    pub subtitles: Vec<Url>,
    /// Where to start, when the video was watched before.
    pub start_at: Option<Duration>,
    /// Control socket mpv opens, so the app can follow its progress (decision 008).
    pub ipc: Option<PathBuf>,
    /// Subtitle size in mpv (`--sub-scale`); `None` keeps mpv's own.
    pub sub_scale: Option<f32>,
}

/// A stream handed to a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// For the user: where it went, plus a warning when something could not be honoured.
    pub text: String,
    /// The control socket of the player, when its progress can be followed.
    pub progress: Option<PathBuf>,
}

/// A fresh control-socket path for one mpv run, in the temporary folder. mpv creates the
/// socket and removes it when it quits (`bridge::mpv::follow` removes it too). `None`
/// where mpv's control socket is not a Unix socket.
pub fn socket_path() -> Option<PathBuf> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static RUN: AtomicU32 = AtomicU32::new(0);
    if !cfg!(unix) {
        return None;
    }
    let run = RUN.fetch_add(1, Ordering::Relaxed);
    let name = format!("duckly-mpv-{}-{run}.sock", std::process::id());
    Some(std::env::temp_dir().join(name))
}

/// A process to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// Program to run.
    pub program: String,
    /// Its arguments, one element each; the URL is exactly one of them.
    pub args: Vec<String>,
    /// How to name it to the user.
    pub name: &'static str,
    /// Set when the stream asks for something this player cannot do.
    pub warning: Option<String>,
    /// Subtitle tracks handed over with the video.
    pub subtitles: usize,
}

/// Only http and https leave the app.
pub fn check_scheme(url: &Url) -> Result<(), String> {
    match url.scheme() {
        "http" | "https" => Ok(()),
        other => Err(format!(
            "refusing to open a {other}: link; only http and https links are opened"
        )),
    }
}

/// IINA, then mpv, then the system default (spec decision D5). When the stream needs
/// request headers, mpv goes first: it is the only one that can send them (decision 004).
pub fn choose(installed: &Installed, needs_headers: bool) -> Player {
    match (&installed.mpv, installed.iina) {
        (Some(mpv), _) if needs_headers => Player::Mpv(mpv.clone()),
        (_, true) => Player::Iina,
        (Some(mpv), false) => Player::Mpv(mpv.clone()),
        (None, false) => Player::SystemDefault,
    }
}

/// The player the user picked in Settings, when it is installed; otherwise the automatic
/// choice, with a note saying so.
pub fn prefer(
    installed: &Installed,
    needs_headers: bool,
    choice: PlayerChoice,
) -> (Player, Option<String>) {
    let automatic = || choose(installed, needs_headers);
    match choice {
        // The built-in player was not available: pick an external one as usual.
        PlayerChoice::Automatic | PlayerChoice::BuiltIn => (automatic(), None),
        PlayerChoice::System => (Player::SystemDefault, None),
        PlayerChoice::Iina if installed.iina => (Player::Iina, None),
        PlayerChoice::Iina => (
            automatic(),
            Some("IINA is not installed, so the next player was used.".to_owned()),
        ),
        PlayerChoice::Mpv => match &installed.mpv {
            Some(mpv) => (Player::Mpv(mpv.clone()), None),
            None => (
                automatic(),
                Some("mpv is not installed, so the next player was used.".to_owned()),
            ),
        },
    }
}

/// Whether a video goes to the built-in player (decision 012): by default and when chosen
/// in Settings, as long as libmpv is installed (`available`). When the user chose it and
/// it cannot run, the note says why an external player was used.
pub fn wants_builtin(
    choice: PlayerChoice,
    available: Result<(), String>,
) -> (bool, Option<String>) {
    match (choice, available) {
        (PlayerChoice::Automatic | PlayerChoice::BuiltIn, Ok(())) => (true, None),
        (PlayerChoice::BuiltIn, Err(reason)) => (
            false,
            Some(format!(
                "Duckly's player cannot run here ({reason}), so an external player was used."
            )),
        ),
        _ => (false, None),
    }
}

/// The process that plays `url` in `player`, sending `headers` where the player can.
pub fn plan(
    player: &Player,
    url: &Url,
    headers: &[(String, String)],
    extras: &Extras,
) -> Result<LaunchPlan, String> {
    check_scheme(url)?;
    Ok(launch(player, url.as_str().to_owned(), headers, extras))
}

/// The process for a link that passed its checks.
fn launch(
    player: &Player,
    link: String,
    headers: &[(String, String)],
    extras: &Extras,
) -> LaunchPlan {
    let dropped = |name: &str| {
        (!headers.is_empty()).then(|| {
            format!(
                "{name} cannot send the {} request header(s) this stream asks for, so it may \
                 not play. Install mpv to send them.",
                headers.len()
            )
        })
    };
    match player {
        Player::Iina => LaunchPlan {
            program: "open".to_owned(),
            args: vec!["-a".to_owned(), "IINA".to_owned(), link],
            name: "IINA",
            warning: dropped("IINA"),
            subtitles: 0,
        },
        Player::Mpv(path) => {
            let mut args: Vec<String> = headers
                .iter()
                .map(|(name, value)| format!("--http-header-fields-append={name}: {value}"))
                .collect();
            if let Some(title) = &extras.title {
                args.push(format!("--force-media-title={title}"));
            }
            let subtitles: Vec<&Url> = extras
                .subtitles
                .iter()
                .filter(|sub| check_scheme(sub).is_ok())
                .collect();
            for sub in &subtitles {
                args.push(format!("--sub-files-append={sub}"));
            }
            if let Some(start) = extras.start_at {
                args.push(format!("--start=+{}", start.as_secs()));
            }
            if let Some(scale) = extras.sub_scale {
                args.push(format!("--sub-scale={scale}"));
            }
            if let Some(socket) = &extras.ipc {
                args.push(format!("--input-ipc-server={}", socket.to_string_lossy()));
            }
            // Everything after `--` is a file or URL, never an option.
            args.push("--".to_owned());
            args.push(link);
            LaunchPlan {
                program: path.to_string_lossy().into_owned(),
                args,
                name: "mpv",
                warning: None,
                subtitles: subtitles.len(),
            }
        }
        Player::SystemDefault => {
            let (program, args) = system_open(link);
            LaunchPlan {
                program,
                args,
                name: "your default player",
                warning: dropped("The default player"),
                subtitles: 0,
            }
        }
    }
}

/// The process that opens `url` in the browser (`Playback::External`).
pub fn browser_plan(url: &Url) -> Result<LaunchPlan, String> {
    check_scheme(url)?;
    let (program, args) = system_open(url.as_str().to_owned());
    Ok(LaunchPlan {
        program,
        args,
        name: "your browser",
        warning: None,
        subtitles: 0,
    })
}

/// Opens a web page (an addon's settings page) in the browser. The address can carry an
/// addon's token, so it is never logged or shown; only http and https are opened.
pub fn open_link(url: &Url) -> Result<(), String> {
    run(&browser_plan(url)?)
}

/// Shows a folder in Finder, Explorer or the desktop's file manager.
pub fn open_folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err("Nothing has been downloaded yet, so there is no folder to show.".to_owned());
    }
    let (program, args) = system_open(path.to_string_lossy().into_owned());
    run(&LaunchPlan {
        program,
        args,
        name: "the file manager",
        warning: None,
        subtitles: 0,
    })
}

/// The system's "open this link" program, without a shell.
fn system_open(link: String) -> (String, Vec<String>) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    (program.to_owned(), vec![link])
}

/// Request headers a player must send: `(name, value)` pairs.
pub type Headers = [(String, String)];

/// The link a player opens for a playback target, and the headers it must send.
///
/// A torrent (or another byte source) served by the engine's loopback gateway is an
/// ordinary http link for the player, without headers. Its address holds the session's
/// secret token, so like every stream address it is never logged (spec 10).
pub fn target_link(target: &PlayTarget) -> Result<(&Url, &Headers), String> {
    match target {
        PlayTarget::Direct { url, headers } => Ok((url, headers.as_slice())),
        PlayTarget::Gateway { url, .. } => Ok((url, &[])),
        _ => Err("this kind of stream is not supported in this build".to_owned()),
    }
}

/// Hands what the engine prepared to a player or the browser: where it went, and for mpv
/// the control socket to follow its progress. `settings` picks the player and the
/// subtitle size.
pub fn start(playback: &Playback, settings: &AppSettings) -> Result<Started, String> {
    let mut progress = None;
    let mut note = None;
    let launch = match playback {
        Playback::Play(handle) => {
            let (url, headers) = target_link(&handle.target)?;
            let (player, fallback) = prefer(&detect(), !headers.is_empty(), settings.player);
            note = fallback;
            // Only mpv tells where it is; IINA and others play without progress.
            if matches!(player, Player::Mpv(_)) {
                progress = socket_path();
            }
            let extras = Extras {
                title: (!handle.title.is_empty()).then(|| handle.title.clone()),
                subtitles: handle.subtitles.iter().map(|sub| sub.url.clone()).collect(),
                start_at: handle.start_at,
                ipc: progress.clone(),
                sub_scale: {
                    let scale = settings.subtitle_size.scale();
                    ((scale - 1.0).abs() > f32::EPSILON).then_some(scale)
                },
            };
            plan(&player, url, headers, &extras)?
        }
        Playback::External(url) => browser_plan(url)?,
    };
    run(&launch)?;
    let opened = match launch.subtitles {
        0 => format!("Opened in {}.", launch.name),
        1 => format!("Opened in {} with 1 subtitle track.", launch.name),
        n => format!("Opened in {} with {n} subtitle tracks.", launch.name),
    };
    let text = [Some(opened), note, launch.warning]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    Ok(Started { text, progress })
}

/// Starts the process and reaps it in the background, so no zombie is left behind.
/// The URL is never logged (spec 10).
fn run(launch: &LaunchPlan) -> Result<(), String> {
    let mut child = Command::new(&launch.program)
        .args(&launch.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not start {}: {error}", launch.name))?;
    tracing::info!(program = launch.name, "started an external program");
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Looks for IINA (macOS) and mpv. GUI apps on macOS get a short PATH, so the usual
/// Homebrew folders are searched too.
fn detect() -> Installed {
    let iina = cfg!(target_os = "macos")
        && [
            Some(PathBuf::from("/Applications/IINA.app")),
            std::env::var_os("HOME").map(|home| Path::new(&home).join("Applications/IINA.app")),
        ]
        .into_iter()
        .flatten()
        .any(|path| path.is_dir());
    let exe = if cfg!(target_os = "windows") {
        "mpv.exe"
    } else {
        "mpv"
    };
    let from_path: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let extra = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/Applications/mpv.app/Contents/MacOS",
    ]
    .map(PathBuf::from);
    let mpv = from_path
        .into_iter()
        .chain(extra)
        .map(|dir| dir.join(exe))
        .find(|candidate| candidate.is_file());
    Installed { iina, mpv }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn header() -> Vec<(String, String)> {
        vec![("Referer".to_owned(), "https://site.test/".to_owned())]
    }

    #[test]
    fn only_http_and_https_are_opened() {
        assert!(check_scheme(&url("https://a.test/v.mp4")).is_ok());
        assert!(check_scheme(&url("http://a.test/v.mp4")).is_ok());
        assert!(check_scheme(&url("file:///etc/passwd")).is_err());
        assert!(check_scheme(&url("javascript:alert(1)")).is_err());
        assert!(
            plan(
                &Player::Iina,
                &url("ftp://a.test/v"),
                &[],
                &Extras::default()
            )
            .is_err()
        );
        assert!(browser_plan(&url("smb://a.test/v")).is_err());
    }

    #[test]
    fn the_order_is_iina_then_mpv_then_the_default() {
        let mpv = Some(PathBuf::from("/bin/mpv"));
        let both = Installed {
            iina: true,
            mpv: mpv.clone(),
        };
        let only_mpv = Installed { iina: false, mpv };
        assert_eq!(choose(&both, false), Player::Iina);
        assert_eq!(
            choose(&only_mpv, false),
            Player::Mpv(PathBuf::from("/bin/mpv"))
        );
        assert_eq!(choose(&Installed::default(), false), Player::SystemDefault);
    }

    #[test]
    fn headers_prefer_mpv() {
        let both = Installed {
            iina: true,
            mpv: Some(PathBuf::from("/bin/mpv")),
        };
        assert_eq!(choose(&both, true), Player::Mpv(PathBuf::from("/bin/mpv")));
        let only_iina = Installed {
            iina: true,
            mpv: None,
        };
        assert_eq!(choose(&only_iina, true), Player::Iina);
    }

    #[test]
    fn the_url_is_exactly_one_argument() {
        let link = "https://a.test/v.mp4?x=1&y=$(rm -rf ~)";
        let plan = plan(&Player::Iina, &url(link), &[], &Extras::default()).unwrap();
        assert_eq!(plan.program, "open");
        assert_eq!(plan.args.len(), 3);
        assert_eq!(plan.args[2], url(link).as_str());
    }

    #[test]
    fn mpv_sends_headers_and_ends_options_before_the_url() {
        let plan = plan(
            &Player::Mpv(PathBuf::from("/bin/mpv")),
            &url("https://a.test/v.mp4"),
            &header(),
            &Extras::default(),
        )
        .unwrap();
        assert_eq!(
            plan.args,
            vec![
                "--http-header-fields-append=Referer: https://site.test/".to_owned(),
                "--".to_owned(),
                "https://a.test/v.mp4".to_owned(),
            ]
        );
        assert_eq!(plan.warning, None);
    }

    #[test]
    fn mpv_gets_title_subtitles_and_start() {
        let extras = Extras {
            title: Some("Film".to_owned()),
            subtitles: vec![url("https://subs.test/en.srt"), url("file:///etc/passwd")],
            start_at: Some(Duration::from_secs(95)),
            ipc: Some(PathBuf::from("/tmp/duckly-mpv-1-0.sock")),
            sub_scale: Some(1.3),
        };
        let plan = plan(
            &Player::Mpv(PathBuf::from("/bin/mpv")),
            &url("https://a.test/v.mp4"),
            &[],
            &extras,
        )
        .unwrap();
        assert_eq!(
            plan.args,
            vec![
                "--force-media-title=Film".to_owned(),
                "--sub-files-append=https://subs.test/en.srt".to_owned(),
                "--start=+95".to_owned(),
                "--sub-scale=1.3".to_owned(),
                "--input-ipc-server=/tmp/duckly-mpv-1-0.sock".to_owned(),
                "--".to_owned(),
                "https://a.test/v.mp4".to_owned(),
            ]
        );
        assert_eq!(plan.subtitles, 1);
    }

    #[test]
    fn a_gateway_link_plays_like_a_direct_one_without_headers() {
        let gateway = PlayTarget::Gateway {
            url: url("http://127.0.0.1:41000/s/gw-1/token"),
            session: "gw-1".to_owned(),
        };
        let (link, headers) = target_link(&gateway).unwrap();
        assert_eq!(link.as_str(), "http://127.0.0.1:41000/s/gw-1/token");
        assert!(headers.is_empty());
        let direct = PlayTarget::Direct {
            url: url("https://a.test/v.mp4"),
            headers: vec![("Referer".to_owned(), "https://site.test/".to_owned())],
        };
        assert_eq!(target_link(&direct).unwrap().1.len(), 1);
    }

    #[test]
    fn the_chosen_player_is_used_when_it_is_installed() {
        let both = Installed {
            iina: true,
            mpv: Some(PathBuf::from("/bin/mpv")),
        };
        assert_eq!(
            prefer(&both, false, PlayerChoice::Mpv),
            (Player::Mpv(PathBuf::from("/bin/mpv")), None)
        );
        assert_eq!(
            prefer(&both, false, PlayerChoice::Automatic).0,
            Player::Iina
        );
        assert_eq!(
            prefer(&both, true, PlayerChoice::System),
            (Player::SystemDefault, None)
        );
        let none = Installed::default();
        let (player, note) = prefer(&none, false, PlayerChoice::Iina);
        assert_eq!(player, Player::SystemDefault);
        assert!(note.is_some());
    }

    #[test]
    fn the_built_in_player_is_used_when_libmpv_is_there() {
        let missing = || Err("libmpv is not installed".to_owned());
        assert_eq!(wants_builtin(PlayerChoice::Automatic, Ok(())), (true, None));
        assert_eq!(wants_builtin(PlayerChoice::BuiltIn, Ok(())), (true, None));
        // Automatic quietly falls back; an explicit choice says why.
        assert_eq!(
            wants_builtin(PlayerChoice::Automatic, missing()),
            (false, None)
        );
        let (builtin, note) = wants_builtin(PlayerChoice::BuiltIn, missing());
        assert!(!builtin);
        assert!(note.is_some_and(|note| note.contains("libmpv")));
        assert_eq!(wants_builtin(PlayerChoice::Mpv, Ok(())), (false, None));
        assert_eq!(
            prefer(&Installed::default(), false, PlayerChoice::BuiltIn).0,
            Player::SystemDefault
        );
    }

    #[test]
    fn every_mpv_run_gets_its_own_socket() {
        if cfg!(unix) {
            assert_ne!(socket_path(), socket_path());
        } else {
            assert_eq!(socket_path(), None);
        }
    }

    #[test]
    fn other_players_get_only_the_address() {
        let extras = Extras {
            title: Some("Film".to_owned()),
            subtitles: vec![url("https://subs.test/en.srt")],
            start_at: Some(Duration::from_secs(95)),
            ipc: None,
            sub_scale: None,
        };
        let plan = plan(&Player::Iina, &url("https://a.test/v.mp4"), &[], &extras).unwrap();
        assert_eq!(plan.args.len(), 3);
        assert_eq!(plan.subtitles, 0);
    }

    #[test]
    fn a_player_without_headers_warns_instead_of_dropping_them_silently() {
        let plan = plan(
            &Player::Iina,
            &url("https://a.test/v.mp4"),
            &header(),
            &Extras::default(),
        )
        .unwrap();
        assert!(plan.warning.is_some());
        let plain = super::plan(
            &Player::Iina,
            &url("https://a.test/v.mp4"),
            &[],
            &Extras::default(),
        )
        .unwrap();
        assert_eq!(plain.warning, None);
    }
}
