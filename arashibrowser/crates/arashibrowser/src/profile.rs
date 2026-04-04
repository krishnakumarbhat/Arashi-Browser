use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserProfile {
    pub name: String,
    pub role: String,
    pub company: String,
    pub description: String,
}

impl UserProfile {
    pub fn summary_line(&self) -> String {
        let mut parts = Vec::new();
        if !self.name.trim().is_empty() {
            parts.push(self.name.trim().to_string());
        }
        if !self.role.trim().is_empty() {
            parts.push(self.role.trim().to_string());
        }
        if !self.company.trim().is_empty() {
            parts.push(self.company.trim().to_string());
        }
        if parts.is_empty() {
            "No profile saved yet".into()
        } else {
            parts.join(" | ")
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("arashibrowser")
}

pub fn profile_path() -> PathBuf {
    app_data_dir().join("profile.json")
}

pub fn notes_path() -> PathBuf {
    app_data_dir().join("notes.md")
}

pub fn ensure_app_data_dir() -> Result<PathBuf> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    Ok(dir)
}

pub fn load_profile() -> UserProfile {
    let path = profile_path();
    fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str::<UserProfile>(&content).ok())
        .unwrap_or_default()
}

pub fn save_profile(profile: &UserProfile) -> Result<PathBuf> {
    let dir = ensure_app_data_dir()?;
    let path = dir.join("profile.json");
    let content = serde_json::to_string_pretty(profile)?;
    fs::write(&path, content).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn append_note(markdown: &str) -> Result<PathBuf> {
    let path = notes_path();
    ensure_app_data_dir()?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    writeln!(file, "{markdown}")?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::UserProfile;

    #[test]
    fn summary_line_uses_available_fields() {
        let profile = UserProfile {
            name: "Arashi".into(),
            role: "Engineer".into(),
            company: "Projecteo".into(),
            description: String::new(),
        };
        assert_eq!(profile.summary_line(), "Arashi | Engineer | Projecteo");
    }
}
