//! C06: TDM/AI opt-out signals (cloud-plan.md §3.3, docs/legal-notes.md).
//!
//! The cloud gist pipeline fetches full article text only to make a gist and
//! then discards it; publishers that signal "no AI/TDM use" must not have
//! their full text fetched at all. Two machine-readable signals are honoured
//! here, both pure functions so the decision is testable offline:
//!
//! 1. **robots.txt directives** ([`robots_tdm_optout`]). A user-agent group
//!    that is an AI/TDM crawler carrying any non-empty `Disallow` rule is a
//!    reservation signal for the whole host. Known agents are the widely
//!    deployed AI crawlers (`GPTBot`, `ClaudeBot`, `Google-Extended`, ...);
//!    any *other* agent whose name looks AI-related (see
//!    [`looks_ai_related`]) lands in the same bucket.
//!
//! 2. **The `Content-Signal` response header** ([`content_signal_optout`]).
//!    Comma-separated `key=value` pairs; an AI/TDM-related key set to `no`
//!    (`ai-train=no`, `ai-input=no`, ...) is an opt-out.
//!
//! **The conservative rule for unclear reservations** (the documented
//! default the C06 card asks for): when a signal is present but its meaning
//! cannot be established with confidence, the pipeline treats it as an
//! opt-out and does not fetch the full text (the story still gets its
//! extractive gist from the feed body). Concretely:
//!
//! - Any `Disallow` under an AI-related user-agent - known or merely
//!   AI-looking - reserves the host for TDM purposes: respect it. The
//!   reservation is not scoped to the disallowed paths, because a partial
//!   block says the publisher is thinking about AI crawling and this code
//!   cannot tell how far the reservation reaches.
//! - A `Content-Signal` header that is present but carries no parseable
//!   `key=value` pair is an unclear signal: respect it.
//! - The absence of both signals is not a reservation (EU DSM Article 4
//!   requires machine-readable opt-outs), so the fetch proceeds under the
//!   existing robots/SSRF guards. A robots.txt that cannot be fetched is
//!   likewise treated as no signal, matching the robots layer's documented
//!   fail-open etiquette; the SSRF guard still fails closed.

/// AI/TDM crawler user-agents this code recognises explicitly (lowercase).
/// The list is a starting point, not a boundary: [`looks_ai_related`] catches
/// lookalikes and new names, and any of their `Disallow` rules reserves the
/// host either way.
pub const KNOWN_AI_AGENTS: &[&str] = &[
    "gptbot",
    "chatgpt-user",
    "chatgpt-agent",
    "ccbot",
    "anthropic-ai",
    "claudebot",
    "claude-web",
    "google-extended",
    "perplexitybot",
    "perplexity-ai",
    "omgilibot",
    "facebookbot",
    "meta-externalagent",
    "meta-externalfetcher",
    "amazonbot",
    "bytespider",
    "cohere-ai",
    "youbot",
];

/// Name fragments that mark a user-agent as AI/TDM-related even when it is
/// not in [`KNOWN_AI_AGENTS`] (new crawlers appear faster than lists grow).
/// Deliberately broad: a false positive only costs a full-text fetch (the
/// story still gets its extractive gist), never a privacy or access loss.
const AI_NAME_TOKENS: &[&str] = &[
    "gpt",
    "llm",
    "tdm",
    "claude",
    "gemini",
    "copilot",
    "anthropic",
    "openai",
    "deepseek",
    "mistral",
    "perplexity",
    "bard",
    "oai",
    "ai",
];

/// Is this user-agent name an AI/TDM crawler? True for the known list and
/// for any name containing an AI token (case-insensitive).
pub fn looks_ai_related(agent: &str) -> bool {
    let agent = agent.to_ascii_lowercase();
    if KNOWN_AI_AGENTS.contains(&agent.as_str()) {
        return true;
    }
    AI_NAME_TOKENS.iter().any(|t| agent.contains(t))
}

