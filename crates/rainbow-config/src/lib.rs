#![allow(clippy::must_use_candidate)]
//! Pure config.toml parsing and typed accessors.

/// W02: known flat config keys under [ui] / [ingest]; secrets are redacted on display.
pub const KNOWN_KEYS: &[&str] = &[
    // C01: build profile. `local` (default) keeps every local feature;
    // `cloud` selects the anonymous public-service posture the
    // `rainbow-cloud` binary enforces. Any other value is a config error.
    "profile",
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

/// C01: the `profile` key selects the build posture. `local` (the default
/// when absent) keeps every local feature; `cloud` selects the anonymous
/// public-service posture. The value is read verbatim; [`profile`]
/// validates it.
pub fn profile_value(entries: &[(String, String)]) -> String {
    config_value(entries, "profile").unwrap_or_else(|| "local".to_string())
}

/// C01: the profile key must be exactly "local" or "cloud"; anything else
/// is a config error with a plain-language message.
///
/// # Errors
///
/// Returns `Err` naming the invalid value when `profile` is neither
/// "local" nor "cloud".
pub fn profile(entries: &[(String, String)]) -> Result<&'static str, String> {
    match profile_value(entries).as_str() {
        "local" => Ok("local"),
        "cloud" => Ok("cloud"),
        other => Err(format!(
            "profile must be \"local\" or \"cloud\", got \"{other}\""
        )),
    }
}

/// C01: the cloud binary refuses to start unless the config explicitly
/// selects the cloud profile. The local build is the default `rainbow`
/// binary and never needs this key; the local build accepts either value
/// for testing (cloud-plan.md §3.1).
///
/// # Errors
///
/// Returns `Err` naming the required key when the profile is anything
/// other than "cloud" (including absent).
pub fn require_cloud_profile(entries: &[(String, String)]) -> Result<(), String> {
    match profile(entries)? {
        "cloud" => Ok(()),
        _ => Err(
            "the cloud build requires profile = \"cloud\" in config.toml; the local \
             reader is the default `rainbow` binary"
                .to_string(),
        ),
    }
}

