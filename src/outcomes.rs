//! Plain words for what happened with one addon in a query. Pure.
//!
//! Spec section 3.4: empty, failed and skipped stay different things on screen.

use std::collections::BTreeMap;

use duckly::model::{FailureKind, NotEligibleReason, ProviderId};
use duckly::protocol::{AddonOutcome, SkipReason, TargetOutcome};

/// How an outcome should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// It answered.
    Good,
    /// Waiting, empty or skipped: nothing wrong.
    Neutral,
    /// It failed.
    Bad,
}

/// One addon's line in a status list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Addon name, or its id when the name is not known.
    pub addon: String,
    /// What happened, in plain words.
    pub text: String,
    /// How to color it.
    pub tone: Tone,
    /// True when the addon was never asked.
    pub skipped: bool,
}

/// Turns engine outcomes into status lines, naming addons where `names` knows them.
pub fn statuses(outcomes: &[TargetOutcome], names: &BTreeMap<ProviderId, String>) -> Vec<Status> {
    outcomes
        .iter()
        .map(|target| {
            let (text, tone) = describe(&target.outcome);
            Status {
                addon: names
                    .get(&target.provider)
                    .cloned()
                    .unwrap_or_else(|| target.provider.to_string()),
                text,
                tone,
                skipped: matches!(target.outcome, AddonOutcome::Skipped(_)),
            }
        })
        .collect()
}

/// Text and tone of one outcome.
pub fn describe(outcome: &AddonOutcome) -> (String, Tone) {
    match outcome {
        AddonOutcome::Pending => ("asking…".to_owned(), Tone::Neutral),
        AddonOutcome::Ok { count, elapsed } => (
            format!("{count} found in {} ms", elapsed.as_millis()),
            Tone::Good,
        ),
        AddonOutcome::Empty { elapsed } => (
            format!("had nothing for this ({} ms)", elapsed.as_millis()),
            Tone::Neutral,
        ),
        AddonOutcome::Failed { kind, .. } => (format!("failed: {}", failure(kind)), Tone::Bad),
        AddonOutcome::Skipped(reason) => (format!("skipped: {}", skip(reason)), Tone::Neutral),
        _ => ("unknown outcome".to_owned(), Tone::Neutral),
    }
}

fn failure(kind: &FailureKind) -> String {
    match kind {
        FailureKind::Network(_) => "network error".to_owned(),
        FailureKind::Timeout { .. } => "timed out".to_owned(),
        FailureKind::HttpStatus(code) => format!("HTTP {code}"),
        FailureKind::InvalidPayload { .. } => "its answer could not be read".to_owned(),
        FailureKind::TooLarge { .. } => "its answer was too large".to_owned(),
        FailureKind::Blocked(_) => "blocked by a security rule".to_owned(),
        FailureKind::Unsupported(_) => "not supported in this build".to_owned(),
        FailureKind::Cancelled => "cancelled".to_owned(),
        FailureKind::InvalidRequest { .. } => "Duckly built an invalid request".to_owned(),
        _ => "unknown failure".to_owned(),
    }
}

fn skip(reason: &SkipReason) -> &'static str {
    match reason {
        SkipReason::NotEligible(NotEligibleReason::NoSuchResource) => "does not offer this",
        SkipReason::NotEligible(NotEligibleReason::TypeMismatch) => "does not serve this type",
        SkipReason::NotEligible(NotEligibleReason::PrefixMismatch) => "does not know this id",
        SkipReason::NotEligible(_) => "not eligible",
        SkipReason::Disabled => "switched off",
        SkipReason::CircuitOpen => "resting after repeated failures",
        SkipReason::Policy => "not allowed by its scopes",
        _ => "not asked",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn target(provider: &str, outcome: AddonOutcome) -> TargetOutcome {
        TargetOutcome {
            provider: ProviderId::new(provider),
            target: "meta".to_owned(),
            outcome,
        }
    }

    #[test]
    fn empty_failed_and_skipped_read_differently() {
        let empty = describe(&AddonOutcome::Empty {
            elapsed: Duration::from_millis(40),
        });
        let failed = describe(&AddonOutcome::Failed {
            kind: FailureKind::HttpStatus(503),
            elapsed: None,
        });
        let skipped = describe(&AddonOutcome::Skipped(SkipReason::NotEligible(
            NotEligibleReason::NoSuchResource,
        )));
        assert_eq!(
            empty,
            ("had nothing for this (40 ms)".to_owned(), Tone::Neutral)
        );
        assert_eq!(failed, ("failed: HTTP 503".to_owned(), Tone::Bad));
        assert_eq!(
            skipped,
            ("skipped: does not offer this".to_owned(), Tone::Neutral)
        );
    }

    #[test]
    fn names_replace_ids_when_known() {
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("a"), "Alpha".to_owned());
        let lines = statuses(
            &[
                target("a", AddonOutcome::Pending),
                target("b", AddonOutcome::Skipped(SkipReason::Disabled)),
            ],
            &names,
        );
        assert_eq!(lines[0].addon, "Alpha");
        assert!(!lines[0].skipped);
        assert_eq!(lines[1].addon, "b");
        assert!(lines[1].skipped);
    }
}
