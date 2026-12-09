//! Short notices in the corner: engine events and errors the user should see.
//! Pure. Spec 3.4: every `ApiError` and `Event::Notice` ends in a toast or an inline message.

use std::collections::BTreeMap;

use duckly::model::ProviderId;
use duckly::protocol::{Event, Level};

use crate::action::Action;

/// How much a toast matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// For information.
    Info,
    /// Something went partly wrong.
    Warning,
    /// Something failed.
    Error,
}

/// The button of a toast that asks something (a delete, a web page to open).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The button's label.
    pub yes: String,
    /// It destroys something.
    pub danger: bool,
    /// What the button does.
    pub then: Action,
}

/// One notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    /// How it looks.
    pub severity: Severity,
    /// What it says.
    pub text: String,
    /// It asks something: it stays until answered, with Cancel and this button.
    pub question: Option<Question>,
}

impl Toast {
    /// A toast with the given severity.
    pub fn new(severity: Severity, text: impl Into<String>) -> Self {
        Self {
            severity,
            text: text.into(),
            question: None,
        }
    }

    /// A toast that asks before doing `then`.
    pub fn ask(
        text: impl Into<String>,
        yes: impl Into<String>,
        danger: bool,
        then: Action,
    ) -> Self {
        Self {
            severity: if danger {
                Severity::Warning
            } else {
                Severity::Info
            },
            text: text.into(),
            question: Some(Question {
                yes: yes.into(),
                danger,
                then,
            }),
        }
    }
}

/// The toast for an engine event, if the event is one the user should see as a toast.
/// Install previews, playback answers and external links are handled by their flows.
pub fn from_event(event: &Event, names: &BTreeMap<ProviderId, String>) -> Option<Toast> {
    match event {
        Event::Notice { level, message } => {
            let severity = match level {
                Level::Info => Severity::Info,
                Level::Warning => Severity::Warning,
                Level::Error => Severity::Error,
            };
            Some(Toast::new(severity, message.clone()))
        }
        Event::AddonWarning(provider, message) => {
            let name = names
                .get(provider)
                .cloned()
                .unwrap_or_else(|| provider.to_string());
            Some(Toast::new(Severity::Warning, format!("{name}: {message}")))
        }
        _ => None,
    }
}

/// Toasts on screen, oldest first. Keeps at most `MAX`; the oldest goes first.
#[derive(Debug, Default)]
pub struct ToastQueue {
    items: Vec<(u64, Toast)>,
    next: u64,
}

impl ToastQueue {
    /// Most toasts shown at once.
    pub const MAX: usize = 4;

    /// Adds a toast and returns its id (for dismissing it later).
    pub fn push(&mut self, toast: Toast) -> u64 {
        self.next = self.next.wrapping_add(1);
        self.items.push((self.next, toast));
        if self.items.len() > Self::MAX {
            self.items.remove(0);
        }
        self.next
    }

    /// Removes a toast. True if it was still there.
    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|(item, _)| *item != id);
        self.items.len() != before
    }

    /// Toasts on screen, oldest first.
    pub fn items(&self) -> &[(u64, Toast)] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use duckly::protocol::InstallPreview;

    use super::*;

    #[test]
    fn notices_become_toasts_with_their_level() {
        let event = Event::Notice {
            level: Level::Error,
            message: "boom".to_owned(),
        };
        assert_eq!(
            from_event(&event, &BTreeMap::new()),
            Some(Toast::new(Severity::Error, "boom"))
        );
    }

    #[test]
    fn addon_warnings_name_the_addon() {
        let mut names = BTreeMap::new();
        names.insert(ProviderId::new("p"), "Alpha".to_owned());
        let event = Event::AddonWarning(ProviderId::new("p"), "slow".to_owned());
        assert_eq!(
            from_event(&event, &names),
            Some(Toast::new(Severity::Warning, "Alpha: slow"))
        );
    }

    #[test]
    fn flow_answers_are_not_toasts() {
        let preview = InstallPreview {
            preview_id: 1,
            provider: ProviderId::new("p"),
            name: "n".to_owned(),
            version: "1".to_owned(),
            domain: "d".to_owned(),
            resources: Vec::new(),
            types: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
        };
        assert_eq!(
            from_event(&Event::InstallPreview(preview), &BTreeMap::new()),
            None
        );
    }

    #[test]
    fn the_queue_keeps_the_newest_and_dismisses_by_id() {
        let mut queue = ToastQueue::default();
        let ids: Vec<u64> = (0..6)
            .map(|i| queue.push(Toast::new(Severity::Info, i.to_string())))
            .collect();
        assert_eq!(queue.items().len(), ToastQueue::MAX);
        assert_eq!(queue.items()[0].1.text, "2");
        assert!(queue.dismiss(ids[5]));
        assert!(!queue.dismiss(ids[0]));
        assert_eq!(queue.items().len(), ToastQueue::MAX - 1);
    }

    #[test]
    fn a_question_carries_its_button_and_action() {
        let toast = Toast::ask("Delete?", "Delete", true, Action::Back);
        assert_eq!(toast.severity, Severity::Warning);
        let question = toast.question.unwrap();
        assert_eq!((question.yes.as_str(), question.danger), ("Delete", true));
        assert_eq!(question.then, Action::Back);
    }
}
