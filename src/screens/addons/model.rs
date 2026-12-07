//! Presentation model of the addons screen. Pure.
//!
//! Installing is two steps (spec section 5.1): the manifest is fetched and shown in a
//! preview, and only an explicit Confirm installs it.

use duckly::model::ProviderId;
use duckly::protocol::{AddonsView, Command, HealthState, InstallPreview};

use crate::action::Action;

/// One installed addon, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonRow {
    /// Engine id.
    pub id: ProviderId,
    /// Display name.
    pub name: String,
    /// Version text.
    pub version: String,
    /// Switched on.
    pub enabled: bool,
    /// Runs on the user's machine or LAN.
    pub local: bool,
    /// How it is doing.
    pub health: HealthState,
    /// Recent success rate in percent.
    pub success_percent: u8,
    /// Smoothed latency in milliseconds.
    pub latency_ms: u64,
}

/// Where the install flow is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Install {
    /// Nothing going on.
    #[default]
    Idle,
    /// The manifest is being fetched.
    Fetching,
    /// The user decides.
    Preview(Box<InstallPreview>),
    /// Confirmed; the engine installs it.
    Installing(Box<InstallPreview>),
    /// Something went wrong; the text is shown under the field.
    Failed(String),
    /// Installed; carries the addon name.
    Installed(String),
}

/// User input and async answers on the addons screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// The URL field changed.
    UrlChanged(String),
    /// The "local addon" switch was clicked.
    ToggleLocal,
    /// Install was clicked or Enter pressed.
    Submit,
    /// The engine answered the manifest fetch.
    PreviewArrived(Result<InstallPreview, String>),
    /// Confirm in the preview.
    Confirm,
    /// Cancel in the preview.
    Cancel,
    /// The engine answered the confirmed install.
    Installed(Result<(), String>),
    /// On/Off of a row.
    ToggleEnabled(usize),
    /// Remove of a row was clicked: ask first.
    AskRemove(usize),
    /// The user confirmed the removal.
    ConfirmRemove,
    /// The user kept the addon.
    CancelRemove,
}

/// State of the addons screen.
#[derive(Debug, Default)]
pub struct AddonsModel {
    rows: Vec<AddonRow>,
    url: String,
    local: bool,
    install: Install,
    removing: Option<ProviderId>,
}

impl AddonsModel {
    /// Takes a new snapshot from the engine. The install flow is left alone.
    /// Returns false when nothing visible changed, so the view can skip a redraw.
    pub fn apply(&mut self, view: &AddonsView) -> bool {
        let before = (self.rows.clone(), self.removing.clone());
        self.rows = view
            .providers
            .iter()
            .map(|addon| AddonRow {
                id: addon.id.clone(),
                name: addon.name.clone(),
                version: addon.version.clone(),
                enabled: addon.enabled,
                local: addon.local,
                health: addon.health.state,
                success_percent: addon.health.success_percent,
                latency_ms: u64::try_from(addon.health.latency.as_millis()).unwrap_or(u64::MAX),
            })
            .collect();
        let still_there = |id: &ProviderId| self.rows.iter().any(|row| &row.id == id);
        if !self.removing.as_ref().is_some_and(still_there) {
            self.removing = None;
        }
        before.0 != self.rows || before.1 != self.removing
    }

    /// Installed addons in priority order.
    pub fn rows(&self) -> &[AddonRow] {
        &self.rows
    }

    /// True on the first run, before anything is installed.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The URL as typed.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The "local addon" switch.
    pub fn local(&self) -> bool {
        self.local
    }

    /// Where the install flow is.
    pub fn install(&self) -> &Install {
        &self.install
    }

    /// The addon waiting for "really remove?".
    pub fn removing(&self) -> Option<&ProviderId> {
        self.removing.as_ref()
    }

    /// True while the engine works on an install; the form is locked.
    pub fn busy(&self) -> bool {
        matches!(self.install, Install::Fetching | Install::Installing(_))
    }

