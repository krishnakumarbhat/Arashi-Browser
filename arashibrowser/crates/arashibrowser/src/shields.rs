use adblock::{lists::ParseOptions, request::Request, Engine, FilterSet};
use reqwest::Url;

use crate::logic::LinkItem;

const DEFAULT_NETWORK_RULES: &str = r#"
! Arashi shields starter set inspired by Brave's adblock-rust pipeline.
||doubleclick.net^
||googlesyndication.com^
||googleadservices.com^
||googletagmanager.com^
||google-analytics.com^
||connect.facebook.net^
||facebook.net^
||amazon-adsystem.com^
||taboola.com^
||outbrain.com^
||scorecardresearch.com^
||criteo.com^
||zedo.com^
||ads-twitter.com^
"#;

#[derive(Debug, Clone, Default)]
pub struct ShieldDecision {
    pub blocked: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct ShieldLinkReview {
    pub visible_links: Vec<LinkItem>,
    pub blocked_links: Vec<LinkItem>,
}

pub fn default_rule_count() -> usize {
    DEFAULT_NETWORK_RULES
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('!'))
        .count()
}

pub fn review_navigation(target: &str) -> ShieldDecision {
    let url =
        match Url::parse(target) {
            Ok(url) => url,
            Err(_) => return ShieldDecision {
                blocked: false,
                message:
                    "Shields skipped because the navigation target could not be parsed as a URL."
                        .into(),
            },
        };

    let host = match url.host_str() {
        Some(host) => host,
        None => {
            return ShieldDecision {
                blocked: false,
                message: "Shields skipped because the navigation target has no host.".into(),
            }
        }
    };

    let engine = build_engine();
    let result = engine.check_network_request_subset(
        &Request::preparsed(url.as_str(), host, host, "document", false),
        false,
        false,
    );
    let blocked = result.matched && result.exception.is_none();

    ShieldDecision {
        blocked,
        message: if blocked {
            format!(
                "Blocked by Arashi Shields before navigation. The target host matched a Brave-style ad or tracker rule: {host}."
            )
        } else {
            format!("Arashi Shields allowed navigation to {host}.")
        },
    }
}

pub fn filter_links(page_url: &str, links: Vec<LinkItem>) -> ShieldLinkReview {
    let engine = build_engine();
    let source_host = Url::parse(page_url)
        .ok()
        .and_then(|url| url.host_str().map(ToOwned::to_owned))
        .unwrap_or_default();

    let mut visible_links = Vec::new();
    let mut blocked_links = Vec::new();

    for link in links {
        if should_block_link(&engine, &source_host, &link.href) {
            blocked_links.push(link);
        } else {
            visible_links.push(link);
        }
    }

    ShieldLinkReview {
        visible_links,
        blocked_links,
    }
}

fn should_block_link(engine: &Engine, source_host: &str, href: &str) -> bool {
    let url = match Url::parse(href) {
        Ok(url) => url,
        Err(_) => return false,
    };
    let host = match url.host_str() {
        Some(host) => host,
        None => return false,
    };

    let third_party_request = !source_host.is_empty() && !same_site(source_host, host);
    let result = engine.check_network_request_subset(
        &Request::preparsed(
            url.as_str(),
            host,
            source_host,
            "document",
            third_party_request,
        ),
        false,
        false,
    );

    result.matched && result.exception.is_none()
}

fn build_engine() -> Engine {
    let mut filter_set = FilterSet::new(false);
    filter_set.add_filter_list(DEFAULT_NETWORK_RULES, ParseOptions::default());
    Engine::from_filter_set(filter_set, true)
}

fn same_site(source_host: &str, target_host: &str) -> bool {
    source_host == target_host
        || source_host.ends_with(&format!(".{target_host}"))
        || target_host.ends_with(&format!(".{source_host}"))
}

#[cfg(test)]
mod tests {
    use super::{default_rule_count, filter_links, review_navigation};
    use crate::logic::LinkItem;

    #[test]
    fn reports_rule_count() {
        assert!(default_rule_count() >= 10);
    }

    #[test]
    fn blocks_known_ad_host() {
        let decision = review_navigation("https://doubleclick.net");
        assert!(decision.blocked);
    }

    #[test]
    fn filters_tracker_links() {
        let review = filter_links(
            "https://example.com/article",
            vec![
                LinkItem {
                    text: "Readable".into(),
                    href: "https://example.com/next".into(),
                },
                LinkItem {
                    text: "Tracker".into(),
                    href: "https://connect.facebook.net/tr".into(),
                },
            ],
        );

        assert_eq!(review.visible_links.len(), 1);
        assert_eq!(review.blocked_links.len(), 1);
    }
}