/// Does a robots.txt text reserve the host against AI/TDM crawling?
///
/// Returns a stable reason code when any user-agent group that looks
/// AI/TDM-related carries a non-empty `Disallow` rule (known agent:
/// `robots_tdm_disallow:<agent>`; unknown AI-looking agent:
/// `robots_tdm_unclear:<agent>`, the conservative unclear-reservation
/// rule). `None` means robots.txt carries no AI/TDM reservation - note
/// this is *not* a green light for crawling: the ordinary robots rules and
/// the SSRF guard still apply on top.
pub fn robots_tdm_optout(robots_text: &str) -> Option<String> {
    let mut agents: Vec<String> = Vec::new();
    let mut seen_rule = false;
    for raw in robots_text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((field, value)) = line.split_once(':') else {
            continue; // no colon: not a rule line
        };
        let field = field.trim().to_ascii_lowercase();
        let value = value.trim();
        match field.as_str() {
            "user-agent" => {
                if seen_rule {
                    // A rule closed the previous group: this starts a new one.
                    agents.clear();
                    seen_rule = false;
                }
                // The user-agent value may carry a version or comment
                // ("Bot/1.0 (details)"); the name is what runs up to the
                // first separator, and that is what the reason codes name.
                let agent = value
                    .to_ascii_lowercase()
                    .split(['/', ' ', '\t', '(', ';'])
                    .next()
                    .unwrap_or("")
                    .to_string();
                agents.push(agent);
            }
            "disallow" => {
                seen_rule = true;
                // An empty Disallow means "allow everything": no reservation.
                if value.is_empty() {
                    continue;
                }
                for agent in &agents {
                    if KNOWN_AI_AGENTS.contains(&agent.as_str()) {
                        return Some(format!("robots_tdm_disallow:{agent}"));
                    }
                    if looks_ai_related(agent) {
                        return Some(format!("robots_tdm_unclear:{agent}"));
                    }
                }
            }
            "allow" => {
                seen_rule = true;
                // Allow rules are not reservations; the group keeps its agents
                // so a later Disallow in the same group still counts.
            }
            _ => {} // unknown field: skip
        }
    }
    None
}

