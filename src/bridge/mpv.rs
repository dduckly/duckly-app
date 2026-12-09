//! Following mpv while it plays, so the engine can save progress (engine decision 043,
//! app decision 008).
//!
//! mpv is started with `--input-ipc-server=<socket>`. This module connects to that socket,
//! asks mpv to report the position, the length and pause, and turns what it hears into
//! `PlayerReport`s. Parsing and the decision what to report are pure and tested; only
//! `follow` does I/O. The few mpv messages read here are flat JSON objects, so a small
//! field reader is enough and no JSON crate is needed (spec section 4).

use duckly::protocol::PlayerReport;

/// Asks mpv for the properties this module follows, one command per line.
// Only `follow` on Unix sends these; Windows has no control socket yet (decision 008).
#[cfg_attr(not(unix), allow(dead_code))]
pub const OBSERVE: [&str; 3] = [
    "{\"command\":[\"observe_property\",1,\"time-pos\"]}\n",
    "{\"command\":[\"observe_property\",2,\"duration\"]}\n",
    "{\"command\":[\"observe_property\",3,\"pause\"]}\n",
];

/// A position report goes out when the position moved at least this far (seconds) since
/// the last one: often enough to resume close by, rarely enough to stay quiet.
const STEP_SECS: f64 = 5.0;

/// What mpv said, as far as progress is concerned.
#[derive(Debug, Clone, PartialEq)]
pub enum MpvEvent {
    /// Playback position in seconds.
    Position(f64),
    /// Length of the file in seconds.
    Duration(f64),
    /// Paused (`true`) or playing again.
    Pause(bool),
    /// The file ended; `true` when it played to its end.
    EndFile(bool),
}

/// The value of `key` in a flat JSON object line: a string without its quotes, or the
/// literal up to the next `,` or `}`.
#[cfg_attr(not(unix), allow(dead_code))]
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\":");
    let start = line.find(&needle)?.saturating_add(needle.len());
    let rest = line.get(start..)?.trim_start();
    if let Some(text) = rest.strip_prefix('"') {
        let end = text.find('"')?;
        return text.get(..end);
    }
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    rest.get(..end).map(str::trim)
}

/// One line from mpv's socket, if it is something this module follows.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn parse(line: &str) -> Option<MpvEvent> {
    match field(line, "event")? {
        "property-change" => {
            let data = field(line, "data")?;
            match field(line, "name")? {
                "time-pos" => data.parse().ok().map(MpvEvent::Position),
                "duration" => data.parse().ok().map(MpvEvent::Duration),
                "pause" => match data {
                    "true" => Some(MpvEvent::Pause(true)),
                    "false" => Some(MpvEvent::Pause(false)),
                    _ => None,
                },
                _ => None,
            }
        }
        "end-file" => Some(MpvEvent::EndFile(field(line, "reason") == Some("eof"))),
        _ => None,
    }
}

/// Seconds as whole milliseconds; negative or broken values count as zero.
fn millis(secs: f64) -> u64 {
    if secs.is_finite() && secs > 0.0 {
        // Positions are hours at most; the cast cannot lose anything that matters.
        (secs * 1000.0).round() as u64
    } else {
        0
    }
}

/// Decides which reports to send for what mpv says.
#[derive(Debug, Default)]
pub struct Tracker {
    position: Option<f64>,
    duration: Option<f64>,
    /// Position of the last report sent.
    sent: Option<f64>,
    ended: bool,
}

impl Tracker {
    fn position_report(&mut self) -> Option<PlayerReport> {
        let position = self.position?;
        self.sent = Some(position);
        Some(PlayerReport::Position {
            position_ms: millis(position),
            duration_ms: self.duration.map(millis),
        })
    }

