use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TelemetryPolicy {
    DisabledByDefault,
    OptIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataRetentionPolicy {
    LocalOnly,
    UserManaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetworkPrivacyMode {
    Standard,
    Strict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyProfile {
    pub telemetry: TelemetryPolicy,
    pub retention: DataRetentionPolicy,
    pub network_mode: NetworkPrivacyMode,
    pub ad_blocking: bool,
    pub tracker_blocking: bool,
    pub fingerprinting_reduction: bool,
    pub https_upgrades: bool,
    pub local_llm_default: bool,
    pub forbidden_surfaces: Vec<String>,
}

impl PrivacyProfile {
    pub fn hardened_default() -> Self {
        Self {
            telemetry: TelemetryPolicy::DisabledByDefault,
            retention: DataRetentionPolicy::LocalOnly,
            network_mode: NetworkPrivacyMode::Strict,
            ad_blocking: true,
            tracker_blocking: true,
            fingerprinting_reduction: true,
            https_upgrades: true,
            local_llm_default: true,
            forbidden_surfaces: vec![
                "brave_wallet".into(),
                "brave_rewards".into(),
                "web3_provider".into(),
                "token_tipping".into(),
                "custodial_crypto".into(),
            ],
        }
    }

    pub fn forbids_crypto(&self) -> bool {
        self.forbidden_surfaces.iter().any(|surface| {
            let normalized = surface.to_ascii_lowercase();
            normalized.contains("wallet")
                || normalized.contains("crypto")
                || normalized.contains("token")
                || normalized.contains("web3")
                || normalized.contains("rewards")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::PrivacyProfile;

    #[test]
    fn hardened_default_disables_crypto_surfaces() {
        let profile = PrivacyProfile::hardened_default();
        assert!(profile.forbids_crypto());
        assert!(profile.local_llm_default);
        assert_eq!(profile.forbidden_surfaces.len(), 5);
    }
}
