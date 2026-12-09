//! Synthetic engine views for `--demo`. Invented titles, no network, no real catalogs.
//! Removed when the screens are fed by the bridge (decision 002).

use std::time::Duration;

use duckly::model::{
    Codec, ContentType, Hdr, MediaDetails, MediaPreview, MediaRef, ProviderId, Resolution,
    SourceKind, StreamAttrs, StreamCandidate, StreamHints, StreamId, StreamSource, Unsupported,
    Url, VideoEntry, VideoRef,
};
use duckly::protocol::{
    AddonOutcome, AddonView, AddonsView, ApiError, ErrorCode, HealthState, HealthView, HomeView,
    Loadable, MetaView, RankedStream, ScoreReason, SearchHit, SearchView, ShelfView, StreamsView,
    SubtitlesView, TargetOutcome,
};

const MOVIES: [&str; 12] = [
    "Midnight Harbor",
    "The Glass Orchard",
    "Paper Lanterns",
    "Northern Static",
    "A Quiet Engine",
    "Saffron Skies",
    "The Long Salt Road",
    "Echo Valley",
    "Violet Hour",
    "Copper Tide",
    "Last Train to Lumen",
    "Hollow Pines",
];

const SERIES: [&str; 10] = [
    "Harbor Lights",
    "The Archivists",
    "Wild Signal",
    "Marrow Street",
    "Quiet Orbit",
    "Tidewater",
    "Night Shift Cartographers",
    "Glasshouse",
    "The Understudies",
    "Low Season",
];

fn provider() -> ProviderId {
    ProviderId::new("demo:catalog")
}

fn media(content_type: &ContentType, index: usize) -> MediaRef {
    MediaRef::new(content_type.clone(), format!("demo:{content_type}:{index}"))
}

fn previews(content_type: &ContentType, titles: &[&str], reverse: bool) -> Vec<MediaPreview> {
    let mut items: Vec<MediaPreview> = titles
        .iter()
        .enumerate()
        .map(|(index, title)| MediaPreview {
            media: media(content_type, index),
            title: (*title).to_owned(),
            poster: None,
            poster_shape: None,
            year_text: Some((2008 + index * 2 % 17).to_string()),
            provider: provider(),
        })
        .collect();
    if reverse {
        items.reverse();
    }
    items
}

fn shelf(title: &str, content_type: ContentType, state: Loadable<Vec<MediaPreview>>) -> ShelfView {
    ShelfView {
        title: title.to_owned(),
        content_type,
        provider: provider(),
        state,
        next_skip: None,
        loading_more: false,
    }
}

/// Home with every state: two ready rows, a failed one, an empty one and one still loading.
pub fn home() -> HomeView {
    let movie = ContentType::movie();
    let series = ContentType::series();
    let mut failed = shelf(
        "Trending",
        movie.clone(),
        Loadable::Failed(ApiError::new(
            ErrorCode::ProviderFailed,
            "request timed out",
        )),
    );
    failed.provider = ProviderId::new("demo:offline");
    HomeView {
        shelves: vec![
            shelf(
                "Popular",
                movie.clone(),
                Loadable::Ready(previews(&movie, &MOVIES, false)),
            ),
            shelf(
                "Popular",
                series.clone(),
                Loadable::Ready(previews(&series, &SERIES, false)),
            ),
            failed,
            shelf(
                "New",
                movie.clone(),
                Loadable::Ready(previews(&movie, &MOVIES[..8], true)),
            ),
            shelf("Staff picks", series, Loadable::Ready(Vec::new())),
            shelf("Coming soon", movie, Loadable::Loading),
        ],
    }
}

/// Demo titles whose name contains `text`, case ignored.
pub fn search(text: &str) -> SearchView {
    let needle = text.to_lowercase();
    let mut hits = Vec::new();
    for (content_type, titles) in [
        (ContentType::movie(), &MOVIES[..]),
        (ContentType::series(), &SERIES[..]),
    ] {
        for (index, title) in titles.iter().enumerate() {
            if title.to_lowercase().contains(&needle) {
                hits.push(SearchHit {
                    media: media(&content_type, index),
                    title: (*title).to_owned(),
                    poster: None,
                    year_text: Some((2008 + index * 2 % 17).to_string()),
                    provider: provider(),
                    catalog_id: "demo".to_owned(),
                    catalog_name: "Demo".to_owned(),
                    also_from: Vec::new(),
                });
            }
        }
    }
    let outcome = if hits.is_empty() {
        AddonOutcome::Empty {
            elapsed: Duration::from_millis(12),
        }
    } else {
        AddonOutcome::Ok {
            count: hits.len(),
            elapsed: Duration::from_millis(12),
        }
    };
    SearchView {
        query: text.to_owned(),
        hits,
        outcomes: vec![TargetOutcome {
            provider: provider(),
            target: "*".to_owned(),
            outcome,
        }],
        complete: true,
    }
}