/// Does a `Content-Signal` response header signal an AI/TDM opt-out?
///
/// `None` means no opt-out signal: header absent or empty, or it parses into
/// `key=value` pairs that say nothing about AI/TDM (e.g. `search=yes`).
/// `Some(reason)` is an opt-out: an AI/TDM-related key set to `no`
/// (`content_signal:<key>`), or a present-but-unparseable header
/// (`content_signal_unclear`, the conservative unclear-signal rule).
pub fn content_signal_optout(header: Option<&str>) -> Option<String> {
    let header = header?.trim();
    if header.is_empty() {
        return None;
    }
    let mut parsed_any = false;
    for part in header.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once('=') else {
            // Present but not a key=value pair: an unclear signal is
            // respected, not guessed at.
            return Some("content_signal_unclear".to_string());
        };
        parsed_any = true;
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_ascii_lowercase();
        if (key.contains("ai") || key.contains("tdm")) && value == "no" {
            return Some(format!("content_signal:{key}"));
        }
    }
    if !parsed_any {
        // Nothing but separators: present but unparseable.
        return Some("content_signal_unclear".to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c06_known_ai_agent_disallow_reserves_the_host() {
        // The common shape: a publisher blocking the AI crawlers site-wide.
        let text = "User-agent: *\nDisallow:\n\nUser-agent: GPTBot\nDisallow: /\n";
        assert_eq!(
            robots_tdm_optout(text).as_deref(),
            Some("robots_tdm_disallow:gptbot")
        );
        // Same, with the agent listed after an unrelated group.
        let text = "User-agent: Googlebot\nDisallow: /tmp\nUser-agent: ClaudeBot\nDisallow: /ai\n";
        assert_eq!(
            robots_tdm_optout(text).as_deref(),
            Some("robots_tdm_disallow:claudebot")
        );
    }

    #[test]
    fn c06_unknown_ai_looking_agent_is_the_conservative_unclear_rule() {
        // An AI-looking agent not in the known list: any Disallow reserves
        // the host (unclear reservation -> respect it).
        let text = "User-agent: SomeNewAIBot\nDisallow: /\n";
        assert_eq!(
            robots_tdm_optout(text).as_deref(),
            Some("robots_tdm_unclear:somenewaibot")
        );
        // The token match is case-insensitive and substring-based.
        let text = "User-agent: LLM-Scraper/1.0\nDisallow: /private\n";
        assert!(
            robots_tdm_optout(text)
                .unwrap()
                .starts_with("robots_tdm_unclear:")
        );
    }

    #[test]
    fn c06_no_ai_agent_means_no_tdm_reservation() {
        // Ordinary crawl rules and search crawlers are not TDM reservations
        // (the robots layer handles crawl etiquette separately).
        let text = "User-agent: *\nDisallow: /private\nUser-agent: Googlebot\nDisallow: /tmp\n";
        assert_eq!(robots_tdm_optout(text), None);
        // An AI agent with no Disallow says nothing.
        let text = "User-agent: GPTBot\nAllow: /\n";
        assert_eq!(robots_tdm_optout(text), None);
        // An empty Disallow under an AI agent means "allow everything".
        let text = "User-agent: GPTBot\nDisallow:\n";
        assert_eq!(robots_tdm_optout(text), None);
        // Garbage never fabricates a reservation.
        assert_eq!(robots_tdm_optout("nocolon\n###\n"), None);
    }

    #[test]
    fn c06_content_signal_ai_keys_no_is_an_optout() {
        assert_eq!(
            content_signal_optout(Some("ai-train=no")).as_deref(),
            Some("content_signal:ai-train")
        );
        assert_eq!(
            content_signal_optout(Some("search=yes, ai-input=no, ai-train=no")).as_deref(),
            Some("content_signal:ai-input")
        );
        // Case and spacing insensitive.
        assert_eq!(
            content_signal_optout(Some("AI-Train=NO")).as_deref(),
            Some("content_signal:ai-train")
        );
        // TDM keys count too.
        assert_eq!(
            content_signal_optout(Some("tdm=no")).as_deref(),
            Some("content_signal:tdm")
        );
    }

    #[test]
    fn c06_content_signal_without_ai_keys_or_absent_is_no_signal() {
        assert_eq!(content_signal_optout(None), None);
        assert_eq!(content_signal_optout(Some("")), None);
        // Parses, but says nothing about AI/TDM.
        assert_eq!(content_signal_optout(Some("search=yes")), None);
        assert_eq!(content_signal_optout(Some("ai-train=yes")), None);
    }

    #[test]
    fn c06_content_signal_unclear_header_is_respected() {
        // Present but no parseable pair: the conservative rule treats an
        // unclear signal as an opt-out.
        assert_eq!(
            content_signal_optout(Some("garbage")).as_deref(),
            Some("content_signal_unclear")
        );
        assert_eq!(
            content_signal_optout(Some("ai-train")).as_deref(),
            Some("content_signal_unclear")
        );
    }

    #[test]
    fn c06_ai_name_tokens_are_broad_but_not_every_bot() {
        assert!(looks_ai_related("GPTBot"));
        assert!(looks_ai_related("mystery-llm-crawler"));
        assert!(looks_ai_related("ai-news-bot"));
        // Ordinary search/utility crawlers stay outside the TDM bucket.
        assert!(!looks_ai_related("Googlebot"));
        assert!(!looks_ai_related("Bingbot"));
        assert!(!looks_ai_related("DuckDuckBot"));
        assert!(!looks_ai_related("archive.org-bot"));
    }
}
