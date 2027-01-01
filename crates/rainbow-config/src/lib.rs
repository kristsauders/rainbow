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
    // Owner 2027-01-01: visual-feed lead images. `enabled` opts the
    // background fetch in; `backlog_per_tick` is the per-tick drain;
    // `max_stored` bounds the total stored images so the drain never
    // outruns the disk. Rendering is gated separately by feature.images.
    "fetch.images.enabled",
    "fetch.images.backlog_per_tick",
    "fetch.images.max_stored",
    "fetch.browser.enabled",
    "fetch.browser.allow",
];

/// T03: scheduler config with safe defaults (10-minute conditional ingest
/// poll; clean-visit head recomposition immediate by default, 0 seconds).
pub fn config_value(entries: &[(String, String)], key: &str) -> Option<String> {
    entries
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
}

/// T63: feature-flag helper. A `feature.<name>` key is on only when its value
/// is "true", "1", or "on" (case-insensitive); absent, unknown, or invalid
/// values mean off, so a typo can never enable a speculative feature.
pub fn feature_enabled(entries: &[(String, String)], name: &str) -> bool {
    config_value(entries, &format!("feature.{name}"))
        .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "on"))
}

/// T63: true when `key` is a well-formed `feature.<simple-token>` key. The
/// token is ASCII alphanumeric, `_`, or `-`, at most 40 chars. Anything else
/// starting with `feature.` is a typo and lands in the unknown list so
/// `rainbow validate` surfaces it.
fn is_feature_key(key: &str) -> bool {
    let Some(token) = key.strip_prefix("feature.") else {
        return false;
    };
    !token.is_empty()
        && token.len() <= 40
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Strips a trailing inline comment (" # ..." / "\t# ...") from a value.
/// The simple parser has no other comment handling, so a value line like
/// `strategy = "model"  # note` would otherwise keep the comment glued to
/// the value (and `strategy_for` would miss "model"). A '#' with no
/// whitespace before it is part of the value (e.g. inside a URL) and is
/// kept; a value that is only a comment becomes empty.
fn strip_inline_comment(s: &str) -> &str {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return s[..i].trim_end();
        }
    }
    s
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
            let value = strip_inline_comment(v.trim()).trim_matches('"').to_string();
            if KNOWN_KEYS.contains(&key.as_str())
                || is_feature_key(&key)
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

#[cfg(test)]
mod tests {
    use super::{feature_enabled, is_feature_key, parse_config};

    #[test]
    fn t63_feature_enabled_only_on_true_1_on() {
        let entries = parse_config(
            "[feature]\ngravity = \"on\"\nforms = \"1\"\nvoices = \"TRUE\"\nquiet = \"off\"\nbroken = \"maybe\"\n",
        )
        .0;
        assert!(feature_enabled(&entries, "gravity"));
        assert!(feature_enabled(&entries, "forms"));
        assert!(feature_enabled(&entries, "voices"));
        assert!(!feature_enabled(&entries, "quiet"));
        assert!(!feature_enabled(&entries, "broken"));
        assert!(!feature_enabled(&entries, "missing"));
    }

    #[test]
    fn t63_parse_config_accepts_feature_keys_and_rejects_typos() {
        let (entries, unknown) = parse_config(
            "[feature]\ngravity = \"off\"\nask_stream = \"off\"\nask-stream = \"off\"\n\
             [ui]\ntheme = \"auto\"\nfeature. = \"on\"\nfeature.bad key = \"on\"\n",
        );
        assert!(entries.contains(&("feature.gravity".to_string(), "off".to_string())));
        assert!(entries.contains(&("feature.ask_stream".to_string(), "off".to_string())));
        assert!(entries.contains(&("feature.ask-stream".to_string(), "off".to_string())));
        assert!(unknown.contains(&"ui.feature.".to_string()));
        assert!(unknown.contains(&"ui.feature.bad key".to_string()));
    }

    #[test]
    fn t63_feature_key_shape() {
        assert!(is_feature_key("feature.gravity"));
        assert!(is_feature_key("feature.a-b_c"));
        assert!(!is_feature_key("feature."));
        assert!(!is_feature_key("feature.bad key"));
        assert!(!is_feature_key("feature.dot.ted"));
        assert!(!is_feature_key(&format!("feature.{}", "x".repeat(41))));
        assert!(is_feature_key(&format!("feature.{}", "x".repeat(40))));
        assert!(!is_feature_key("ui.gravity"));
    }

    #[test]
    fn parse_config_strips_inline_comments_but_keeps_value_hashes() {
        // A trailing " # ..." comment must not glue itself to the value, or
        // strategy_for("figures") would miss "model" and the model figures
        // path never runs.
        let (entries, _) = parse_config(
            "[agent]\nfigures.strategy = \"model\"  # owner note\n\
             summary.strategy = \"model\"\t# tab comment\n",
        );
        assert_eq!(
            entries
                .iter()
                .find(|(k, _)| k == "agent.figures.strategy")
                .map(|(_, v)| v.as_str()),
            Some("model")
        );
        assert_eq!(
            entries
                .iter()
                .find(|(k, _)| k == "agent.summary.strategy")
                .map(|(_, v)| v.as_str()),
            Some("model")
        );
        // A '#' with no whitespace before it is part of the value (URLs).
        let (entries2, _) = parse_config("[model.x]\nendpoint = \"http://127.0.0.1:9292/v1\"\n");
        assert_eq!(
            entries2
                .iter()
                .find(|(k, _)| k == "model.x.endpoint")
                .map(|(_, v)| v.as_str()),
            Some("http://127.0.0.1:9292/v1")
        );
        // No comment: unchanged.
        let (entries3, _) = parse_config("[ui]\ntheme = \"auto\"\n");
        assert_eq!(
            entries3
                .iter()
                .find(|(k, _)| k == "ui.theme")
                .map(|(_, v)| v.as_str()),
            Some("auto")
        );
    }
}