/// One invented stream. The address uses the reserved `.invalid` domain: nothing is ever
/// fetched from it, and demo mode does not play anyway.
fn demo_stream(
    video: &VideoRef,
    n: usize,
    attrs: StreamAttrs,
    source: Option<StreamSource>,
    unsupported: Option<Unsupported>,
) -> Option<RankedStream> {
    let source = match source {
        Some(source) => source,
        None => StreamSource::Url {
            url: Url::parse(&format!("https://demo.invalid/{n}.mp4")).ok()?,
        },
    };
    let score = i32::try_from(10 * (4 - n.min(4))).unwrap_or(0);
    Some(RankedStream {
        stream: StreamCandidate {
            id: StreamId::new(format!("demo:{}:{n}", video.id)),
            provider: provider(),
            source,
            raw_name: Some(format!("Demo source {}", n + 1)),
            raw_title: Some("Invented stream for the demo".to_owned()),
            attrs,
            hints: StreamHints::default(),
            embedded_subtitles: Vec::new(),
        },
        score,
        reasons: vec![ScoreReason {
            label: "demo rank".to_owned(),
            points: score,
        }],
        also_from: Vec::new(),
        unsupported,
        can_keep: false,
    })
}

fn demo_attrs(
    resolution: Resolution,
    codec: Codec,
    hdr: Option<Hdr>,
    kind: SourceKind,
    size: u64,
) -> StreamAttrs {
    StreamAttrs {
        resolution: Some(resolution),
        codec: Some(codec),
        hdr,
        source_kind: Some(kind),
        size_bytes: Some(size),
        ..StreamAttrs::default()
    }
}

/// No subtitles: the demo has no subtitle addon.
pub fn subtitles() -> SubtitlesView {
    SubtitlesView {
        items: Vec::new(),
        outcomes: Vec::new(),
        complete: true,
    }
}

/// Three playable streams and one this build cannot play.
pub fn streams(video: &VideoRef) -> StreamsView {
    let items = [
        demo_stream(
            video,
            0,
            demo_attrs(
                Resolution::P2160,
                Codec::Hevc,
                Some(Hdr::DolbyVision),
                SourceKind::WebDl,
                14_200_000_000,
            ),
            None,
            None,
        ),
        demo_stream(
            video,
            1,
            demo_attrs(
                Resolution::P1080,
                Codec::H264,
                None,
                SourceKind::BluRay,
                2_400_000_000,
            ),
            None,
            None,
        ),
        demo_stream(
            video,
            2,
            demo_attrs(
                Resolution::P720,
                Codec::H264,
                None,
                SourceKind::WebRip,
                900_000_000,
            ),
            None,
            None,
        ),
    ];
    let torrent = StreamSource::Torrent {
        info_hash: "0".repeat(40),
        file_idx: None,
        sources: Vec::new(),
    };
    let unsupported = demo_stream(
        video,
        3,
        StreamAttrs::default(),
        Some(torrent),
        Some(Unsupported::NeedsResolver {
            kind: "torrent".to_owned(),
        }),
    );
    StreamsView {
        items: items.into_iter().flatten().collect(),
        unsupported: unsupported.into_iter().collect(),
        outcomes: vec![TargetOutcome {
            provider: provider(),
            target: "stream".to_owned(),
            outcome: AddonOutcome::Ok {
                count: 4,
                elapsed: Duration::from_millis(48),
            },
        }],
        complete: true,
    }
}

