use serde::{Deserialize, Serialize};

use crate::{agent::AgentProfile, privacy::PrivacyProfile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeatureSource {
    BraveInspired,
    BrowserOsInspired,
    ArashiNative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeatureCategory {
    Privacy,
    Agent,
    Workflow,
    Interface,
    Platform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeatureStatus {
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureDefinition {
    pub key: String,
    pub name: String,
    pub category: FeatureCategory,
    pub source: FeatureSource,
    pub status: FeatureStatus,
    pub rationale: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArashiManifest {
    pub name: String,
    pub privacy: PrivacyProfile,
    pub agent: AgentProfile,
    pub features: Vec<FeatureDefinition>,
}

impl ArashiManifest {
    pub fn privacy_first() -> Self {
        Self {
            name: "Arashi Browser".into(),
            privacy: PrivacyProfile::hardened_default(),
            agent: AgentProfile::local_first(),
            features: vec![
                FeatureDefinition {
                    key: "ad_blocking".into(),
                    name: "Ad Blocking".into(),
                    category: FeatureCategory::Privacy,
                    source: FeatureSource::BraveInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Keep strong ad and tracker blocking as a default privacy baseline."
                        .into(),
                },
                FeatureDefinition {
                    key: "tracker_blocking".into(),
                    name: "Tracker Blocking".into(),
                    category: FeatureCategory::Privacy,
                    source: FeatureSource::BraveInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Preserve cross-site tracking resistance.".into(),
                },
                FeatureDefinition {
                    key: "fingerprinting_reduction".into(),
                    name: "Fingerprinting Reduction".into(),
                    category: FeatureCategory::Privacy,
                    source: FeatureSource::BraveInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Reduce passive browser identification surface.".into(),
                },
                FeatureDefinition {
                    key: "vertical_tabs".into(),
                    name: "Vertical Tabs".into(),
                    category: FeatureCategory::Interface,
                    source: FeatureSource::BrowserOsInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Retain the organized agent-oriented browsing layout.".into(),
                },
                FeatureDefinition {
                    key: "agent_tools".into(),
                    name: "Agent Tools".into(),
                    category: FeatureCategory::Agent,
                    source: FeatureSource::BrowserOsInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Support browser-native automation and page actions.".into(),
                },
                FeatureDefinition {
                    key: "mcp_runtime".into(),
                    name: "MCP Runtime".into(),
                    category: FeatureCategory::Agent,
                    source: FeatureSource::BrowserOsInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Expose browser capabilities to external coding and agent tools."
                        .into(),
                },
                FeatureDefinition {
                    key: "workflows".into(),
                    name: "Visual Workflows".into(),
                    category: FeatureCategory::Workflow,
                    source: FeatureSource::BrowserOsInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Allow repeatable multi-step browsing automations.".into(),
                },
                FeatureDefinition {
                    key: "scheduled_tasks".into(),
                    name: "Scheduled Tasks".into(),
                    category: FeatureCategory::Workflow,
                    source: FeatureSource::BrowserOsInspired,
                    status: FeatureStatus::Enabled,
                    rationale:
                        "Support recurring automations without exposing browsing data by default."
                            .into(),
                },
                FeatureDefinition {
                    key: "local_memory".into(),
                    name: "Local Memory".into(),
                    category: FeatureCategory::Agent,
                    source: FeatureSource::BrowserOsInspired,
                    status: FeatureStatus::Enabled,
                    rationale: "Keep assistant memory persistent on-device and user-controlled."
                        .into(),
                },
                FeatureDefinition {
                    key: "wallet".into(),
                    name: "Wallet".into(),
                    category: FeatureCategory::Platform,
                    source: FeatureSource::BraveInspired,
                    status: FeatureStatus::Disabled,
                    rationale: "Explicitly removed to keep Arashi free of crypto surface.".into(),
                },
                FeatureDefinition {
                    key: "rewards".into(),
                    name: "Rewards".into(),
                    category: FeatureCategory::Platform,
                    source: FeatureSource::BraveInspired,
                    status: FeatureStatus::Disabled,
                    rationale: "Explicitly removed with all token and rewards flows.".into(),
                },
                FeatureDefinition {
                    key: "web3".into(),
                    name: "Web3 Integration".into(),
                    category: FeatureCategory::Platform,
                    source: FeatureSource::BraveInspired,
                    status: FeatureStatus::Disabled,
                    rationale: "No web3 onboarding or provider injection is included.".into(),
                },
            ],
        }
    }

    pub fn enabled_features(&self) -> impl Iterator<Item = &FeatureDefinition> {
        self.features
            .iter()
            .filter(|feature| feature.status == FeatureStatus::Enabled)
    }

    pub fn disabled_features(&self) -> impl Iterator<Item = &FeatureDefinition> {
        self.features
            .iter()
            .filter(|feature| feature.status == FeatureStatus::Disabled)
    }

    pub fn validates_no_crypto_surface(&self) -> bool {
        self.privacy.forbids_crypto()
            && self
                .disabled_features()
                .any(|feature| feature.key == "wallet")
            && self
                .disabled_features()
                .any(|feature| feature.key == "rewards")
            && self
                .disabled_features()
                .any(|feature| feature.key == "web3")
    }

    pub fn summary(&self) -> String {
        format!(
            "{} ships {} enabled features, {} disabled features, and runs in {:?} agent mode.",
            self.name,
            self.enabled_features().count(),
            self.disabled_features().count(),
            self.agent.execution_mode,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::ArashiManifest;

    #[test]
    fn manifest_disables_crypto_related_features() {
        let manifest = ArashiManifest::privacy_first();
        assert!(manifest.validates_no_crypto_surface());
    }
}
