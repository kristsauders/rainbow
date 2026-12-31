#![allow(clippy::must_use_candidate)]
//! Pure config.toml parsing and typed accessors.

/// W02: known flat config keys under [ui] / [ingest]; secrets are redacted on display.
pub const KNOWN_KEYS: &[&str] = &[
    "ui.theme",
    "ui.layout",
    "ingest.max_per_feed",
    "ingest.timeout_secs",
    "ingest.interval_secs",
    "ingest.head_refresh_secs",
    "scheduler.enabled",
    // S01: owner-directed retention (2026-12-30). Default 30 days when the
    // key is absent; 0 disables pruning.
    "retention.story_days",
    // R01: anonymous browser harvesting, opt-in.
    "fetch.articles.enabled",
    "fetch.articles.max_per_ingest",
    // Backlog drain: full articles for visible (significance > 0) stories
    // whose feed body is thin (< 160 chars) and never fetched. Jobs per
    // scheduler tick; 0 disables. Added 2026-12-30 after measuring 125
    // visible thin stories the first-come first-served ingest budget
    // never revisited.
    "fetch.articles.backlog_per_tick",
    "fetch.browser.enabled",
    "fetch.browser.allow",
    "fetch.browser.proxy",
];

/// T03: scheduler config with safe defaults (10-minute conditional ingest
/// poll; clean-visit head recomposition immediate by default, 0 seconds).
pub fn config_value(entries: &[(String, String)], key: &str) -> Option<String> {
    entries
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
}

pub fn parse_config(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let mut section = String::new();
    let mut entries = Vec::new();
    let mut unknown = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.trim().to_string();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = if section.is_empty() {
                k.trim().to_string()
            } else {
                format!("{}.{}", section, k.trim())
            };
            let value = v.trim().trim_matches('"').to_string();
            if KNOWN_KEYS.contains(&key.as_str())
                || (key.starts_with("model.")
                    && ["endpoint", "policy", "daily_limit", "model"]
                        .contains(&key.rsplit('.').next().unwrap_or("")))
                || (key.starts_with("agent.") && key.ends_with(".strategy"))
            {
                entries.push((key, value));
            } else {
                unknown.push(key);
            }
        }
    }
    (entries, unknown)
}

pub fn redact_secret(key: &str, value: &str) -> String {
    if ["token", "key", "password", "secret"]
        .iter()
        .any(|s| key.to_lowercase().contains(s))
    {
        return "<redacted>".to_string();
    }
    if (key.ends_with("endpoint") || value.contains("://"))
        && let Some((scheme, rest)) = value.split_once("://")
        && let Some((cred, host)) = rest.split_once('@')
    {
        let user = cred.split(':').next().unwrap_or("");
        return format!("{scheme}://{user}:<redacted>@{host}");
    }
    value.to_string()
}

/// T17: read the ingest fetch limits from config, clamped to safe bounds.
pub fn ingest_limits_from(entries: &[(String, String)]) -> (u64, usize) {
    let timeout = config_value(entries, "ingest.timeout_secs")
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(20, |v| v.clamp(5, 60));
    let max = config_value(entries, "ingest.max_per_feed")
        .and_then(|v| v.parse::<usize>().ok())
        .map_or(50, |v| v.clamp(1, 100));
    (timeout, max)
}

/// T17: UI defaults from config.toml ([ui] theme/layout); unknown values fall back.
pub fn ui_defaults_from(entries: &[(String, String)]) -> (String, String) {
    let theme = config_value(entries, "ui.theme")
        .filter(|v| ["system", "light", "dark"].contains(&v.as_str()))
        .unwrap_or_else(|| "system".into());
    let layout = config_value(entries, "ui.layout")
        .filter(|v| ["reading", "index"].contains(&v.as_str()))
        .unwrap_or_else(|| "reading".into());
    (theme, layout)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn scheduler_config(entries: &[(String, String)]) -> (bool, u64, u64) {
    let enabled =
        config_value(entries, "scheduler.enabled").is_none_or(|v| v != "false" && v != "0");
    let interval = config_value(entries, "ingest.interval_secs")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .map_or(600, |v| v as u64);
    // Clean-visit head recomposition is immediate by default so an ordinary
    // reload picks up unseen content; a positive value restores a minimum gap.
    let refresh = config_value(entries, "ingest.head_refresh_secs")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v >= 0)
        .map_or(0, |v| v as u64);
    (enabled, interval, refresh)
}