    /// The reports for one event, in order.
    pub fn on(&mut self, event: MpvEvent) -> Vec<PlayerReport> {
        if self.ended {
            return Vec::new();
        }
        match event {
            MpvEvent::Position(position) => {
                self.position = Some(position);
                // A seek backwards counts as a move too.
                let moved = self
                    .sent
                    .is_none_or(|sent| (position - sent).abs() >= STEP_SECS);
                if moved {
                    self.position_report().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
            MpvEvent::Duration(duration) => {
                self.duration = Some(duration);
                Vec::new()
            }
            MpvEvent::Pause(true) => self
                .position_report()
                .into_iter()
                .chain([PlayerReport::Paused])
                .collect(),
            MpvEvent::Pause(false) => Vec::new(),
            MpvEvent::EndFile(true) => {
                self.ended = true;
                vec![PlayerReport::Ended]
            }
            // Stopped or quit early: keep where it was, and let the engine close the
            // playback (a torrent stops being served) without marking it watched.
            MpvEvent::EndFile(false) => self.stopped(),
        }
    }

    /// The connection closed without an end-of-file message: mpv was quit. Saves the
    /// last position and stops the playback (engine decision 046).
    pub fn closed(&mut self) -> Vec<PlayerReport> {
        if self.ended {
            return Vec::new();
        }
        self.stopped()
    }

    fn stopped(&mut self) -> Vec<PlayerReport> {
        self.ended = true;
        self.position_report()
            .into_iter()
            .chain([PlayerReport::Stopped])
            .collect()
    }
}

/// Follows mpv over `socket` and sends what it hears to the engine, until mpv quits.
/// Removes the socket file afterwards in case mpv did not.
#[cfg(unix)]
pub async fn follow(socket: std::path::PathBuf, handle: duckly::EngineHandle) {
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixStream;

    // mpv creates the socket a moment after it starts.
    let mut stream = None;
    for _ in 0..40 {
        if let Ok(connected) = UnixStream::connect(&socket).await {
            stream = Some(connected);
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let Some(stream) = stream else {
        tracing::warn!("mpv did not open its control socket; progress is not saved");
        return;
    };
    let (read, mut write) = stream.into_split();
    for command in OBSERVE {
        if write.write_all(command.as_bytes()).await.is_err() {
            return;
        }
    }
    let mut tracker = Tracker::default();
    let mut lines = BufReader::new(read).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Some(event) = parse(&line) else {
            continue;
        };
        for report in tracker.on(event) {
            if handle.report(report).await.is_err() {
                return;
            }
        }
    }
    for report in tracker.closed() {
        if handle.report(report).await.is_err() {
            break;
        }
    }
    let _ = std::fs::remove_file(&socket);
}

/// Only Unix sockets are followed for now; on Windows mpv plays without progress.
#[cfg(not(unix))]
pub async fn follow(_socket: std::path::PathBuf, _handle: duckly::EngineHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_mpv_sends_are_understood() {
        let line = r#"{"event":"property-change","id":1,"name":"time-pos","data":12.5}"#;
        assert_eq!(parse(line), Some(MpvEvent::Position(12.5)));
        let line = r#"{"event":"property-change","id":3,"name":"pause","data":true}"#;
        assert_eq!(parse(line), Some(MpvEvent::Pause(true)));
        let line = r#"{"event":"end-file","reason":"eof","playlist_entry_id":1}"#;
        assert_eq!(parse(line), Some(MpvEvent::EndFile(true)));
        let line = r#"{"event":"end-file","reason":"quit"}"#;
        assert_eq!(parse(line), Some(MpvEvent::EndFile(false)));
    }

    #[test]
    fn other_lines_and_missing_values_are_skipped() {
        assert_eq!(parse(r#"{"request_id":0,"error":"success"}"#), None);
        let line = r#"{"event":"property-change","id":1,"name":"time-pos","data":null}"#;
        assert_eq!(parse(line), None);
        assert_eq!(parse(r#"{"event":"seek"}"#), None);
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn positions_are_sent_every_few_seconds_with_the_length() {
        let mut tracker = Tracker::default();
        assert!(tracker.on(MpvEvent::Duration(100.0)).is_empty());
        assert_eq!(
            tracker.on(MpvEvent::Position(1.0)),
            [PlayerReport::Position {
                position_ms: 1_000,
                duration_ms: Some(100_000),
            }]
        );
        assert!(tracker.on(MpvEvent::Position(3.0)).is_empty());
        assert_eq!(tracker.on(MpvEvent::Position(6.5)).len(), 1);
        // A seek back is a move as well.
        assert_eq!(tracker.on(MpvEvent::Position(0.5)).len(), 1);
    }

    #[test]
    fn pause_saves_the_position_and_the_end_is_reported_once() {
        let mut tracker = Tracker::default();
        tracker.on(MpvEvent::Position(42.0));
        let paused = tracker.on(MpvEvent::Pause(true));
        assert_eq!(paused.last(), Some(&PlayerReport::Paused));
        assert_eq!(paused.len(), 2);
        assert_eq!(tracker.on(MpvEvent::EndFile(true)), [PlayerReport::Ended]);
        assert!(tracker.on(MpvEvent::Position(50.0)).is_empty());
        assert!(tracker.closed().is_empty());
    }

    #[test]
    fn quitting_early_keeps_the_last_position() {
        let mut tracker = Tracker::default();
        tracker.on(MpvEvent::Position(42.0));
        tracker.on(MpvEvent::Position(43.0));
        assert_eq!(
            tracker.closed(),
            [
                PlayerReport::Position {
                    position_ms: 43_000,
                    duration_ms: None,
                },
                PlayerReport::Stopped,
            ]
        );
        assert!(tracker.closed().is_empty());
        assert_eq!(millis(-1.0), 0);
        assert_eq!(millis(f64::NAN), 0);
    }
}