    /// Answers a user input or an async answer.
    pub fn update(&mut self, msg: Msg) -> Action {
        match msg {
            Msg::UrlChanged(text) => {
                self.url = text;
                if matches!(self.install, Install::Failed(_) | Install::Installed(_)) {
                    self.install = Install::Idle;
                }
                Action::None
            }
            Msg::ToggleLocal => {
                if !self.busy() {
                    self.local = !self.local;
                }
                Action::None
            }
            Msg::Submit => self.submit(),
            Msg::PreviewArrived(result) => {
                if self.install == Install::Fetching {
                    self.install = match result {
                        Ok(preview) => Install::Preview(Box::new(preview)),
                        Err(message) => Install::Failed(message),
                    };
                }
                Action::None
            }
            Msg::Confirm => match &self.install {
                Install::Preview(preview) if preview.errors.is_empty() => {
                    let preview = preview.clone();
                    self.install = Install::Installing(preview.clone());
                    Action::ConfirmInstall(*preview)
                }
                _ => Action::None,
            },
            Msg::Cancel => {
                if matches!(self.install, Install::Preview(_)) {
                    self.install = Install::Idle;
                }
                Action::None
            }
            Msg::Installed(result) => {
                if let Install::Installing(preview) = &self.install {
                    self.install = match result {
                        Ok(()) => {
                            self.url.clear();
                            Install::Installed(preview.name.clone())
                        }
                        Err(message) => Install::Failed(message),
                    };
                }
                Action::None
            }
            Msg::ToggleEnabled(index) => self.rows.get(index).map_or(Action::None, |row| {
                Action::Dispatch(Command::EnableAddon(row.id.clone(), !row.enabled))
            }),
            Msg::AskRemove(index) => {
                self.removing = self.rows.get(index).map(|row| row.id.clone());
                Action::None
            }
            Msg::ConfirmRemove => self.removing.take().map_or(Action::None, |id| {
                Action::Dispatch(Command::RemoveAddon(id))
            }),
            Msg::CancelRemove => {
                self.removing = None;
                Action::None
            }
        }
    }