/// Two invented addons, one healthy and one struggling.
pub fn addons() -> AddonsView {
    let addon =
        |name: &str, position: u32, local: bool, state, success_percent, millis| AddonView {
            id: ProviderId::new(format!("demo:{name}")),
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            enabled: true,
            position,
            local,
            scopes: None,
            send_video_hash: false,
            health: HealthView {
                state,
                success_percent,
                latency: Duration::from_millis(millis),
                last_failure: None,
            },
            description: None,
            logo: None,
            resources: Vec::new(),
            types: Vec::new(),
            catalogs: Vec::new(),
            configurable: false,
            configuration_required: false,
            configure_url: None,
        };
    AddonsView {
        providers: vec![
            addon("Sample Catalog", 0, false, HealthState::Healthy, 99, 140),
            addon(
                "Sample Local Source",
                1,
                true,
                HealthState::Degraded,
                72,
                610,
            ),
        ],
        overlap: Vec::new(),
    }
}

fn title_of(media: &MediaRef) -> Option<&'static str> {
    let index: usize = media.id.rsplit(':').next()?.parse().ok()?;
    if media.content_type == ContentType::series() {
        SERIES.get(index).copied()
    } else {
        MOVIES.get(index).copied()
    }
}

/// Details of a demo title: a movie, or a series with two seasons of six episodes.
pub fn meta(media: &MediaRef) -> MetaView {
    let Some(title) = title_of(media) else {
        return MetaView {
            state: Loadable::Failed(ApiError::new(ErrorCode::NotFound, "unknown demo title")),
            outcomes: Vec::new(),
        };
    };
    let mut details = MediaDetails::new(media.clone(), title, provider());
    details.description = Some(
        "A synthetic description for the demo. It is long enough to wrap onto a second line, \
         so you can see how the hero lays out text next to the poster."
            .to_owned(),
    );
    details.genres = vec![
        "Drama".to_owned(),
        "Mystery".to_owned(),
        "Slow burn".to_owned(),
    ];
    details.rating_text = Some("7.9".to_owned());
    details.cast = vec!["A. Placeholder".to_owned(), "B. Example".to_owned()];
    details.directors = vec!["C. Sample".to_owned()];
    if media.content_type == ContentType::series() {
        details.runtime_text = Some("45 min".to_owned());
        for season in 1..=2_u32 {
            for episode in 1..=6_u32 {
                let mut video = VideoEntry::new(
                    format!("{}:{season}:{episode}", media.id),
                    format!("Episode {episode}"),
                );
                video.season = Some(season);
                video.episode = Some(episode);
                video.overview = Some("A short synthetic episode summary.".to_owned());
                details.videos.push(video);
            }
        }
    } else {
        details.runtime_text = Some("112 min".to_owned());
    }
    MetaView {
        state: Loadable::Ready(Box::new(details)),
        outcomes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_shows_every_row_state() {
        let view = home();
        let states: Vec<_> = view.shelves.iter().map(|s| &s.state).collect();
        assert!(states.iter().any(|s| matches!(s, Loadable::Failed(_))));
        assert!(states.iter().any(|s| matches!(s, Loadable::Loading)));
        assert!(
            states
                .iter()
                .any(|s| matches!(s, Loadable::Ready(items) if items.is_empty()))
        );
    }

    #[test]
    fn every_card_has_details() {
        for shelf in home().shelves {
            if let Loadable::Ready(items) = shelf.state {
                for item in items {
                    assert!(
                        matches!(meta(&item.media).state, Loadable::Ready(_)),
                        "{}",
                        item.title
                    );
                }
            }
        }
    }

    #[test]
    fn a_series_has_two_seasons() {
        let view = meta(&media(&ContentType::series(), 0));
        let Loadable::Ready(details) = view.state else {
            panic!("expected details");
        };
        assert_eq!(details.videos.len(), 12);
    }

    #[test]
    fn search_finds_movies_and_series_and_opens_them() {
        let view = search("HARBOR");
        assert_eq!(view.hits.len(), 2);
        for hit in &view.hits {
            assert!(matches!(meta(&hit.media).state, Loadable::Ready(_)));
        }
        assert!(search("zzz").hits.is_empty());
    }

    #[test]
    fn streams_has_playable_and_unsupported() {
        let view = streams(&VideoRef::new(ContentType::movie(), "demo:movie:0"));
        assert_eq!(view.items.len(), 3);
        assert_eq!(view.unsupported.len(), 1);
    }

    #[test]
    fn an_unknown_title_fails() {
        let unknown = MediaRef::new(ContentType::movie(), "demo:movie:99");
        assert!(matches!(meta(&unknown).state, Loadable::Failed(_)));
    }
}
