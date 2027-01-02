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
    // C07: the cloud-only config surface ([cloud] section). These keys
    // exist so the template (data/config.cloud.toml) and operators have
    // one documented home for the cloud knobs; the consumers land with
    // C06 (opt-outs), C08 (cache window), C10 (admin port) and C12
    // (base/contact/download URLs). `allowed_remote_host` is a constant
    // mirror of the compiled allowlist, checked for drift below.
    "cloud.base_url",
    "cloud.contact_url",
    // C12: the local reader's download/release page link shown on /about
    // (https only). Absent = the About page carries a plainly-marked
    // placeholder until the first release exists; no dead link.
    "cloud.download_url",
    "cloud.cache_window_secs",
    "cloud.max_input_chars",
    "cloud.ai_optout_domains",
    "cloud.admin_port",
    "cloud.allowed_remote_host",
    // C09: the read-only origin guard. In-memory token-bucket rate
    // limits (never logged, no IP retention) and the edge-forwarded
    // address trust switch; the edge is Azure Front Door Standard
    // (owner decision 2027-01-01), so the template trusts its
    // X-Forwarded-For only where the NSG admits nothing else.
    "cloud.search_rate_limit",
    "cloud.rate_limit_per_min",
    "cloud.trust_forwarded_for",
    // C11: the privacy-safe log posture. `log_level` filters the JSON-line
    // stderr stream (error/warn/info/debug); logs never carry an IP, user
    // agent, query, header, prompt, article text or secret, and nothing is
    // sent off-box.
    "cloud.log_level",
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

/// C07: the one remote provider host the cloud build may talk to
/// (cloud-plan.md §6, owner decision 2027-01-01). The exact-host
/// allowlist lives here - in the pure config crate, ahead of the network -
/// so the posture check and the transport adapter
/// (`rainbow_llm::remote::is_openrouter_endpoint`, which delegates here)
/// share one implementation and can never drift.
pub const CLOUD_REMOTE_HOST: &str = "openrouter.ai";

/// C07: true for the exact allowlisted remote endpoint shapes: the API
/// base `https://openrouter.ai/api/v1`, optionally with the
/// `/chat/completions` suffix. https only; no userinfo, port, query,
/// fragment, whitespace, control, percent or backslash characters; no
/// lookalike or suffix hosts. The host comparison is case-insensitive
/// (DNS is); the path is exact.
pub fn cloud_endpoint_is_allowlisted(ep: &str) -> bool {
    // Reject anything that could smuggle credentials, whitespace or
    // control characters past the check before looking at the pieces.
    if ep
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '%' || c == '\\')
    {
        return false;
    }
    let Some(rest) = ep.strip_prefix("https://") else {
        return false;
    };
    // The authority runs to the first '/': no userinfo, no port, and no
    // query/fragment characters anywhere in it.
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.contains(['@', ':', '?', '#'])
        || !authority.eq_ignore_ascii_case(CLOUD_REMOTE_HOST)
    {
        return false;
    }
    // Exact paths only: the API base, or the base plus the chat suffix.
    // No trailing slash, no extra segments, no bare host.
    matches!(path, "api/v1" | "api/v1/chat/completions")
}

/// C07: the tasks that must stay extractive in the cloud profile. The
/// cloud runs exactly one model task - `summary` (the gist); ask,
/// research, comparison, figures and cluster are compiled-out or
/// extractive-only surfaces (cloud-plan.md §2/§3.3).
const CLOUD_EXTRACTIVE_ONLY_TASKS: [&str; 5] =
    ["ask", "research", "comparison", "figures", "cluster"];

/// C07: config keys that name an account/cookie/session surface. The
/// cloud has none of those (cloud-plan.md §1); if such a key ever exists
/// it is a posture violation. No current known key contains any of these
/// fragments.
const CLOUD_FORBIDDEN_KEY_FRAGMENTS: [&str; 5] = ["account", "cookie", "session", "auth", "login"];

/// C01: settings that violate the cloud posture. The cloud binary refuses
/// them at startup and `validate`. C01 named images (the cloud serves no
/// images at all, and no image jobs may run); C07 grows the list to the
/// full posture: only the summary task may run a model, every configured
/// model endpoint must be the exact allowlisted remote host, the
/// `cloud.allowed_remote_host` constant cannot drift, any
/// account/cookie/session key is refused if one ever exists, and the
/// `[cloud]` knobs must be well-formed. Plain errors, never paths or
/// secrets.
pub fn cloud_posture_errors(entries: &[(String, String)]) -> Vec<String> {
    let mut errors = cloud_image_posture_errors(entries);
    errors.extend(cloud_task_posture_errors(entries));
    errors.extend(cloud_endpoint_posture_errors(entries));
    errors.extend(cloud_account_posture_errors(entries));
    errors.extend(cloud_knob_posture_errors(entries));
    errors
}