    fn submit(&mut self) -> Action {
        if self.busy() || matches!(self.install, Install::Preview(_)) {
            return Action::None;
        }
        let url = self.url.trim();
        if url.is_empty() {
            self.install = Install::Failed("Enter the address of an addon manifest.".to_owned());
            return Action::None;
        }
        let url = url.to_owned();
        self.install = Install::Fetching;
        Action::Install {
            url,
            local: self.local,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use duckly::protocol::{AddonView, HealthView};

    use super::*;

    fn addon(name: &str, enabled: bool) -> AddonView {
        AddonView {
            id: ProviderId::new(format!("id:{name}")),
            name: name.to_owned(),
            version: "1.2.3".to_owned(),
            enabled,
            position: 0,
            local: true,
            scopes: None,
            send_video_hash: false,
            health: HealthView {
                state: HealthState::Degraded,
                success_percent: 80,
                latency: Duration::from_millis(250),
                last_failure: None,
            },
        }
    }

    fn view(addons: Vec<AddonView>) -> AddonsView {
        AddonsView {
            providers: addons,
            overlap: Vec::new(),
        }
    }

    fn preview(errors: Vec<String>) -> InstallPreview {
        InstallPreview {
            preview_id: 7,
            provider: ProviderId::new("id:new"),
            name: "New".to_owned(),
            version: "0.1.0".to_owned(),
            domain: "addon.test".to_owned(),
            resources: vec!["stream".to_owned()],
            types: vec!["movie".to_owned()],
            errors,
            warnings: Vec::new(),
        }
    }

    fn typed(url: &str) -> AddonsModel {
        let mut model = AddonsModel::default();
        model.update(Msg::UrlChanged(url.to_owned()));
        model
    }

    fn previewing(errors: Vec<String>) -> AddonsModel {
        let mut model = typed("https://addon.test/manifest.json");
        model.update(Msg::Submit);
        model.update(Msg::PreviewArrived(Ok(preview(errors))));
        model
    }

    #[test]
    fn nothing_installed_is_the_first_run() {
        let mut model = AddonsModel::default();
        model.apply(&view(Vec::new()));
        assert!(model.is_empty());
    }

    #[test]
    fn an_addon_becomes_a_row() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        let row = &model.rows()[0];
        assert_eq!(row.name, "one");
        assert_eq!(row.health, HealthState::Degraded);
        assert_eq!(row.latency_ms, 250);
        assert!(row.local && row.enabled);
    }

    #[test]
    fn submit_asks_for_a_preview_with_the_trimmed_url() {
        let mut model = typed("  https://addon.test/manifest.json ");
        model.update(Msg::ToggleLocal);
        let action = model.update(Msg::Submit);
        assert_eq!(
            action,
            Action::Install {
                url: "https://addon.test/manifest.json".to_owned(),
                local: true,
            }
        );
        assert!(model.busy());
    }

    #[test]
    fn an_empty_url_is_not_sent() {
        let mut model = typed("   ");
        assert_eq!(model.update(Msg::Submit), Action::None);
        assert!(matches!(model.install(), Install::Failed(_)));
    }

    #[test]
    fn submit_twice_sends_once() {
        let mut model = typed("https://addon.test/manifest.json");
        model.update(Msg::Submit);
        assert_eq!(model.update(Msg::Submit), Action::None);
    }

    #[test]
    fn nothing_is_installed_without_confirm() {
        let model = previewing(Vec::new());
        assert!(matches!(model.install(), Install::Preview(_)));
    }

    #[test]
    fn confirm_installs_the_previewed_addon() {
        let mut model = previewing(Vec::new());
        assert_eq!(
            model.update(Msg::Confirm),
            Action::ConfirmInstall(preview(Vec::new()))
        );
        assert!(model.busy());
        model.update(Msg::Installed(Ok(())));
        assert_eq!(model.install(), &Install::Installed("New".to_owned()));
        assert_eq!(model.url(), "");
    }

    #[test]
    fn a_preview_with_errors_cannot_be_confirmed() {
        let mut model = previewing(vec!["no resources".to_owned()]);
        assert_eq!(model.update(Msg::Confirm), Action::None);
        assert!(matches!(model.install(), Install::Preview(_)));
    }

    #[test]
    fn cancel_closes_the_preview_and_keeps_the_url() {
        let mut model = previewing(Vec::new());
        model.update(Msg::Cancel);
        assert_eq!(model.install(), &Install::Idle);
        assert_eq!(model.url(), "https://addon.test/manifest.json");
    }

    #[test]
    fn a_failed_fetch_shows_the_message_until_the_url_changes() {
        let mut model = typed("https://addon.test/manifest.json");
        model.update(Msg::Submit);
        model.update(Msg::PreviewArrived(Err("not a manifest".to_owned())));
        assert_eq!(
            model.install(),
            &Install::Failed("not a manifest".to_owned())
        );
        model.update(Msg::UrlChanged("https://addon.test/other.json".to_owned()));
        assert_eq!(model.install(), &Install::Idle);
    }

    #[test]
    fn a_late_preview_after_cancel_is_ignored() {
        let mut model = previewing(Vec::new());
        model.update(Msg::Cancel);
        model.update(Msg::PreviewArrived(Ok(preview(Vec::new()))));
        assert_eq!(model.install(), &Install::Idle);
    }

    #[test]
    fn toggle_sends_the_opposite_state() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(
            model.update(Msg::ToggleEnabled(0)),
            Action::Dispatch(Command::EnableAddon(ProviderId::new("id:one"), false))
        );
        assert_eq!(model.update(Msg::ToggleEnabled(9)), Action::None);
    }

    #[test]
    fn remove_asks_first() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        assert_eq!(model.update(Msg::AskRemove(0)), Action::None);
        assert_eq!(model.removing(), Some(&ProviderId::new("id:one")));
        assert_eq!(
            model.update(Msg::ConfirmRemove),
            Action::Dispatch(Command::RemoveAddon(ProviderId::new("id:one")))
        );
        assert_eq!(model.removing(), None);
    }

    #[test]
    fn keeping_an_addon_sends_nothing() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        model.update(Msg::AskRemove(0));
        model.update(Msg::CancelRemove);
        assert_eq!(model.update(Msg::ConfirmRemove), Action::None);
    }

    #[test]
    fn a_pending_removal_is_dropped_when_the_addon_disappears() {
        let mut model = AddonsModel::default();
        model.apply(&view(vec![addon("one", true)]));
        model.update(Msg::AskRemove(0));
        model.apply(&view(Vec::new()));
        assert_eq!(model.removing(), None);
    }
}
