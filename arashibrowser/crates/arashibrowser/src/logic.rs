use arashi_core::ArashiManifest;
use reqwest::Url;
use serde::Deserialize;

use crate::profile::UserProfile;
use crate::tasks;

pub const START_PAGE_URI: &str = "https://arashi.local/start";
pub const SEARCH_ENGINE_NAME: &str = "DuckDuckGo HTML";
pub const SEARCH_HOME_URI: &str = "https://duckduckgo.com/";
pub const SEARCH_BASE: &str = "https://duckduckgo.com/html/?q=";
pub const DNS_PROVIDER_NAME: &str = "OpenDNS";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatMode {
    Chat,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentIntent {
    Navigate(String),
    Back,
    Forward,
    Reload,
    SummarizePage,
    ShowTopics,
    ExtractLinks,
    SaveNote,
    ShowProfile,
    ShowMemory,
    Remember(String),
    RecallMemory(String),
    ShowTasks,
    ScheduleTask(String),
    ExplainPrivacy,
    AutomationRequest(String),
    AnswerFromPage(String),
    Help,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PageSnapshot {
    pub title: String,
    pub url: String,
    pub body: String,
    #[serde(default)]
    pub headings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkItem {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkCollection {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub links: Vec<LinkItem>,
}

#[allow(dead_code)]
pub fn default_mode_description(mode: ChatMode) -> &'static str {
    match mode {
        ChatMode::Chat => "Ask questions about the current page or any topic.",
        ChatMode::Agent => {
            "Let Arashi navigate, remember local context, schedule repeatable work, and keep execution local-first."
        }
    }
}

pub fn suggestions(mode: ChatMode) -> [(&'static str, &'static str); 3] {
    match mode {
        ChatMode::Chat => [
            ("Summarize this page", "Summarize this page"),
            (
                "What topics does this page talk about?",
                "What topics does this page talk about?",
            ),
            (
                "Extract links from this page",
                "Extract links from this page",
            ),
        ],
        ChatMode::Agent => [
            ("Open Projecteo", "Open projecteo.dev"),
            (
                "Remember this project locally",
                "Remember that Arashi should keep browser memory on-device only",
            ),
            (
                "Schedule a daily briefing",
                "Schedule this to run daily at 8am",
            ),
        ],
    }
}

pub fn classify_prompt(input: &str, mode: ChatMode) -> AgentIntent {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return AgentIntent::Help;
    }

    let lowered = trimmed.to_ascii_lowercase();

    if lowered == "back" || lowered.contains("go back") {
        return AgentIntent::Back;
    }
    if lowered == "forward" || lowered.contains("go forward") {
        return AgentIntent::Forward;
    }
    if lowered.contains("reload") || lowered.contains("refresh") {
        return AgentIntent::Reload;
    }
    if lowered.contains("save a note") || lowered.contains("save note") {
        return AgentIntent::SaveNote;
    }
    if lowered.starts_with("remember ") || lowered.starts_with("save this:") {
        return AgentIntent::Remember(
            trimmed
                .trim_start_matches("Remember")
                .trim_start_matches("remember")
                .trim_start_matches("save this:")
                .trim()
                .to_string(),
        );
    }
    if lowered == "show memory" || lowered == "open memory" {
        return AgentIntent::ShowMemory;
    }
    if lowered.contains("what do you remember") || lowered.contains("search memory") {
        return AgentIntent::RecallMemory(trimmed.to_string());
    }
    if lowered.contains("show profile")
        || lowered.contains("open profile")
        || lowered.contains("my details")
        || lowered.contains("my profile")
    {
        return AgentIntent::ShowProfile;
    }
    if lowered == "show tasks" || lowered == "open tasks" || lowered.contains("scheduled tasks") {
        return AgentIntent::ShowTasks;
    }
    if lowered.contains("privacy") || lowered.contains("security") || lowered.contains("shield") {
        return AgentIntent::ExplainPrivacy;
    }
    if lowered.contains("extract links") || lowered.contains("links on this page") {
        return AgentIntent::ExtractLinks;
    }
    if lowered.contains("topics") || lowered.contains("what topics") {
        return AgentIntent::ShowTopics;
    }
    if lowered.contains("summarize") || lowered.contains("summary") {
        return AgentIntent::SummarizePage;
    }

    for prefix in ["open ", "go to ", "navigate to ", "visit "] {
        if let Some(target) = lowered.strip_prefix(prefix) {
            let start = trimmed.len() - target.len();
            return AgentIntent::Navigate(trimmed[start..].trim().to_string());
        }
    }

    if lowered.starts_with("http://")
        || lowered.starts_with("https://")
        || lowered == "arashi://start"
        || looks_like_domain(trimmed)
    {
        return AgentIntent::Navigate(trimmed.to_string());
    }

    if mode == ChatMode::Agent && tasks::parse_schedule_text(trimmed).is_some() {
        return AgentIntent::ScheduleTask(trimmed.to_string());
    }

    if mode == ChatMode::Agent
        && (lowered.contains("click")
            || lowered.contains("type")
            || lowered.contains("fill")
            || lowered.contains("submit")
            || lowered.contains("order")
            || lowered.contains("buy"))
    {
        return AgentIntent::AutomationRequest(trimmed.to_string());
    }

    AgentIntent::AnswerFromPage(trimmed.to_string())
}

pub fn normalize_navigation_target(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("arashi://start") {
        return START_PAGE_URI.into();
    }
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
    {
        return trimmed.into();
    }
    if looks_like_domain(trimmed) {
        return format!("https://{trimmed}");
    }

    Url::parse_with_params("https://duckduckgo.com/html/", &[("q", trimmed)])
        .map(|url| url.to_string())
        .unwrap_or_else(|_| {
            let query = trimmed
                .split_whitespace()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("+");
            format!("{SEARCH_BASE}{query}")
        })
}

pub fn display_uri(uri: &str) -> String {
    if uri.starts_with(START_PAGE_URI) {
        "arashi://start".into()
    } else {
        uri.into()
    }
}

pub fn summarize_page(snapshot: &PageSnapshot) -> String {
    let excerpt = compact_text(&snapshot.body, 420);
    let headings = if snapshot.headings.is_empty() {
        "No major headings detected on the page.".into()
    } else {
        snapshot
            .headings
            .iter()
            .take(4)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" | ")
    };

    format!(
        "Page summary\n\nTitle: {}\nURL: {}\nHeadings: {}\n\nMain text\n{}",
        snapshot.title, snapshot.url, headings, excerpt
    )
}

pub fn page_topics(snapshot: &PageSnapshot) -> String {
    let topics = if !snapshot.headings.is_empty() {
        snapshot
            .headings
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
    } else {
        compact_text(&snapshot.body, 240)
            .split('.')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .take(3)
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>()
    };

    if topics.is_empty() {
        format!(
            "I could not infer stable topics from {} yet. Try a page with more readable text.",
            snapshot.title
        )
    } else {
        format!(
            "Likely topics on this page\n\n{}",
            topics
                .iter()
                .map(|topic| format!("- {topic}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

pub fn answer_from_page(question: &str, snapshot: &PageSnapshot, profile: &UserProfile) -> String {
    let profile_prefix = if profile.name.trim().is_empty() {
        String::new()
    } else {
        format!("{}, ", profile.name.trim())
    };
    let excerpt = compact_text(&snapshot.body, 360);
    let headings = snapshot
        .headings
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join(" | ");

    format!(
        "{profile_prefix}here is the closest local answer I can provide for \"{question}\".\n\nPage: {}\nURL: {}\nHeadings: {}\n\nReadable excerpt\n{}\n\nThis build stays local-first and does not send page contents to a remote provider by default.",
        snapshot.title,
        snapshot.url,
        if headings.is_empty() { "No headings detected" } else { &headings },
        excerpt,
    )
}

pub fn summarize_links(links: &LinkCollection) -> String {
    if links.links.is_empty() {
        return format!("No links were found on {}.", links.title);
    }

    let body = links
        .links
        .iter()
        .take(10)
        .map(|link| {
            let text = if link.text.trim().is_empty() {
                "Untitled link"
            } else {
                link.text.trim()
            };
            format!("- {text} -> {}", link.href)
        })
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "Top links on {}\n\nURL: {}\n{}",
        links.title, links.url, body
    )
}

pub fn privacy_response(manifest: &ArashiManifest) -> String {
    format!(
        "{}\n\nRuntime posture\n- Ephemeral browsing context\n- Sensitive browser permissions denied by default\n- Developer extras, hyperlink auditing, WebRTC, media stream, and encrypted media disabled\n- Crypto, wallet, rewards, and web3 surfaces removed\n\nProduct profile\n{}",
        manifest.summary(),
        manifest
            .disabled_features()
            .map(|feature| feature.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    )
}

pub fn help_message(mode: ChatMode) -> String {
    match mode {
        ChatMode::Chat => {
            "Try prompts like: Summarize this page, What topics does this page talk about?, Extract links from this page, or Explain browser privacy.".into()
        }
        ChatMode::Agent => {
            "Try prompts like: Open projecteo.dev, Remember that I work on Projecteo, Schedule this to run daily at 8am, Show tasks, or Explain browser privacy.".into()
        }
    }
}

pub fn should_offer_schedule_nudge(prompt: &str, mode: ChatMode) -> bool {
    if mode != ChatMode::Agent {
        return false;
    }

    let lowered = prompt.to_ascii_lowercase();
    (lowered.contains("briefing")
        || lowered.contains("monitor")
        || lowered.contains("track")
        || lowered.contains("check")
        || lowered.contains("summary")
        || lowered.contains("research"))
        && tasks::parse_schedule_text(prompt).is_none()
}

pub fn note_markdown(snapshot: &PageSnapshot) -> String {
    format!(
        "## {}\n\nSource: {}\n\n{}\n",
        snapshot.title,
        snapshot.url,
        compact_text(&snapshot.body, 800),
    )
}

fn looks_like_domain(value: &str) -> bool {
    value.contains('.') && !value.contains(' ') && !value.starts_with('.') && !value.ends_with('.')
}

fn compact_text(text: &str, limit: usize) -> String {
    let mut compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() > limit {
        compact = compact.chars().take(limit).collect::<String>();
        compact.push_str("...");
    }
    if compact.is_empty() {
        "This page does not expose readable body text yet.".into()
    } else {
        compact
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify_prompt, normalize_navigation_target, should_offer_schedule_nudge, AgentIntent,
        ChatMode, START_PAGE_URI,
    };

    #[test]
    fn bare_domain_upgrades_to_https() {
        assert_eq!(
            normalize_navigation_target("example.com"),
            "https://example.com"
        );
    }

    #[test]
    fn default_start_uri_is_supported() {
        assert_eq!(
            normalize_navigation_target("arashi://start"),
            START_PAGE_URI
        );
    }

    #[test]
    fn summarize_prompt_is_classified() {
        assert_eq!(
            classify_prompt("Summarize this page", ChatMode::Chat),
            AgentIntent::SummarizePage
        );
    }

    #[test]
    fn freeform_queries_use_duckduckgo_html() {
        let target = normalize_navigation_target("privacy news");
        assert!(target.starts_with("https://duckduckgo.com/html/?q="));
        assert!(target.contains("privacy+news"));
    }

    #[test]
    fn remember_prompt_is_classified() {
        assert_eq!(
            classify_prompt("Remember that Arashi uses local memory", ChatMode::Agent),
            AgentIntent::Remember("that Arashi uses local memory".into())
        );
    }

    #[test]
    fn schedule_nudge_is_available_for_research_prompts() {
        assert!(should_offer_schedule_nudge(
            "Research competitor pricing",
            ChatMode::Agent
        ));
    }
}