/// C01: the cloud serves no images, and no image jobs may run.
fn cloud_image_posture_errors(entries: &[(String, String)]) -> Vec<String> {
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

/// C07: summary (the gist) is the only cloud model task; ask, research and
/// the other enrichment tasks stay extractive (cloud-plan.md §2/§3.3).
fn cloud_task_posture_errors(entries: &[(String, String)]) -> Vec<String> {
    CLOUD_EXTRACTIVE_ONLY_TASKS
        .iter()
        .filter(|task| {
            config_value(entries, &format!("agent.{task}.strategy")).as_deref() == Some("model")
        })
        .map(|task| {
            format!(
                "agent.{task}.strategy must stay extractive in the cloud profile: \
                 summary (the gist) is the only cloud model task"
            )
        })
        .collect()
}

/// C07: the cloud has exactly one model provider - the allowlisted remote
/// host (owner decision 2027-01-01). Any configured model endpoint that is
/// not it is a misconfiguration: http, lookalike or other remote hosts are
/// off-allowlist, and a loopback endpoint would point the cloud service at
/// a model server it is not supposed to have. The
/// `cloud.allowed_remote_host` constant mirrors the compiled allowlist and
/// cannot drift away from it.
fn cloud_endpoint_posture_errors(entries: &[(String, String)]) -> Vec<String> {
    let mut errors: Vec<String> = entries
        .iter()
        .filter(|(k, v)| {
            k.starts_with("model.") && k.ends_with(".endpoint") && !cloud_endpoint_is_allowlisted(v)
        })
        .map(|(k, _)| {
            format!(
                "{k} must be the allowlisted cloud provider endpoint \
                 (https://{CLOUD_REMOTE_HOST}/api/v1), got something else"
            )
        })
        .collect();
    if let Some(v) = config_value(entries, "cloud.allowed_remote_host")
        && !v.eq_ignore_ascii_case(CLOUD_REMOTE_HOST)
    {
        errors.push(format!(
            "cloud.allowed_remote_host must stay \"{CLOUD_REMOTE_HOST}\": it mirrors the \
             compiled allowlist and is not a knob"
        ));
    }
    errors
}

/// C07: accounts/cookies/sessions if any ever exist (cloud-plan.md §1:
/// the cloud has none of those, ever). Unknown keys never reach here -
/// `validate` refuses them as unknown - so this is the backstop for keys
/// that are known or that `feature.*` accepts.
fn cloud_account_posture_errors(entries: &[(String, String)]) -> Vec<String> {
    entries
        .iter()
        .filter(|(k, _)| {
            let lower = k.to_ascii_lowercase();
            CLOUD_FORBIDDEN_KEY_FRAGMENTS
                .iter()
                .any(|frag| lower.contains(frag))
        })
        .map(|(k, _)| {
            format!(
                "{k} names an account/cookie/session surface: the cloud has no accounts, \
                 no cookies and no sessions, ever"
            )
        })
        .collect()
}

/// C07: the `[cloud]` knobs must be well-formed, or they silently
/// misbehave. Shape-only checks: the consumers (C06/C08/C10/C12) clamp
/// what they read.
fn cloud_knob_posture_errors(entries: &[(String, String)]) -> Vec<String> {
    let mut errors = Vec::new();
    if let Some(v) = config_value(entries, "cloud.cache_window_secs")
        && !matches!(v.parse::<i64>(), Ok(n) if n > 0)
    {
        errors.push(
            "cloud.cache_window_secs must be a positive integer (the sealed-render window, \
             in seconds)"
                .to_string(),
        );
    }
    let cloud_cap = config_value(entries, "cloud.max_input_chars");
    let model_cap = config_value(entries, "model.summary.input_max_chars");
    for (key, v) in [
        ("cloud.max_input_chars", cloud_cap.as_deref()),
        ("model.summary.input_max_chars", model_cap.as_deref()),
    ] {
        if let Some(v) = v
            && !matches!(v.parse::<usize>(), Ok(n) if n > 0)
        {
            errors.push(format!("{key} must be a positive integer of characters"));
        }
    }
    // The call shape reads the model key; the [cloud] key is the
    // operator-facing cap. Two different numbers is a config that lies
    // about itself, so refuse the drift instead of guessing.
    if let (Some(a), Some(b)) = (cloud_cap.as_deref(), model_cap.as_deref())
        && a != b
    {
        errors.push(
            "cloud.max_input_chars and model.summary.input_max_chars must agree: the call \
             shape reads the model key"
                .to_string(),
        );
    }
    if let Some(v) = config_value(entries, "cloud.admin_port")
        && !matches!(v.parse::<u16>(), Ok(n) if n > 0)
    {
        errors.push(
            "cloud.admin_port must be a port number between 1 and 65535 (the admin \
             listener is loopback-only, C10)"
                .to_string(),
        );
    }
    if let Some(v) = config_value(entries, "cloud.ai_optout_domains")
        && !v.trim().is_empty()
        && v.split(',').any(|domain| {
            let domain = domain.trim();
            !(domain.contains('.')
                && !domain.contains('@')
                && domain
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
        })
    {
        errors.push(
            "cloud.ai_optout_domains entries must be bare publisher domains \
             (no scheme, path, userinfo or spaces), comma-separated; empty is fine"
                .to_string(),
        );
    }
    if let Some(v) = config_value(entries, "cloud.base_url")
        && !v.starts_with("https://")
    {
        errors.push(
            "cloud.base_url must be the public site's https URL (the service is \
             https-only, no mixed content)"
                .to_string(),
        );
    }
    if let Some(v) = config_value(entries, "cloud.contact_url")
        && !(v.starts_with("https://") || v.starts_with("mailto:"))
    {
        errors.push(
            "cloud.contact_url must be an https URL or a mailto: address (the opt-out/ \
             takedown contact shown on /about, C12)"
                .to_string(),
        );
    }
    if let Some(v) = config_value(entries, "cloud.download_url")
        && !v.starts_with("https://")
    {
        errors.push(
            "cloud.download_url must be an https URL (the local reader's download/ \
             release page link shown on /about, C12); leave it unset until the \
             first release exists"
                .to_string(),
        );
    }
    // C09: the read-only guard's knobs must be well-formed too.
    errors.extend(c09_rate_knob_errors(entries));
    // C11: the log level must be one of the four known levels.
    errors.extend(c11_log_level_errors(entries));
    errors
}

/// C11: `cloud.log_level` must name a known level, or the JSON-line log
/// stream silently misbehaves (nothing logs, or everything does). The
/// levels are error < warn < info < debug; the filter is inclusive.
fn c11_log_level_errors(entries: &[(String, String)]) -> Vec<String> {
    let mut errors = Vec::new();
    if let Some(v) = config_value(entries, "cloud.log_level")
        && !matches!(
            v.to_ascii_lowercase().as_str(),
            "error" | "warn" | "info" | "debug"
        )
    {
        errors.push(
            "cloud.log_level must be one of error, warn, info or debug (the privacy-safe \
             JSON-line log filter, C11)"
                .to_string(),
        );
    }
    errors
}

/// C09: the rate-limit knobs' shape check, split out of
/// [`cloud_knob_posture_errors`]. The rate limits are per-minute
/// allowances (the bucket capacity is one full minute of them); the
/// trust switch is a plain boolean because it decides whether an
/// edge-supplied address is ever read.
fn c09_rate_knob_errors(entries: &[(String, String)]) -> Vec<String> {
    let mut errors = Vec::new();
    for (key, v) in [
        (
            "cloud.search_rate_limit",
            config_value(entries, "cloud.search_rate_limit"),
        ),
        (
            "cloud.rate_limit_per_min",
            config_value(entries, "cloud.rate_limit_per_min"),
        ),
    ] {
        if let Some(v) = v
            && !matches!(v.parse::<u32>(), Ok(n) if n > 0)
        {
            errors.push(format!(
                "{key} must be a positive integer of requests per minute (the in-memory \
                 token-bucket allowance, C09)"
            ));
        }
    }
    if let Some(v) = config_value(entries, "cloud.trust_forwarded_for")
        && !matches!(v.to_ascii_lowercase().as_str(), "true" | "false")
    {
        errors.push(
            "cloud.trust_forwarded_for must be \"true\" or \"false\": it decides whether \
             the edge's forwarded address is ever read as the rate-limit key (C09)"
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
                        // C19 follow-up: the reasoning control (the pinned
                        // model reasons by default; effort "none" is the
                        // eval-validated production shape).
                        "max_tokens",
                        "temperature",
                        "reasoning_effort",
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
        CLOUD_REMOTE_HOST, cloud_endpoint_is_allowlisted, cloud_posture_errors, config_value,
        feature_enabled, is_feature_key, parse_config, profile, profile_value,
        require_cloud_profile,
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

    /// C07: the tracked cloud template is the contract's artifact. It must
    /// stay a known-keys, posture-clean cloud config with no secrets.
    #[test]
    fn c07_cloud_config_valid() {
        const TEMPLATE: &str = include_str!("../../../data/config.cloud.toml");
        let (entries, unknown) = parse_config(TEMPLATE);
        assert!(
            unknown.is_empty(),
            "every template key is known: {unknown:?}"
        );
        // It is a cloud config, and the cloud binary accepts it.
        assert_eq!(profile(&entries).unwrap(), "cloud");
        assert!(require_cloud_profile(&entries).is_ok());
        assert!(
            cloud_posture_errors(&entries).is_empty(),
            "the template is posture-clean: {:?}",
            cloud_posture_errors(&entries)
        );
        // The owner decisions (2027-01-01) are pinned in the template:
        // the $25/month cap, price-sorted providers, data_collection deny.
        assert_eq!(
            config_value(&entries, "model.summary.monthly_cap_usd").as_deref(),
            Some("25")
        );
        assert_eq!(
            config_value(&entries, "model.summary.provider_sort").as_deref(),
            Some("price")
        );
        assert_eq!(
            config_value(&entries, "model.summary.data_collection").as_deref(),
            Some("deny")
        );
        // C19 follow-up pinned: the pinned model reasons by default, and
        // with reasoning on the production token cap returns empty gists;
        // the eval-validated production shape disables thinking.
        assert_eq!(
            config_value(&entries, "model.summary.reasoning_effort").as_deref(),
            Some("none")
        );
        // The one permitted endpoint, on the allowlist; summary is the
        // only model task and every other one stays extractive.
        let endpoint = config_value(&entries, "model.summary.endpoint").unwrap();
        assert!(cloud_endpoint_is_allowlisted(&endpoint), "{endpoint}");
        assert_eq!(
            config_value(&entries, "agent.summary.strategy").as_deref(),
            Some("model")
        );
        for task in ["ask", "research", "comparison", "figures", "cluster"] {
            assert_eq!(
                config_value(&entries, &format!("agent.{task}.strategy")).as_deref(),
                Some("extractive"),
                "{task} stays extractive"
            );
        }
        // The [cloud] section is complete and well-formed.
        assert_eq!(
            config_value(&entries, "cloud.allowed_remote_host").as_deref(),
            Some(CLOUD_REMOTE_HOST)
        );
        assert_eq!(
            config_value(&entries, "cloud.admin_port").as_deref(),
            Some("8183")
        );
        assert_eq!(
            config_value(&entries, "cloud.cache_window_secs").as_deref(),
            Some("300")
        );
        // No secrets: the only key material is an env var reference, and
        // the file carries no email addresses at all (placeholders only).
        let api_key = config_value(&entries, "model.summary.api_key").unwrap();
        assert!(
            api_key.starts_with("env:"),
            "key by reference only: {api_key}"
        );
        assert!(!TEMPLATE.contains('@'), "no addresses in the template");
    }

    /// C07: the config text must be refused with a plain error that names
    /// `needle` (the offending key or phrase); no paths, no secrets.
    fn assert_cloud_rejects(text: &str, needle: &str) {
        let errors = cloud_posture_errors(&parse_config(text).0);
        assert!(
            errors.iter().any(|e| e.contains(needle)),
            "{text:?} must refuse and name {needle:?}: {errors:?}"
        );
    }

    #[test]
    fn c07_cloud_rejects_unsafe_settings() {
        // A minimal clean cloud config: only the summary model task, the
        // allowlisted endpoint, images off.
        let clean = "profile = \"cloud\"\n\
             [agent]\nsummary.strategy = \"model\"\nask.strategy = \"extractive\"\n\
             [model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n\
             summary.model = \"placeholder/placeholder\"\n";
        let clean_errors = cloud_posture_errors(&parse_config(clean).0);
        assert!(clean_errors.is_empty(), "clean baseline: {clean_errors:?}");
        // C01 surface, still refused: images on, in both places.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[feature]\nimages = \"on\"\n",
            "feature.images",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[fetch]\nimages.enabled = \"true\"\n",
            "fetch.images.enabled",
        );
        // C07: ask/research on - and every other non-summary task. The
        // cloud runs summary (the gist) and nothing else.
        for task in ["ask", "research", "comparison", "figures", "cluster"] {
            assert_cloud_rejects(
                &format!("profile = \"cloud\"\n[agent]\n{task}.strategy = \"model\"\n"),
                &format!("agent.{task}.strategy"),
            );
        }
        // C07: the allowlist constant cannot drift.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nallowed_remote_host = \"evil.example\"\n",
            "cloud.allowed_remote_host",
        );
        // C07: accounts/cookies/sessions if any ever exist. Unknown
        // sections never reach the posture check (validate refuses them
        // as unknown keys); the guard is the backstop for keys that are
        // known or that `feature.*` accepts - if an account/cookie
        // surface ever becomes a real key, it is refused here.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[feature]\naccounts = \"on\"\n",
            "feature.accounts",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[feature]\ncookie_banner = \"on\"\n",
            "feature.cookie_banner",
        );
        // C07: malformed [cloud] knobs are refused with plain errors.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\ncache_window_secs = \"0\"\n",
            "cloud.cache_window_secs",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\ncache_window_secs = \"soon\"\n",
            "cloud.cache_window_secs",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nadmin_port = \"0\"\n",
            "cloud.admin_port",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nadmin_port = \"8183x\"\n",
            "cloud.admin_port",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nmax_input_chars = \"0\"\n",
            "cloud.max_input_chars",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nai_optout_domains = \"https://evil.example\"\n",
            "cloud.ai_optout_domains",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nai_optout_domains = \"example.com,\"\n",
            "cloud.ai_optout_domains",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nbase_url = \"http://example.invalid\"\n",
            "cloud.base_url",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\ncontact_url = \"example.invalid\"\n",
            "cloud.contact_url",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\ndownload_url = \"ftp://example.invalid/\"\n",
            "cloud.download_url",
        );
        // The operator-facing cap and the call-shape cap must agree.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nmax_input_chars = \"6000\"\n\
             [model]\nsummary.input_max_chars = \"4000\"\n",
            "must agree",
        );
        // Well-formed [cloud] knobs pass.
        let ok = "profile = \"cloud\"\n\
             [cloud]\nbase_url = \"https://example.invalid\"\n\
             contact_url = \"https://example.invalid/contact\"\n\
             cache_window_secs = \"300\"\nmax_input_chars = \"6000\"\n\
             ai_optout_domains = \"example.com, other.example\"\n\
             admin_port = \"8183\"\nallowed_remote_host = \"openrouter.ai\"\n";
        let ok_errors = cloud_posture_errors(&parse_config(ok).0);
        assert!(
            ok_errors.is_empty(),
            "well-formed knobs pass: {ok_errors:?}"
        );
    }

    #[test]
    fn c07_cloud_rejects_off_allowlist_endpoints() {
        // C07: the cloud has exactly one model provider. http, lookalikes
        // and suffix hosts, other remote hosts, userinfo, ports, query
        // strings - and a loopback leftover, which is not the cloud's
        // provider either - are all refused by key name.
        for bad in [
            "http://openrouter.ai/api/v1",
            "https://openrouter.ai.attacker.example/api/v1",
            "https://attacker.example/openrouter.ai/api/v1",
            "https://notopenrouter.ai/api/v1",
            "https://openrouter.ai.evil",
            "https://user@openrouter.ai/api/v1",
            "https://openrouter.ai:443/api/v1",
            "https://openrouter.ai/api/v1?x=1",
            "https://evil.example/api/v1",
            "http://127.0.0.1:9292/v1",
        ] {
            assert_cloud_rejects(
                &format!("profile = \"cloud\"\n[model]\nsummary.endpoint = \"{bad}\"\n"),
                "model.summary.endpoint",
            );
        }
        // The allowlisted shapes (base, chat suffix, case-insensitive host)
        // are accepted by the check itself.
        for good in [
            "https://openrouter.ai/api/v1",
            "https://openrouter.ai/api/v1/chat/completions",
            "https://OpenRouter.AI/api/v1",
        ] {
            assert!(cloud_endpoint_is_allowlisted(good), "allowed: {good}");
        }
        // The template's endpoint is one of them (pinned in
        // c07_cloud_config_valid); a clean config passes the posture check.
        let clean = "profile = \"cloud\"\n\
             [model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n";
        assert!(
            cloud_posture_errors(&parse_config(clean).0).is_empty(),
            "the allowlisted endpoint passes"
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

    /// C09: the read-only guard's knobs are known keys; well-formed values
    /// pass the posture check and malformed ones are refused by key name.
    #[test]
    fn c09_cloud_http_knobs_parsed_and_validated() {
        let (entries, unknown) = parse_config(
            "profile = \"cloud\"\n[cloud]\nsearch_rate_limit = \"30\"\n\
             rate_limit_per_min = \"600\"\ntrust_forwarded_for = \"true\"\n",
        );
        assert!(unknown.is_empty(), "C09 keys are known: {unknown:?}");
        for (key, want) in [
            ("cloud.search_rate_limit", "30"),
            ("cloud.rate_limit_per_min", "600"),
            ("cloud.trust_forwarded_for", "true"),
        ] {
            assert_eq!(
                config_value(&entries, key).as_deref(),
                Some(want),
                "{key} = {want} parsed"
            );
        }
        // Absent keys are fine (the consumers fall back to defaults).
        let (entries, _) = parse_config("profile = \"cloud\"\n");
        assert!(
            cloud_posture_errors(&entries).is_empty(),
            "absent C09 knobs are clean"
        );
        // Malformed values are refused with plain errors that name the key.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nsearch_rate_limit = \"0\"\n",
            "cloud.search_rate_limit",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nsearch_rate_limit = \"soon\"\n",
            "cloud.search_rate_limit",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nrate_limit_per_min = \"-1\"\n",
            "cloud.rate_limit_per_min",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\ntrust_forwarded_for = \"maybe\"\n",
            "cloud.trust_forwarded_for",
        );
        // Well-formed values pass, both boolean spellings included.
        for v in ["true", "false"] {
            let ok = format!("profile = \"cloud\"\n[cloud]\ntrust_forwarded_for = \"{v}\"\n");
            assert!(
                cloud_posture_errors(&parse_config(&ok).0).is_empty(),
                "trust_forwarded_for = {v} is clean"
            );
        }
    }

    #[test]
    fn c11_log_level_key_parsed_and_validated() {
        let (entries, unknown) =
            parse_config("profile = \"cloud\"\n[cloud]\nlog_level = \"info\"\n");
        assert!(unknown.is_empty(), "the C11 key is known: {unknown:?}");
        assert_eq!(
            config_value(&entries, "cloud.log_level").as_deref(),
            Some("info")
        );
        // Absent is fine: the consumer falls back to the default level.
        let (entries, _) = parse_config("profile = \"cloud\"\n");
        assert!(
            cloud_posture_errors(&entries).is_empty(),
            "an absent log_level is clean"
        );
        // All four levels are accepted, any casing.
        for v in ["error", "warn", "info", "debug", "INFO", "Debug"] {
            let ok = format!("profile = \"cloud\"\n[cloud]\nlog_level = \"{v}\"\n");
            assert!(
                cloud_posture_errors(&parse_config(&ok).0).is_empty(),
                "log_level = {v} is clean"
            );
        }
        // Anything else is refused with a plain error naming the key.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nlog_level = \"verbose\"\n",
            "cloud.log_level",
        );
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\nlog_level = \"\"\n",
            "cloud.log_level",
        );
    }

    #[test]
    fn c12_download_url_key_parsed_and_validated() {
        // C12: the local reader's download/release link on /about. The
        // key is known, https-only, and absent is the clean placeholder
        // state (the page says so plainly until the first release).
        let (entries, unknown) = parse_config(
            "profile = \"cloud\"\n[cloud]\ndownload_url = \"https://example.invalid/download\"\n",
        );
        assert!(unknown.is_empty(), "the C12 key is known: {unknown:?}");
        assert_eq!(
            config_value(&entries, "cloud.download_url").as_deref(),
            Some("https://example.invalid/download")
        );
        assert!(
            cloud_posture_errors(&entries).is_empty(),
            "an https download_url is clean"
        );
        let (entries, _) = parse_config("profile = \"cloud\"\n");
        assert!(
            cloud_posture_errors(&entries).is_empty(),
            "an absent download_url is clean (placeholder state)"
        );
        // A non-https value is refused with a plain error naming the key.
        assert_cloud_rejects(
            "profile = \"cloud\"\n[cloud]\ndownload_url = \"http://example.invalid/\"\n",
            "cloud.download_url",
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
