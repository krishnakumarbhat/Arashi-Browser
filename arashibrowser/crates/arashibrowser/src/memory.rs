use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use chrono::Local;

use crate::profile::{app_data_dir, UserProfile};

const MEMORY_DIR_NAME: &str = "memory";
const CORE_MEMORY_FILE: &str = "CORE.md";

#[derive(Debug, Clone, Default)]
pub struct MemorySearchResult {
    pub core_matches: Vec<String>,
    pub daily_matches: Vec<String>,
}

impl MemorySearchResult {
    pub fn is_empty(&self) -> bool {
        self.core_matches.is_empty() && self.daily_matches.is_empty()
    }

    pub fn summary(&self) -> String {
        if self.is_empty() {
            return "No matching local memory found yet. Add a core fact or a daily note in the Memory tab first.".into();
        }

        let mut sections = Vec::new();

        if !self.core_matches.is_empty() {
            sections.push(format!(
                "Core memory\n{}",
                self.core_matches
                    .iter()
                    .map(|fact| format!("- {fact}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }

        if !self.daily_matches.is_empty() {
            sections.push(format!(
                "Recent daily notes\n{}",
                self.daily_matches
                    .iter()
                    .map(|note| format!("- {note}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }

        sections.join("\n\n")
    }
}

pub fn memory_dir() -> PathBuf {
    app_data_dir().join(MEMORY_DIR_NAME)
}

pub fn core_memory_path() -> PathBuf {
    memory_dir().join(CORE_MEMORY_FILE)
}

pub fn daily_memory_path() -> PathBuf {
    memory_dir().join(format!("{}.md", Local::now().format("%Y-%m-%d")))
}

pub fn ensure_memory_dir() -> Result<PathBuf> {
    let dir = memory_dir();
    fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    Ok(dir)
}

pub fn load_core_facts() -> Vec<String> {
    read_nonempty_lines(&core_memory_path())
        .into_iter()
        .map(|line| strip_bullet_prefix(&line))
        .collect()
}

pub fn load_recent_daily_notes(limit: usize) -> Vec<String> {
    let mut notes = Vec::new();
    for file in recent_daily_files(5) {
        for line in read_nonempty_lines(&file) {
            notes.push(strip_bullet_prefix(&line));
            if notes.len() >= limit {
                return notes;
            }
        }
    }
    notes
}

pub fn append_core_fact(fact: &str) -> Result<PathBuf> {
    let fact = normalize_memory_line(fact);
    ensure!(!fact.is_empty(), "memory fact cannot be empty");

    let path = core_memory_path();
    ensure_memory_dir()?;

    let existing = load_core_facts()
        .into_iter()
        .map(|line| line.to_ascii_lowercase())
        .collect::<Vec<_>>();

    if existing
        .iter()
        .any(|line| line == &fact.to_ascii_lowercase())
    {
        return Ok(path);
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    writeln!(file, "- {fact}")?;
    Ok(path)
}

pub fn append_daily_note(note: &str) -> Result<PathBuf> {
    let note = normalize_memory_line(note);
    ensure!(!note.is_empty(), "daily note cannot be empty");

    let path = daily_memory_path();
    ensure_memory_dir()?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    writeln!(file, "- [{}] {note}", Local::now().format("%H:%M"))?;
    Ok(path)
}

pub fn remember_profile(profile: &UserProfile) -> Result<()> {
    if !profile.name.trim().is_empty() {
        append_core_fact(&format!("Name: {}", profile.name.trim()))?;
    }
    if !profile.role.trim().is_empty() {
        append_core_fact(&format!("Role: {}", profile.role.trim()))?;
    }
    if !profile.company.trim().is_empty() {
        append_core_fact(&format!("Company: {}", profile.company.trim()))?;
    }
    if !profile.description.trim().is_empty() {
        append_core_fact(&format!("Work summary: {}", profile.description.trim()))?;
    }
    Ok(())
}

pub fn search(query: &str, limit: usize) -> MemorySearchResult {
    let terms = normalized_terms(query);
    if terms.is_empty() {
        return MemorySearchResult {
            core_matches: load_core_facts().into_iter().take(limit).collect(),
            daily_matches: load_recent_daily_notes(limit),
        };
    }

    let core_matches = load_core_facts()
        .into_iter()
        .filter(|line| memory_matches_query(line, &terms))
        .take(limit)
        .collect::<Vec<_>>();

    let daily_matches = load_recent_daily_notes(limit * 3)
        .into_iter()
        .filter(|line| memory_matches_query(line, &terms))
        .take(limit)
        .collect::<Vec<_>>();

    MemorySearchResult {
        core_matches,
        daily_matches,
    }
}

fn recent_daily_files(limit: usize) -> Vec<PathBuf> {
    let mut files = fs::read_dir(memory_dir())
        .ok()
        .into_iter()
        .flat_map(|entries| entries.flatten())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.ends_with(".md") && name != CORE_MEMORY_FILE)
                .unwrap_or(false)
        })
        .collect::<Vec<_>>();

    files.sort();
    files.reverse();
    files.truncate(limit);
    files
}

fn read_nonempty_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .ok()
        .map(|content| {
            content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

fn normalized_terms(value: &str) -> Vec<String> {
    value
        .split(|character: char| !character.is_ascii_alphanumeric())
        .map(str::trim)
        .filter(|term| term.len() > 1)
        .map(|term| term.to_ascii_lowercase())
        .collect::<Vec<_>>()
}

fn normalize_memory_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_bullet_prefix(value: &str) -> String {
    value.trim_start_matches("- ").trim().to_string()
}

fn memory_matches_query(line: &str, terms: &[String]) -> bool {
    let lowered = line.to_ascii_lowercase();
    terms.iter().all(|term| lowered.contains(term))
}

#[cfg(test)]
mod tests {
    use super::{memory_matches_query, normalize_memory_line, strip_bullet_prefix};

    #[test]
    fn bullet_prefix_is_removed() {
        assert_eq!(
            strip_bullet_prefix("- [09:00] Example note"),
            "[09:00] Example note"
        );
    }

    #[test]
    fn memory_match_requires_all_terms() {
        assert!(memory_matches_query(
            "Projecteo runs the Arashi browser shell",
            &["projecteo".into(), "arashi".into()]
        ));
        assert!(!memory_matches_query(
            "Projecteo runs the Arashi browser shell",
            &["projecteo".into(), "servo".into()]
        ));
    }

    #[test]
    fn normalize_memory_line_collapses_whitespace() {
        assert_eq!(normalize_memory_line("  local   first  "), "local first");
    }
}
