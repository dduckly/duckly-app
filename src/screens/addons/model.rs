//! Presentation model of the addons screen. Pure.

use duckly::protocol::{AddonsView, HealthState};

/// One installed addon, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonRow {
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

/// State of the addons screen.
#[derive(Debug, Default)]
pub struct AddonsModel {
    rows: Vec<AddonRow>,
}

impl AddonsModel {
    /// Takes a new snapshot from the engine.
    pub fn apply(&mut self, view: &AddonsView) {
        self.rows = view
            .providers
            .iter()
            .map(|addon| AddonRow {
                name: addon.name.clone(),
                version: addon.version.clone(),
                enabled: addon.enabled,
                local: addon.local,
                health: addon.health.state,
                success_percent: addon.health.success_percent,
                latency_ms: u64::try_from(addon.health.latency.as_millis()).unwrap_or(u64::MAX),
            })
            .collect();
    }

    /// Installed addons in priority order.
    pub fn rows(&self) -> &[AddonRow] {
        &self.rows
    }

    /// True on the first run, before anything is installed.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use duckly::model::ProviderId;
    use duckly::protocol::{AddonView, HealthView};

    use super::*;

    fn addon(name: &str) -> AddonView {
        AddonView {
            id: ProviderId::new(name),
            name: name.to_owned(),
            version: "1.2.3".to_owned(),
            enabled: true,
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

    #[test]
    fn nothing_installed_is_the_first_run() {
        let mut model = AddonsModel::default();
        model.apply(&AddonsView {
            providers: Vec::new(),
            overlap: Vec::new(),
        });
        assert!(model.is_empty());
    }

    #[test]
    fn an_addon_becomes_a_row() {
        let mut model = AddonsModel::default();
        model.apply(&AddonsView {
            providers: vec![addon("one")],
            overlap: Vec::new(),
        });
        let row = &model.rows()[0];
        assert_eq!(row.name, "one");
        assert_eq!(row.health, HealthState::Degraded);
        assert_eq!(row.latency_ms, 250);
        assert!(row.local && row.enabled);
    }
}
