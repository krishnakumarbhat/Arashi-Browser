use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserRuntime {
    Reader,
    Servo,
}

#[derive(Debug, Clone)]
pub struct ServoRuntime {
    pub executable: Option<PathBuf>,
    pub status: String,
}

impl ServoRuntime {
    pub fn detect() -> Self {
        let executable = candidate_paths().into_iter().find(|path| path.is_file());

        let status = if let Some(path) = &executable {
            format!("Servo runtime available at {}", path.display())
        } else {
            "Servo runtime not detected. Set ARASHI_SERVO_BINARY, place a Servo binary in arashibrowser/bin/linux-x86_64/servo, or install servo on PATH to enable it.".into()
        };

        Self { executable, status }
    }

    pub fn available(&self) -> bool {
        self.executable.is_some()
    }

    pub fn launch(&self, url: &str) -> Result<()> {
        let executable = self.executable.as_ref().context(
            "Servo runtime is not configured. Set ARASHI_SERVO_BINARY, bundle a servo binary under arashibrowser/bin/linux-x86_64/servo, or install servo on PATH.",
        )?;

        Command::new(executable)
            .arg(url)
            .spawn()
            .with_context(|| format!("failed to launch Servo from {}", executable.display()))?;
        Ok(())
    }
}

fn candidate_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = env::var_os("ARASHI_SERVO_BINARY") {
        candidates.push(PathBuf::from(path));
    }

    for root in arashi_root_candidates() {
        candidates.push(root.join("bin/linux-x86_64/servo"));
        candidates.push(root.join("bin/servo"));
    }

    if let Some(path_entries) = env::var_os("PATH") {
        for entry in env::split_paths(&path_entries) {
            candidates.push(entry.join("servo"));
        }
    }

    candidates
}

fn arashi_root_candidates() -> Vec<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    let mut candidates = vec![manifest_dir.clone()];

    if manifest_dir.file_name().and_then(|name| name.to_str()) != Some("arashibrowser") {
        candidates.push(manifest_dir.join("arashibrowser"));
    }

    candidates
}