/// C01: settings that violate the cloud posture. The cloud binary refuses
/// them at startup and `validate`. C01 names images (the cloud serves no
/// images at all, and no image jobs may run); C07 grows this list (remote
/// provider allowlist, ask/research strategies, accounts/cookies if any
/// ever exist). Plain errors, never paths or secrets.
pub fn cloud_posture_errors(entries: &[(String, String)]) -> Vec<String> {
    let mut errors = Vec::new();
    if feature_enabled(entries, "images") {
        errors.push(
            "feature.images must be off in the cloud profile: the cloud serves no images"
                .to_string(),
        );
    }
    let images_fetch_on = config_value(entries, "fetch.images.enabled")
        .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "on"));
    if images_fetch_on {
        errors.push(
            "fetch.images.enabled must be off in the cloud profile: no image jobs run in the cloud"
                .to_string(),
        );
    }
    errors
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
                    && [
                        // C04: `api_key` is a *reference* (`env:VAR` or a
                        // mode-600 secret file path), never a raw key; the
                        // resolver refuses raw values, and `redact_secret`
                        // masks the key on display regardless.
                        "endpoint",
                        "policy",
                        "daily_limit",
                        "model",
                        "api_key",
                        // C05: the gist call shape (cloud-plan.md §6):
                        // provider preferences, the output cap, sampling,
                        // the input char cap, the retry/backoff policy,
                        // the monthly spend cap and the unit prices used
                        // to estimate spend when a provider reports none.
                        "max_tokens",
                        "temperature",
                        "provider_sort",
                        "data_collection",
                        "allow_fallbacks",
                        "input_max_chars",
                        "retries",
                        "retry_backoff_secs",
                        "monthly_cap_usd",
                        "estimate_prompt_usd_per_1k",
                        "estimate_completion_usd_per_1k",
                    ]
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
    use super::{
        cloud_posture_errors, feature_enabled, is_feature_key, parse_config, profile,
        profile_value, require_cloud_profile,
    };

    #[test]
    fn c01_profile_key_parsed_and_defaulted() {
        // `profile` is a known flat key; absent means the local default.
        let (entries, unknown) = parse_config("profile = \"cloud\"\n");
        assert!(unknown.is_empty(), "profile is a known key: {unknown:?}");
        assert_eq!(profile(&entries).unwrap(), "cloud");
        let (entries, _) = parse_config("[ui]\ntheme = \"auto\"\n");
        assert_eq!(profile_value(&entries), "local");
        assert_eq!(profile(&entries).unwrap(), "local");
        // Anything else is a config error, named plainly.
        let (entries, _) = parse_config("profile = \"banana\"\n");
        let err = profile(&entries).unwrap_err();
        assert!(err.contains("banana"), "{err}");
    }

    #[test]
    fn c01_require_cloud_profile_locks_the_cloud_binary() {
        // The cloud build runs only on an explicit `profile = "cloud"`.
        let (entries, _) = parse_config("profile = \"cloud\"\n");
        assert!(require_cloud_profile(&entries).is_ok());
        let (entries, _) = parse_config("profile = \"local\"\n");
        let err = require_cloud_profile(&entries).unwrap_err();
        assert!(err.contains("profile = \"cloud\""), "{err}");
        let (entries, _) = parse_config("[ui]\ntheme = \"auto\"\n");
        assert!(require_cloud_profile(&entries).is_err(), "missing profile");
    }

    #[test]
    fn c01_cloud_posture_rejects_images_on() {
        let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"on\"\n");
        let errors = cloud_posture_errors(&entries);
        assert!(
            errors.iter().any(|e| e.contains("feature.images")),
            "{errors:?}"
        );
        // The image fetch job is the same surface: off in cloud too.
        let (entries, _) =
            parse_config("profile = \"cloud\"\n[fetch]\nimages.enabled = \"true\"\n");
        assert!(
            cloud_posture_errors(&entries)
                .iter()
                .any(|e| e.contains("fetch.images.enabled")),
            "{:?}",
            cloud_posture_errors(&entries)
        );
        // A clean cloud config has no posture violations.
        let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"off\"\n");
        assert!(
            cloud_posture_errors(&entries).is_empty(),
            "images off is clean"
        );
    }

    #[test]
    fn c04_model_api_key_reference_parsed() {
        // C04: `model.<task>.api_key` is a known key. The value is a
        // reference (`env:VAR` or a secret file path), never a raw key,
        // and `redact_secret` still masks it on display.
        let (entries, unknown) =
            parse_config("[model]\nsummary.api_key = \"env:OPENROUTER_API_KEY\"\n");
        assert!(unknown.is_empty(), "api_key is a known key: {unknown:?}");
        assert!(entries.contains(&(
            "model.summary.api_key".to_string(),
            "env:OPENROUTER_API_KEY".to_string()
        )));
        // The value is masked like any other secret-bearing key.
        assert_eq!(
            crate::redact_secret("model.summary.api_key", "env:OPENROUTER_API_KEY"),
            "<redacted>"
        );
        // A raw key pasted into config parses but can never become the
        // key: the resolver refuses non-reference values (C04).
        let (entries, unknown) =
            parse_config("[model]\nsummary.api_key = \"c04-not-a-reference\"\n");
        assert!(
            unknown.is_empty(),
            "raw value is still a known key: {unknown:?}"
        );
        assert!(entries.contains(&(
            "model.summary.api_key".to_string(),
            "c04-not-a-reference".to_string()
        )));
    }

    #[test]
    fn c05_summary_model_keys_parsed() {
        // C05: the gist call-shape keys under [model] are known keys with
        // their values intact (the adapter clamps and defaults them).
        let (entries, unknown) = parse_config(
            "profile = \"cloud\"\n\
             [agent]\nsummary.strategy = \"model\"\n\
             [model]\n\
             summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
             summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
             summary.api_key = \"env:OPENROUTER_API_KEY\"\n\
             summary.max_tokens = \"1024\"\n\
             summary.temperature = \"0.2\"\n\
             summary.provider_sort = \"price\"\n\
             summary.data_collection = \"deny\"\n\
             summary.allow_fallbacks = \"true\"\n\
             summary.input_max_chars = \"6000\"\n\
             summary.retries = \"1\"\n\
             summary.retry_backoff_secs = \"2\"\n\
             summary.monthly_cap_usd = \"25\"\n\
             summary.estimate_prompt_usd_per_1k = \"0.0001\"\n\
             summary.estimate_completion_usd_per_1k = \"0.0002\"\n",
        );
        assert!(unknown.is_empty(), "C05 keys are known: {unknown:?}");
        for (key, want) in [
            ("model.summary.max_tokens", "1024"),
            ("model.summary.temperature", "0.2"),
            ("model.summary.provider_sort", "price"),
            ("model.summary.data_collection", "deny"),
            ("model.summary.allow_fallbacks", "true"),
            ("model.summary.input_max_chars", "6000"),
            ("model.summary.retries", "1"),
            ("model.summary.retry_backoff_secs", "2"),
            ("model.summary.monthly_cap_usd", "25"),
            ("model.summary.estimate_prompt_usd_per_1k", "0.0001"),
            ("model.summary.estimate_completion_usd_per_1k", "0.0002"),
        ] {
            assert!(
                entries.contains(&(key.to_string(), want.to_string())),
                "{key} = {want} parsed"
            );
        }
        // A typo under [model] still lands in the unknown list.
        let (_, unknown) = parse_config("[model]\nsummary.tokens_max = \"1\"\n");
        assert!(
            unknown.contains(&"model.summary.tokens_max".to_string()),
            "typos are surfaced: {unknown:?}"
        );
    }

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
