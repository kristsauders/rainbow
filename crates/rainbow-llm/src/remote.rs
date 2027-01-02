//! C04: the cloud-only remote provider adapter (OpenRouter-compatible
//! HTTPS). This module exists only under the `cloud` feature: the local
//! `rainbow` binary never compiles the remote path, so a local profile
//! keeps loopback-only providers by construction, and [`crate::is_local_endpoint`]
//! is untouched.
//!
//! Security contract (cloud-plan.md §4/§6, docs/build/cloud-work.md C04):
//!
//! - The only permitted remote endpoint is exactly
//!   `https://openrouter.ai/api/v1` (optionally with a `/chat/completions`
//!   suffix): https only, exact host, no userinfo, no port, no whitespace,
//!   control or percent characters, no query or fragment, no lookalike or
//!   suffix hosts. Anything else is refused before any network work.
//! - The API key comes from the `OPENROUTER_API_KEY` environment variable
//!   or a config reference (`env:VAR`, or the path to a mode-600 secret
//!   file whose contents are the key). A raw key is never taken from
//!   config. The key reaches curl only through its stdin config
//!   (`-K -`), never through argv (argv is visible in `ps`), error strings
//!   or logs.
//! - Requests are https-only (`--proto =https`, `--proto-redir =https`),
//!   TLS verification stays on (curl's default; `--insecure` is never
//!   passed), connect and max times are bounded, the response is read
//!   with a hard size cap, and the JSON parse is bounded by that cap.
//! - Errors carry a stable reason code and never the key, the request
//!   body or the response body; callers fall back to the extractive gist
//!   on any error (cloud-plan.md §6).
//! - Tests inject a mock transport ([`remote_chat_completion`]'s `transport`
//!   parameter); unit tests never call the internet.
//!
//! The request shape follows cloud-plan.md §6 (owner decisions recorded
//! there 2027-01-01: the flash-class model pinned by config slug,
//! price-sorted providers with `data_collection: "deny"` and fallbacks
//! allowed). The live API shape and pricing could not be re-verified from
//! an implementation session (no network calls allowed here); C19 verifies
//! them with the owner's token and records the date.
//!
//! C05 adds the efficiency layer on top of the same transport: the call
//! shape (`max_tokens`, temperature, provider preferences, input cap,
//! retry/backoff policy) is config-driven ([`gist_call_settings`]), the
//! call runs through a bounded retry loop ([`remote_gist_call`] - at most
//! one extra attempt by default, retrying transport failures, 429, 5xx and
//! invalid output, never the key/endpoint/model errors), and the reply's
//! usage feeds the spend accounting and the budget-exhaustion telemetry
//! (cloud-plan.md §9). The `:batch` route is deliberately NOT used: the
//! current `OpenRouter` batch API shape could not be verified from an
//! implementation session (docs offline here), and an unverified cheaper
//! route is not worth the risk; the standard price-sorted route stays.
//! C19 re-checks the docs with the owner's token before any batch work.

use serde_json::{Value, json};
use std::fmt;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

/// C04: the only remote API base the cloud build may call.
pub const OPENROUTER_API_BASE: &str = "https://openrouter.ai/api/v1";
/// C04: the chat/completions URL the allowlisted base resolves to.
pub const OPENROUTER_CHAT_COMPLETIONS: &str = "https://openrouter.ai/api/v1/chat/completions";

/// C04: bounded curl timings and response cap (cloud-plan.md §4: model
/// response parsing is bounded - max bytes, max tokens, timeout).
pub const CONNECT_TIMEOUT_SECS: u32 = 10;
pub const MAX_TIME_SECS: u32 = 60;
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024;

/// C04/C05: gist call shape defaults. C05 makes these config-driven
/// (`model.<task>.*`, see [`gist_call_settings`]); the plan starts them at
/// 0.2 and a tight gist budget (cloud-plan.md §6), and the constants stay
/// as the defaults and the single-attempt wrapper's shape.
pub const GIST_TEMPERATURE: f64 = 0.2;
pub const GIST_MAX_TOKENS: u32 = 2048;
/// C05: owner-confirmed monthly `OpenRouter` cap (cloud-plan.md §11,
/// 2027-01-01). Config overrides it per task (`monthly_cap_usd`).
pub const DEFAULT_MONTHLY_CAP_USD: f64 = 25.0;
/// C05: budget-exhaustion visibility fires `budget_near_limit` at 80% of
/// the cap (cloud-plan.md §9, owner requirement).
pub const NEAR_LIMIT_FRACTION: f64 = 0.8;

/// C05: one config-driven gist call shape, read from `model.<task>.*`.
/// Every field has a safe default and a clamp, so a malformed config can
/// never widen the spend or the request (cloud-plan.md §6: bounded parse,
/// bounded retries, tight `max_tokens`).
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteCallSettings {
    /// The task's configured endpoint (re-validated by the adapter).
    pub endpoint: String,
    /// The pinned model slug (never auto-resolved in production).
    pub model: String,
    /// Output cap for the gist reply.
    pub max_tokens: u32,
    /// Sampling temperature.
    pub temperature: f64,
    /// C19 follow-up (required before C20): the reasoning control. The
    /// pinned model reasons by default, and with reasoning on the
    /// production token cap returns empty content (measured, C19). When
    /// set, the adapter sends `reasoning: {effort: <v>}`; the value is
    /// restricted to the closed set below and anything else reads as
    /// unset. Unset sends no reasoning key, so models that do not take
    /// one are untouched.
    pub reasoning_effort: Option<String>,
    /// Provider routing sort (owner decision: price).
    pub provider_sort: String,
    /// Provider data-collection posture (owner decision: deny).
    pub data_collection: String,
    /// Whether providers may fall back to each other.
    pub allow_fallbacks: bool,
    /// Total attempts including the first (1 = no retry).
    pub max_attempts: u32,
    /// Base backoff between attempts in ms; doubles per attempt, capped
    /// at 60 s.
    pub retry_backoff_ms: u64,
    /// Cleaned input char cap for one gist call (cloud-plan.md §6 token
    /// economy: start ~6k chars).
    pub input_max_chars: usize,
    /// Monthly spend cap in USD for telemetry (owner-confirmed $25).
    pub monthly_cap_usd: f64,
    /// Optional unit prices (USD per 1k tokens) used to estimate spend
    /// when a provider reports no cost. Both must be present to estimate.
    pub estimate_prompt_usd_per_1k: Option<f64>,
    pub estimate_completion_usd_per_1k: Option<f64>,
}

/// C05: read one `model.<task>.<field>` value from flat config entries.
fn cfg_field<'a>(entries: &'a [(String, String)], task: &str, field: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|(k, _)| k == &format!("model.{task}.{field}"))
        .map(|(_, v)| v.as_str())
}

/// C05: clamp a parsed number into `[lo, hi]`; absent or unparseable
/// values fall back to `default`. A malformed config can shrink or grow a
/// bound, but never remove it.
fn clamped<T: PartialOrd>(
    raw: Option<&str>,
    parse: impl Fn(&str) -> Option<T>,
    default: T,
    lo: T,
    hi: T,
) -> T {
    raw.and_then(parse).map_or(default, |v| {
        if v < lo {
            lo
        } else if v > hi {
            hi
        } else {
            v
        }
    })
}

/// C05: parse a bool the way every other flag in the repo parses ("true",
/// "1", "on", case-insensitive); absent defaults to `true` here (fallbacks
/// allowed is the owner's routing decision), an explicit false disables.
fn parsed_bool(raw: Option<&str>, default: bool) -> bool {
    match raw.map(str::trim) {
        None | Some("") => default,
        Some(v) => !matches!(
            v.to_ascii_lowercase().as_str(),
            "false" | "0" | "off" | "no"
        ),
    }
}

/// C05: parse a non-negative price in USD; anything odd reads as absent.
fn parsed_price(raw: Option<&str>) -> Option<f64> {
    raw.and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// C05: the gist call shape for a task. Endpoint and model come from the
/// task's configured provider (the adapter re-validates both); everything
/// else from `model.<task>.*` with the defaults and clamps documented on
/// [`RemoteCallSettings`].
pub fn gist_call_settings(entries: &[(String, String)], task: &str) -> RemoteCallSettings {
    let provider = crate::providers_from_config(entries)
        .into_iter()
        .find(|pr| pr.task == task);
    let retries = clamped(
        cfg_field(entries, task, "retries"),
        |v| v.parse::<u32>().ok(),
        1,
        0,
        5,
    );
    RemoteCallSettings {
        endpoint: provider
            .as_ref()
            .map_or("", |pr| pr.endpoint.as_str())
            .to_string(),
        model: provider
            .as_ref()
            .map_or("", |pr| pr.model.as_str())
            .to_string(),
        max_tokens: clamped(
            cfg_field(entries, task, "max_tokens"),
            |v| v.parse::<u32>().ok(),
            GIST_MAX_TOKENS,
            64,
            8192,
        ),
        temperature: clamped(
            cfg_field(entries, task, "temperature"),
            |v| v.parse::<f64>().ok().filter(|f| f.is_finite()),
            GIST_TEMPERATURE,
            0.0,
            2.0,
        ),
        // C19: closed set of OpenRouter reasoning efforts, lowercased;
        // anything else (including absent) sends no reasoning key.
        reasoning_effort: cfg_field(entries, task, "reasoning_effort")
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .filter(|v| matches!(v.as_str(), "none" | "low" | "medium" | "high" | "max")),
        provider_sort: cfg_field(entries, task, "provider_sort")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("price")
            .to_string(),
        data_collection: cfg_field(entries, task, "data_collection")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("deny")
            .to_string(),
        allow_fallbacks: parsed_bool(cfg_field(entries, task, "allow_fallbacks"), true),
        max_attempts: retries.saturating_add(1),
        retry_backoff_ms: clamped(
            cfg_field(entries, task, "retry_backoff_secs"),
            |v| v.parse::<u64>().ok(),
            2,
            0,
            60,
        )
        .saturating_mul(1000),
        input_max_chars: clamped(
            cfg_field(entries, task, "input_max_chars"),
            |v| v.parse::<usize>().ok(),
            6000,
            500,
            20_000,
        ),
        monthly_cap_usd: cfg_field(entries, task, "monthly_cap_usd")
            .and_then(|v| v.parse::<f64>().ok())
            // A cap of zero or less is a typo, not a policy: the
            // owner-confirmed default stands. 0.01..1000 bounds a wild
            // value without removing the cap.
            .filter(|v| v.is_finite() && (0.01..=1000.0).contains(v))
            .unwrap_or(DEFAULT_MONTHLY_CAP_USD),
        estimate_prompt_usd_per_1k: parsed_price(cfg_field(
            entries,
            task,
            "estimate_prompt_usd_per_1k",
        )),
        estimate_completion_usd_per_1k: parsed_price(cfg_field(
            entries,
            task,
            "estimate_completion_usd_per_1k",
        )),
    }
}

/// C05: whether a failure is worth another attempt after the backoff:
/// transport failures (timeouts, DNS, I/O), 429 rate limits, 5xx provider
/// errors and invalid output (one repair retry, cloud-plan.md §6). Key,
/// endpoint, model, secret-file and oversized-response errors are
/// configuration or posture failures: retrying them changes nothing.
fn is_retryable(err: RemoteError) -> bool {
    match err {
        RemoteError::Transport | RemoteError::BadReply | RemoteError::EmptyReply => true,
        RemoteError::HttpStatus(status) => status == 429 || (500..=599).contains(&status),
        _ => false,
    }
}

/// C05: one attempt's outcome: the reply, or a reason-coded error. The
/// body cap, the status check and the bounded parse all live here so the
/// retry loop can decide on the error alone.
fn remote_attempt(
    url: &str,
    body: &[u8],
    auth_header: &str,
    transport: &impl Fn(&RemoteRequest<'_>) -> Result<RemoteResponse, RemoteError>,
) -> Result<RemoteReply, RemoteError> {
    let req = RemoteRequest {
        url,
        body: body.to_vec(),
        auth_header: auth_header.to_string(),
    };
    let res = transport(&req)?;
    if res.body.len() > MAX_RESPONSE_BYTES {
        return Err(RemoteError::ResponseTooLarge);
    }
    if !(200..300).contains(&res.status) {
        // The status code is not a secret; the error body is discarded
        // unread (never logged, never parsed into an error string).
        return Err(RemoteError::HttpStatus(res.status));
    }
    // Bounded parse: the body is capped above, so from_slice cannot be
    // fed an unbounded document.
    let v: Value = serde_json::from_slice(&res.body).map_err(|_| RemoteError::BadReply)?;
    let text = v
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str);
    let text = match text {
        Some(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => return Err(RemoteError::EmptyReply),
    };
    Ok(RemoteReply {
        text,
        usage: parse_usage(&v),
    })
}

/// C05: the bounded gist call. The endpoint, model and key are validated
/// once before the loop (a configuration failure never retries and never
/// reaches the transport); then the request runs at most `max_attempts`
/// times, sleeping the doubling backoff between attempts. Retryable
/// failures (transport, 429, 5xx, invalid output) get the remaining
/// attempts; everything else returns immediately. The final error is
/// reason-coded and never carries the key or a body, so the caller falls
/// back to the extractive gist (cloud-plan.md §6).
///
/// # Errors
///
/// Reason-coded [`RemoteError`] only; never the key, the prompt or the
/// response body.
pub fn remote_gist_call(
    settings: &RemoteCallSettings,
    system: &str,
    user: &str,
    api_key_config: Option<&str>,
    transport: impl Fn(&RemoteRequest<'_>) -> Result<RemoteResponse, RemoteError>,
) -> Result<RemoteReply, RemoteError> {
    if !is_openrouter_endpoint(&settings.endpoint) {
        return Err(RemoteError::UnsupportedEndpoint);
    }
    if settings.model.trim().is_empty() {
        return Err(RemoteError::MissingModel);
    }
    let key = resolve_api_key(api_key_config)?;
    let url = chat_completions_url(&settings.endpoint);
    // cloud-plan.md §6: price-sorted routing that denies data collection,
    // fallbacks allowed (owner decision 2027-01-01), with the C05 config
    // shape. C19 verifies the live API shape and records the date.
    let mut payload = json!({
        "model": settings.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "temperature": settings.temperature,
        "max_tokens": settings.max_tokens,
        "provider": {
            "sort": settings.provider_sort,
            "data_collection": settings.data_collection,
            "allow_fallbacks": settings.allow_fallbacks
        }
    });
    // C19 follow-up (owner decision 2027-01-01): the pinned model reasons
    // by default, and with reasoning on the production cap returns empty
    // content; the eval-validated shape sends effort "none". Only the
    // closed set reaches the wire (parsed in gist_call_settings).
    if let Some(effort) = settings.reasoning_effort.as_deref() {
        payload["reasoning"] = json!({"effort": effort});
    }
    let body = payload.to_string().into_bytes();
    let auth_header = format!("Authorization: Bearer {key}");
    let attempts = settings.max_attempts.max(1);
    for attempt in 0..attempts {
        if attempt > 0 {
            // Backoff doubles per retry and caps at 60 s; the sleep happens
            // only before a retry, never after the final failure.
            let shift = (attempt - 1).min(16);
            let backoff = settings
                .retry_backoff_ms
                .saturating_mul(1u64 << shift)
                .min(60_000);
            std::thread::sleep(std::time::Duration::from_millis(backoff));
        }
        match remote_attempt(&url, &body, &auth_header, &transport) {
            Ok(reply) => return Ok(reply),
            Err(e) => {
                if is_retryable(e) && attempt + 1 < attempts {
                    continue;
                }
                return Err(e);
            }
        }
    }
    // Unreachable: every path above returns from attempt 0..attempts.
    Err(RemoteError::Transport)
}

/// C04: the only permitted remote endpoints, exactly. Accepts the API base
/// `https://openrouter.ai/api/v1` or the base with a `/chat/completions`
/// suffix; https only, no userinfo, no port, no query/fragment, no
/// whitespace/control/percent/backslash characters, no lookalike or
/// suffix hosts. The host comparison is case-insensitive (DNS is); the
/// path is exact.
///
/// C07: the check itself is canonical in `rainbow-config` (shared with the
/// cloud posture check, so config validation and this transport can never
/// disagree); this is the adapter's entry point to it.
pub fn is_openrouter_endpoint(ep: &str) -> bool {
    rainbow_config::cloud_endpoint_is_allowlisted(ep)
}

/// C04: true when the config selects the cloud profile (the key must be
/// exactly "cloud"; an absent or invalid profile never selects remote).
fn cloud_profile_selected(entries: &[(String, String)]) -> bool {
    entries.iter().any(|(k, v)| k == "profile" && v == "cloud")
}

/// C04: true when `task` is model-strategised AND the config's endpoint is
/// the allowlisted remote base AND the profile is cloud. This is the only
/// way a remote provider is selected; `is_local_endpoint` and the local
/// provider path are untouched.
pub fn remote_provider_selected(entries: &[(String, String)], task: &str) -> bool {
    crate::strategy_for(entries, task) == "model"
        && cloud_profile_selected(entries)
        && crate::providers_from_config(entries)
            .iter()
            .any(|pr| pr.task == task && is_openrouter_endpoint(&pr.endpoint))
}

/// C04: token/cost usage from the provider reply's `usage` object, parsed
/// for C05's budget accounting (the $25/month cap is C05's job; this is
/// the raw material it needs). Tokens are 0 when the reply omits them;
/// cost is `None` unless the provider reports it (USD). Bounded: only the
/// `usage` object is read.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModelUsage {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub cost: Option<f64>,
}

/// C04: parse `usage` from a chat-completions reply. Numbers must be
/// non-negative integers; a string cost (some providers quote it) is
/// accepted. Anything absent or malformed reads as 0/None, never a panic.
pub fn parse_usage(v: &Value) -> ModelUsage {
    let usage = v.get("usage").filter(|u| u.is_object());
    let pick = |field: &str| {
        usage
            .and_then(|u| u.get(field))
            .and_then(Value::as_i64)
            .filter(|n| *n >= 0)
            .unwrap_or(0)
    };
    let cost = usage.and_then(|u| u.get("cost")).and_then(|c| {
        c.as_f64()
            .or_else(|| c.as_str().and_then(|s| s.parse().ok()))
    });
    ModelUsage {
        prompt_tokens: pick("prompt_tokens"),
        completion_tokens: pick("completion_tokens"),
        total_tokens: pick("total_tokens"),
        cost,
    }
}

/// C04: every failure the adapter can hit. Carries a stable reason code
/// ([`RemoteError::reason`]) for logs and metrics; the display never
/// includes the key, the request body or the response body (cloud-plan.md
/// §4: errors and logs are redacted by construction).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteError {
    /// The endpoint is not one of the exact allowlisted remote bases.
    UnsupportedEndpoint,
    /// The config pins no model slug (no auto-selection in production).
    MissingModel,
    /// No key configured and the environment has none.
    MissingKey,
    /// The config reference is neither `env:VAR` nor a file path.
    InvalidKeyReference,
    /// A key was found but is empty after trimming.
    EmptyKey,
    /// A key carries characters that could inject curl config lines.
    InvalidKey,
    /// The secret file is missing, not a regular file, or unreadable.
    SecretFileUnreadable,
    /// The secret file's mode is not 600; refused without reading it.
    SecretFileInsecure,
    /// curl could not complete the request (DNS, timeout, TLS, I/O).
    Transport,
    /// The provider answered with a non-2xx status.
    HttpStatus(u16),
    /// The response exceeded [`MAX_RESPONSE_BYTES`].
    ResponseTooLarge,
    /// The response was not parseable chat-completions JSON.
    BadReply,
    /// The reply parsed but carried no usable text.
    EmptyReply,
}

impl RemoteError {
    /// Stable reason code for logs/metrics (cloud-plan.md §9: failures by
    /// reason code). Never contains a secret or a body.
    pub fn reason(&self) -> &'static str {
        match self {
            RemoteError::UnsupportedEndpoint => "remote_endpoint_not_allowlisted",
            RemoteError::MissingModel => "missing_model",
            RemoteError::MissingKey => "missing_api_key",
            RemoteError::InvalidKeyReference => "invalid_api_key_reference",
            RemoteError::EmptyKey => "empty_api_key",
            RemoteError::InvalidKey => "invalid_api_key",
            RemoteError::SecretFileUnreadable => "secret_file_unreadable",
            RemoteError::SecretFileInsecure => "secret_file_insecure",
            RemoteError::Transport => "provider_transport_error",
            RemoteError::HttpStatus(_) => "provider_http_error",
            RemoteError::ResponseTooLarge => "provider_response_too_large",
            RemoteError::BadReply => "provider_bad_reply",
            RemoteError::EmptyReply => "provider_empty_reply",
        }
    }
}

impl fmt::Display for RemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Reason codes only, plus the HTTP status number (not a secret).
        // Never the key, never a request or response body.
        match self {
            RemoteError::HttpStatus(status) => write!(f, "provider returned HTTP {status}"),
            other => write!(f, "{}", other.reason()),
        }
    }
}

/// C04: one outbound call as the adapter sees it. `auth_header` carries
/// the Bearer header; transports must keep it out of argv, logs and
/// errors (the production transport puts it in curl's stdin config only).
#[derive(Debug)]
pub struct RemoteRequest<'a> {
    pub url: &'a str,
    pub body: Vec<u8>,
    /// `Authorization: Bearer <key>`; the key shape is validated so this
    /// can never break out of a curl config line.
    pub auth_header: String,
}

/// C04: raw transport result: HTTP status plus body bytes. The production
/// transport enforces the size cap while reading; mock transports are
/// trusted (the adapter re-checks the cap regardless).
#[derive(Debug)]
pub struct RemoteResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// C04: the adapter's reply: usable text plus parsed usage.
#[derive(Debug)]
pub struct RemoteReply {
    pub text: String,
    pub usage: ModelUsage,
}

/// C04: resolve the API key. Config never holds a raw key: the
/// `model.<task>.api_key` value is either `env:VAR` (read env var VAR) or
/// the path to a mode-600 secret file whose contents are the key. With no
/// (or an empty) reference, the default is the `OPENROUTER_API_KEY`
/// environment variable. A reference that is neither form is refused, so
/// a raw key pasted into config can never become the key.
///
/// # Errors
///
/// Reason-coded [`RemoteError`] only; never the key or file contents.
pub fn resolve_api_key(configured: Option<&str>) -> Result<String, RemoteError> {
    if let Some(cfg) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(var) = cfg.strip_prefix("env:") {
            let var = var.trim();
            if !is_env_var_name(var) {
                return Err(RemoteError::InvalidKeyReference);
            }
            return match std::env::var(var) {
                Ok(v) => checked_key(&v),
                Err(_) => Err(RemoteError::MissingKey),
            };
        }
        if cfg.contains('/') {
            return secret_file_key(cfg);
        }
        // Not a reference: refuse rather than treat a raw key as the key.
        return Err(RemoteError::InvalidKeyReference);
    }
    match std::env::var("OPENROUTER_API_KEY") {
        Ok(v) => checked_key(&v),
        Err(_) => Err(RemoteError::MissingKey),
    }
}

/// C04: a POSIX-style environment variable name: non-empty, ASCII
/// alphanumeric and underscores only.
fn is_env_var_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// C04: normalise a raw key. Must be non-empty after trimming and made of
/// printable non-space ASCII without quotes or backslashes: a key carrying
/// those could break out of its curl stdin config line (header injection).
/// Real API keys are alphanumeric tokens, so this costs nothing and closes
/// the injection path.
fn checked_key(raw: &str) -> Result<String, RemoteError> {
    let key = raw.trim();
    if key.is_empty() {
        return Err(RemoteError::EmptyKey);
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_graphic() && c != '"' && c != '\\')
    {
        return Err(RemoteError::InvalidKey);
    }
    Ok(key.to_string())
}

/// C04: read the key from a secret file. The file must be a regular file
/// with mode exactly 600 (owner read/write only); a wider mode is refused
/// without reading, so the key never enters memory from a world-readable
/// file. The contents (trimmed) are the key.
fn secret_file_key(path: &str) -> Result<String, RemoteError> {
    let meta = std::fs::metadata(path).map_err(|_| RemoteError::SecretFileUnreadable)?;
    if !meta.is_file() {
        return Err(RemoteError::SecretFileUnreadable);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o777 != 0o600 {
            return Err(RemoteError::SecretFileInsecure);
        }
    }
    let text = std::fs::read_to_string(path).map_err(|_| RemoteError::SecretFileUnreadable)?;
    checked_key(&text)
}

/// C04: the exact curl invocation for a request: argv (no secret in it)
/// plus the stdin config bytes that carry the auth header. Pure, so tests
/// can prove the key never reaches argv and only ever reaches the config.
///
/// Notes: the JSON body rides `-d` (it is public article content, not a
/// secret, and matches the local adapter's shape); `--proto =https` and
/// `--proto-redir =https` pin the protocol; TLS verification stays on
/// (curl's default - `--insecure` is never passed); no `-L`, so redirects
/// are never followed; `-w '%{http_code}'` appends the status as exactly
/// three digits after the body, which makes the split unambiguous.
pub fn curl_invocation(req: &RemoteRequest<'_>) -> (Vec<String>, String) {
    let argv = vec![
        "curl".to_string(),
        "-sS".to_string(),
        // C20 (2027-01-02, live finding on the first deploy): curl reads
        // the stdin config (the auth header) only with `-K -`; without it
        // the header stayed unread and every live call went out
        // unauthenticated (OpenRouter 401).
        "-K".to_string(),
        "-".to_string(),
        "--proto".to_string(),
        "=https".to_string(),
        "--proto-redir".to_string(),
        "=https".to_string(),
        "--connect-timeout".to_string(),
        CONNECT_TIMEOUT_SECS.to_string(),
        "--max-time".to_string(),
        MAX_TIME_SECS.to_string(),
        "--max-filesize".to_string(),
        (MAX_RESPONSE_BYTES as u64).to_string(),
        "-H".to_string(),
        "Content-Type: application/json".to_string(),
        "-w".to_string(),
        "%{http_code}".to_string(),
        "-d".to_string(),
        String::from_utf8_lossy(&req.body).into_owned(),
        req.url.to_string(),
    ];
    // The auth header lives only here (curl stdin config, fed via `-K -`
    // at spawn time); the key shape excludes quotes and control chars, so
    // this line can never be broken out of.
    let config = format!("header = \"{}\"\n", req.auth_header);
    (argv, config)
}

/// C20: write the stdin config and CLOSE the pipe. `take()` moves the
/// handle into this function so it drops on return (EOF); the earlier
/// `as_mut()` left the pipe open and curl (`-K -`) waited on stdin
/// forever instead of sending the request.
fn feed_stdin_config(child: &mut std::process::Child, config: &str) -> Result<(), RemoteError> {
    let mut stdin = child.stdin.take().ok_or(RemoteError::Transport)?;
    stdin
        .write_all(config.as_bytes())
        .map_err(|_| RemoteError::Transport)
}

/// C04: the production transport. Runs curl with the auth header only in
/// its stdin config, reads the response with a hard cap (body + the
/// 3-digit status), and reports every failure as a reason code without
/// the key or any body text. curl's stderr is discarded (never logged).
pub fn curl_transport(req: &RemoteRequest<'_>) -> Result<RemoteResponse, RemoteError> {
    let (argv, config) = curl_invocation(req);
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|_| RemoteError::Transport)?;
    feed_stdin_config(&mut child, &config)?;
    let mut stdout = child.stdout.take().ok_or(RemoteError::Transport)?;
    // Body cap + the 3-digit status tail. A read that stops exactly at
    // the limit is probed for one more byte to tell "fits" from
    // "oversized"; an oversized body kills the child instead of being
    // buffered.
    let cap = MAX_RESPONSE_BYTES as u64 + 3;
    let mut buf = Vec::new();
    {
        let mut limited = (&mut stdout).take(cap);
        if limited.read_to_end(&mut buf).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RemoteError::Transport);
        }
    }
    let oversized = if buf.len() as u64 == cap {
        let mut probe = [0u8; 1];
        match stdout.read(&mut probe) {
            Ok(0) => false,
            Ok(_) => true,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RemoteError::Transport);
            }
        }
    } else {
        false
    };
    drop(stdout);
    if oversized {
        let _ = child.kill();
        let _ = child.wait();
        return Err(RemoteError::ResponseTooLarge);
    }
    let status = child.wait().map_err(|_| RemoteError::Transport)?;
    if !status.success() {
        return Err(RemoteError::Transport);
    }
    // The last three bytes are the `-w '%{http_code}'` status.
    if buf.len() < 3 {
        return Err(RemoteError::Transport);
    }
    let (body, code) = buf.split_at(buf.len() - 3);
    let status_code: u16 = std::str::from_utf8(code)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(RemoteError::Transport)?;
    Ok(RemoteResponse {
        status: status_code,
        body: body.to_vec(),
    })
}

/// C04: chat completion against the allowlisted remote provider, with the
/// default call shape (single attempt, the plan's 0.2/2048 defaults).
/// C05 keeps this entry point as the one-shot shape and moves the
/// config-driven, retrying call to [`remote_gist_call`]; the validation,
/// key resolution and reason-coded errors are identical.
///
/// # Errors
///
/// Reason-coded [`RemoteError`] only; never the key, the prompt or the
/// response body.
pub fn remote_chat_completion(
    endpoint: &str,
    model: &str,
    system: &str,
    user: &str,
    api_key_config: Option<&str>,
    transport: impl Fn(&RemoteRequest<'_>) -> Result<RemoteResponse, RemoteError>,
) -> Result<RemoteReply, RemoteError> {
    let settings = RemoteCallSettings {
        endpoint: endpoint.to_string(),
        model: model.to_string(),
        max_tokens: GIST_MAX_TOKENS,
        temperature: GIST_TEMPERATURE,
        reasoning_effort: None,
        provider_sort: "price".to_string(),
        data_collection: "deny".to_string(),
        allow_fallbacks: true,
        max_attempts: 1,
        retry_backoff_ms: 0,
        input_max_chars: 6000,
        monthly_cap_usd: DEFAULT_MONTHLY_CAP_USD,
        estimate_prompt_usd_per_1k: None,
        estimate_completion_usd_per_1k: None,
    };
    remote_gist_call(&settings, system, user, api_key_config, transport)
}

/// C04: the chat/completions URL for an allowlisted endpoint (the base, or
/// the base plus the suffix, used as-is).
fn chat_completions_url(endpoint: &str) -> String {
    if endpoint.ends_with("/chat/completions") {
        endpoint.to_string()
    } else {
        format!("{}/chat/completions", endpoint.trim_end_matches('/'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A temp secret file with an exact mode, removed on drop. The
    /// contents are always synthetic test material, never a real key.
    struct TempSecret(std::path::PathBuf);

    impl TempSecret {
        fn new(name: &str, contents: &str, mode: u32) -> Self {
            let path = std::env::temp_dir().join(format!(
                "rainbow-c04-{name}-{}-{}.secret",
                std::process::id(),
                now_nanos()
            ));
            std::fs::write(&path, contents).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempSecret {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn now_nanos() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    }

    /// Synthetic key material for the tests (never a real key shape).
    const FAKE_KEY: &str = "c04-fake-key-for-tests";

    /// What the mock transport keeps from a request (owned copies, so the
    /// borrow inside `remote_chat_completion` ends with the call).
    #[derive(Clone)]
    struct Captured {
        url: String,
        body: Vec<u8>,
        auth_header: String,
    }

    fn entries_from(text: &str) -> Vec<(String, String)> {
        // Minimal stand-in for rainbow-config parsing (this crate has no
        // config dependency): `key = value` lines, `[section]` prefixes.
        let mut entries = Vec::new();
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.to_string();
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = if section.is_empty() {
                    k.trim().to_string()
                } else {
                    format!("{section}.{}", k.trim())
                };
                entries.push((key, v.trim().trim_matches('"').to_string()));
            }
        }
        entries
    }

    #[test]
    fn c04_remote_endpoint_allowlist() {
        // The exact allowlisted shapes (cloud-work.md C04).
        for good in [
            "https://openrouter.ai/api/v1",
            "https://openrouter.ai/api/v1/chat/completions",
            "https://OPENROUTER.AI/api/v1", // DNS is case-insensitive
        ] {
            assert!(is_openrouter_endpoint(good), "allowed: {good}");
        }
        // Selection only happens for the cloud profile and only when the
        // config selects the remote provider for the task.
        let entries = entries_from(
            "profile = \"cloud\"\n\
             [agent]\nsummary.strategy = \"model\"\n\
             [model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n",
        );
        assert!(remote_provider_selected(&entries, "summary"));
        assert!(!remote_provider_selected(&entries, "ask"));
        // A local profile never selects remote, even with the endpoint set.
        let local = entries_from(
            "profile = \"local\"\n\
             [agent]\nsummary.strategy = \"model\"\n\
             [model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n",
        );
        assert!(!remote_provider_selected(&local, "summary"));
        // No profile key at all: never remote.
        let none = entries_from(
            "[agent]\nsummary.strategy = \"model\"\n\
             [model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n",
        );
        assert!(!remote_provider_selected(&none, "summary"));
        // Extractive strategy never selects remote either.
        let extractive = entries_from(
            "profile = \"cloud\"\n\
             [model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n",
        );
        assert!(!remote_provider_selected(&extractive, "summary"));
        // The local endpoint guard is untouched by any of this.
        assert!(crate::is_local_endpoint("http://127.0.0.1:9292/v1"));
        assert!(!crate::is_local_endpoint("https://openrouter.ai/api/v1"));
    }

    #[test]
    fn c04_http_and_lookalike_hosts_rejected() {
        let bad = [
            // http is never allowed, only https.
            "http://openrouter.ai/api/v1",
            "http://openrouter.ai/api/v1/chat/completions",
            // Lookalike and suffix hosts.
            "https://openrouter.ai.attacker.example/api/v1",
            "https://attacker.example/openrouter.ai/api/v1",
            "https://notopenrouter.ai/api/v1",
            "https://openrouter.ai.evil",
            // Userinfo, ports, query, fragment, trailing junk.
            "https://user@openrouter.ai/api/v1",
            "https://openrouter.ai:443/api/v1",
            "https://openrouter.ai:8443/api/v1",
            "https://openrouter.ai/api/v1?redirect=1",
            "https://openrouter.ai/api/v1#frag",
            "https://openrouter.ai/api/v1/",
            "https://openrouter.ai/api/v1/extra",
            "https://openrouter.ai/api/v2",
            "https://openrouter.ai",
            "https://openrouter.ai/",
            // Whitespace, control, percent and backslash smuggling.
            "https://openrouter.ai /api/v1",
            " https://openrouter.ai/api/v1",
            "https://openrouter.ai\n/api/v1",
            "https://openrouter.ai%2f@evil.example/api/v1",
            "https://openrouter.ai\\@evil.example/api/v1",
            // Other schemes.
            "ftp://openrouter.ai/api/v1",
            "gopher://openrouter.ai/api/v1",
            "",
        ];
        for ep in bad {
            assert!(!is_openrouter_endpoint(ep), "refused: {ep}");
        }
        // The adapter itself refuses a non-allowlisted endpoint before any
        // transport or key work: the mock must never be reached.
        let reached = RefCell::new(false);
        let err = remote_chat_completion(
            "https://openrouter.ai.attacker.example/api/v1",
            "test/model",
            "sys",
            "user",
            None,
            |_req| {
                *reached.borrow_mut() = true;
                Err(RemoteError::Transport)
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::UnsupportedEndpoint);
        assert!(
            !*reached.borrow(),
            "transport never runs for a refused endpoint"
        );
        assert_eq!(err.reason(), "remote_endpoint_not_allowlisted");
        // And the chat/completions suffix form is accepted end to end.
        let ok = remote_chat_completion(
            "https://openrouter.ai/api/v1/chat/completions",
            "test/model",
            "sys",
            "user",
            Some(&format!("env:RAINBOW_C04_UNSET_VAR_{}", std::process::id())),
            |_req| Err(RemoteError::Transport),
        )
        .unwrap_err();
        // The env var is deliberately unset, so this must be the key
        // error - proof the endpoint passed the allowlist and the flow
        // reached key resolution.
        assert_eq!(ok, RemoteError::MissingKey);
    }

    #[test]
    fn c04_key_not_in_argv_or_error() {
        // The curl argv must never carry the key; the stdin config must.
        let req = RemoteRequest {
            url: OPENROUTER_CHAT_COMPLETIONS,
            body: br#"{"model":"test/model"}"#.to_vec(),
            auth_header: format!("Authorization: Bearer {FAKE_KEY}"),
        };
        let (argv, config) = curl_invocation(&req);
        for arg in &argv {
            assert!(!arg.contains(FAKE_KEY), "the key leaked into argv: {arg:?}");
        }
        assert!(config.contains(&format!("header = \"Authorization: Bearer {FAKE_KEY}\"")));
        // Protocol pinning, verification defaults and bounds are present.
        let has_pair = |a: &str, b: &str| argv.windows(2).any(|w| w[0] == a && w[1] == b);
        // C20: curl must read the stdin config (the auth header) - the
        // missing `-K -` made every live call unauthenticated (401).
        assert!(has_pair("-K", "-"), "curl reads the stdin config: {argv:?}");
        assert!(has_pair("--proto", "=https"));
        assert!(has_pair("--proto-redir", "=https"));
        assert!(has_pair(
            "--connect-timeout",
            &CONNECT_TIMEOUT_SECS.to_string()
        ));
        assert!(has_pair("--max-time", &MAX_TIME_SECS.to_string()));
        assert!(has_pair(
            "--max-filesize",
            &(MAX_RESPONSE_BYTES as u64).to_string()
        ));
        assert!(argv.iter().any(|a| a == OPENROUTER_CHAT_COMPLETIONS));
        // No insecure flag anywhere: TLS verification stays on.
        assert!(!argv.iter().any(|a| a.contains("insecure")));

        // Key resolution refusals: none of them may name the key material.
        // A raw key pasted into config is a reference error, never a key.
        let err = resolve_api_key(Some("c04-raw-key-not-a-reference")).unwrap_err();
        assert_eq!(err, RemoteError::InvalidKeyReference);
        assert!(!err.to_string().contains("c04-raw-key"));
        // A malformed env: reference is refused.
        assert_eq!(
            resolve_api_key(Some("env:")).unwrap_err(),
            RemoteError::InvalidKeyReference
        );
        assert_eq!(
            resolve_api_key(Some("env:BAD NAME")).unwrap_err(),
            RemoteError::InvalidKeyReference
        );
        // An unset env var: missing key, reason code only.
        let unset = format!("env:RAINBOW_C04_UNSET_VAR_{}", std::process::id());
        let err = resolve_api_key(Some(&unset)).unwrap_err();
        assert_eq!(err, RemoteError::MissingKey);
        assert_eq!(err.reason(), "missing_api_key");
        assert!(!err.to_string().contains(FAKE_KEY));
        // A world-readable secret file is refused without reading it, and
        // the error never carries the contents.
        let file_key = "c04-secret-file-key-material";
        let loose = TempSecret::new("loose", file_key, 0o644);
        let err = resolve_api_key(Some(loose.path().to_str().unwrap())).unwrap_err();
        assert_eq!(err, RemoteError::SecretFileInsecure);
        assert!(!err.to_string().contains(file_key));
        // A missing file is unreadable, again without contents.
        let err = resolve_api_key(Some("/nonexistent/rainbow-c04/secret")).unwrap_err();
        assert_eq!(err, RemoteError::SecretFileUnreadable);
        // A 600 file is the one file form that yields a key.
        let tight = TempSecret::new("tight", &format!("{FAKE_KEY}\n"), 0o600);
        let key = resolve_api_key(Some(tight.path().to_str().unwrap())).unwrap();
        assert_eq!(key, FAKE_KEY, "trimmed contents, mode 600 only");
        // Error displays never carry bodies or keys.
        assert_eq!(
            RemoteError::HttpStatus(429).to_string(),
            "provider returned HTTP 429"
        );
        assert_eq!(RemoteError::BadReply.reason(), "provider_bad_reply");
    }

    #[test]
    fn c04_usage_parsed_from_mock_reply() {
        // The mock transport stands in for the provider: it records the
        // request (shape check) and returns a canned reply. No network.
        let tight = TempSecret::new("mock", FAKE_KEY, 0o600);
        let captured: RefCell<Option<Captured>> = RefCell::new(None);
        let reply = remote_chat_completion(
            OPENROUTER_API_BASE,
            "deepseek/deepseek-v4.1-flash",
            "system prompt",
            "story text",
            Some(tight.path().to_str().unwrap()),
            |req| {
                *captured.borrow_mut() = Some(Captured {
                    url: req.url.to_string(),
                    body: req.body.clone(),
                    auth_header: req.auth_header.clone(),
                });
                Ok(RemoteResponse {
                    status: 200,
                    body: br#"{"id":"x","choices":[{"message":{"role":"assistant","content":"The gist text."}}],"usage":{"prompt_tokens":1200,"completion_tokens":80,"total_tokens":1280,"cost":0.00031}}"#
                        .to_vec(),
                })
            },
        )
        .unwrap();
        assert_eq!(reply.text, "The gist text.");
        // Usage parsed for C05's budget accounting.
        assert_eq!(reply.usage.prompt_tokens, 1200);
        assert_eq!(reply.usage.completion_tokens, 80);
        assert_eq!(reply.usage.total_tokens, 1280);
        assert_eq!(reply.usage.cost, Some(0.00031));

        // Request shape the mock received: model, messages, temperature,
        // max_tokens, and the price-sorted data-collection-deny routing
        // (cloud-plan.md §6). The auth header is checked for presence and
        // shape only; the key value is never printed.
        let req = captured.borrow().clone().expect("mock received a request");
        assert_eq!(req.url, OPENROUTER_CHAT_COMPLETIONS);
        assert!(req.auth_header.starts_with("Authorization: Bearer "));
        assert_eq!(req.auth_header, format!("Authorization: Bearer {FAKE_KEY}"));
        let payload: Value = serde_json::from_slice(&req.body).unwrap();
        assert_eq!(payload["model"], "deepseek/deepseek-v4.1-flash");
        assert_eq!(payload["messages"][0]["role"], "system");
        assert_eq!(payload["messages"][0]["content"], "system prompt");
        assert_eq!(payload["messages"][1]["role"], "user");
        assert_eq!(payload["messages"][1]["content"], "story text");
        assert_eq!(payload["temperature"].as_f64(), Some(GIST_TEMPERATURE));
        assert_eq!(
            payload["max_tokens"].as_u64(),
            Some(u64::from(GIST_MAX_TOKENS))
        );
        assert_eq!(payload["provider"]["sort"], "price");
        assert_eq!(payload["provider"]["data_collection"], "deny");
        assert_eq!(payload["provider"]["allow_fallbacks"], true);
        // The one-shot shape carries no reasoning control.
        assert!(
            payload.get("reasoning").is_none(),
            "no reasoning key when unset"
        );
    }

    #[test]
    fn c04_remote_transport_errors_are_reason_coded() {
        let tight = TempSecret::new("errs", FAKE_KEY, 0o600);
        let key = Some(tight.path().to_str().unwrap());
        // Non-2xx: status only, body discarded, reason code stable.
        let err = remote_chat_completion(
            OPENROUTER_API_BASE,
            "test/model",
            "sys",
            "user",
            key,
            |_| {
                Ok(RemoteResponse {
                    status: 429,
                    body: br#"{"error":{"message":"rate limited"}}"#.to_vec(),
                })
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::HttpStatus(429));
        assert_eq!(err.reason(), "provider_http_error");
        assert!(!err.to_string().contains("rate limited"));
        // Oversized response: refused by the cap, even from a mock.
        let err = remote_chat_completion(
            OPENROUTER_API_BASE,
            "test/model",
            "sys",
            "user",
            key,
            |_| {
                Ok(RemoteResponse {
                    status: 200,
                    body: vec![b'a'; MAX_RESPONSE_BYTES + 1],
                })
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::ResponseTooLarge);
        // Unparseable reply.
        let err = remote_chat_completion(
            OPENROUTER_API_BASE,
            "test/model",
            "sys",
            "user",
            key,
            |_| {
                Ok(RemoteResponse {
                    status: 200,
                    body: b"not json".to_vec(),
                })
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::BadReply);
        // Parsed but empty content.
        let err = remote_chat_completion(
            OPENROUTER_API_BASE,
            "test/model",
            "sys",
            "user",
            key,
            |_| {
                Ok(RemoteResponse {
                    status: 200,
                    body: br#"{"choices":[{"message":{"content":"   "}}]}"#.to_vec(),
                })
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::EmptyReply);
        // Transport failure passes through as a reason code.
        let err = remote_chat_completion(
            OPENROUTER_API_BASE,
            "test/model",
            "sys",
            "user",
            key,
            |_| Err(RemoteError::Transport),
        )
        .unwrap_err();
        assert_eq!(err.reason(), "provider_transport_error");
        // No pinned slug: refused before any network work (owner: exact
        // slug in config, no auto-selection in production).
        let err = remote_chat_completion(OPENROUTER_API_BASE, "  ", "sys", "user", key, |_| {
            panic!("transport must not run without a pinned model")
        })
        .unwrap_err();
        assert_eq!(err, RemoteError::MissingModel);
        // Usage parsing tolerates absent/odd fields (0/None, never panic).
        let usage = parse_usage(&serde_json::json!({}));
        assert_eq!(usage, ModelUsage::default());
        let usage =
            parse_usage(&serde_json::json!({"usage": {"prompt_tokens": -5, "cost": "0.5"}}));
        assert_eq!(usage.prompt_tokens, 0);
        assert_eq!(usage.cost, Some(0.5));
    }

    /// C05: a test settings shape with a short backoff (the retry tests
    /// measure real sleeps, so they stay in milliseconds).
    fn c05_settings(max_attempts: u32, backoff_ms: u64) -> RemoteCallSettings {
        RemoteCallSettings {
            endpoint: OPENROUTER_API_BASE.to_string(),
            model: "deepseek/deepseek-v4.1-flash".to_string(),
            max_tokens: GIST_MAX_TOKENS,
            temperature: GIST_TEMPERATURE,
            reasoning_effort: None,
            provider_sort: "price".to_string(),
            data_collection: "deny".to_string(),
            allow_fallbacks: true,
            max_attempts,
            retry_backoff_ms: backoff_ms,
            input_max_chars: 6000,
            monthly_cap_usd: DEFAULT_MONTHLY_CAP_USD,
            estimate_prompt_usd_per_1k: None,
            estimate_completion_usd_per_1k: None,
        }
    }

    /// A canned 200 reply with usage.
    fn c05_ok_reply() -> RemoteResponse {
        RemoteResponse {
            status: 200,
            body: br#"{"choices":[{"message":{"content":"The gist text."}}],"usage":{"prompt_tokens":100,"completion_tokens":10,"total_tokens":110,"cost":0.0002}}"#
                .to_vec(),
        }
    }

    #[test]
    fn c05_gist_settings_defaults_and_clamps() {
        // No config at all: the plan's defaults (cloud-plan.md §6).
        let s = gist_call_settings(&[], "summary");
        assert_eq!(s.max_tokens, GIST_MAX_TOKENS);
        assert_eq!(s.temperature, GIST_TEMPERATURE);
        assert_eq!(s.provider_sort, "price");
        assert_eq!(s.data_collection, "deny");
        assert!(s.allow_fallbacks);
        assert_eq!(s.reasoning_effort, None, "no control when unset");
        // One retry by default: at most one repair attempt (§6).
        assert_eq!(s.max_attempts, 2);
        assert_eq!(s.retry_backoff_ms, 2000);
        assert_eq!(s.input_max_chars, 6000);
        assert_eq!(s.monthly_cap_usd, DEFAULT_MONTHLY_CAP_USD);
        assert_eq!(s.estimate_prompt_usd_per_1k, None);
        assert_eq!(s.estimate_completion_usd_per_1k, None);

        // The owner's config shape, parsed.
        let entries = entries_from(
            "[model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n\
             summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
             summary.max_tokens = \"1024\"\n\
             summary.temperature = \"0.0\"\n\
             summary.provider_sort = \"price\"\n\
             summary.data_collection = \"deny\"\n\
             summary.allow_fallbacks = \"false\"\n\
             summary.reasoning_effort = \"none\"\n\
             summary.input_max_chars = \"3000\"\n\
             summary.retries = \"2\"\n\
             summary.retry_backoff_secs = \"5\"\n\
             summary.monthly_cap_usd = \"30\"\n\
             summary.estimate_prompt_usd_per_1k = \"0.0001\"\n\
             summary.estimate_completion_usd_per_1k = \"0.0002\"\n",
        );
        let s = gist_call_settings(&entries, "summary");
        assert_eq!(s.endpoint, "https://openrouter.ai/api/v1");
        assert_eq!(s.model, "deepseek/deepseek-v4.1-flash");
        assert_eq!(s.max_tokens, 1024);
        assert_eq!(s.temperature, 0.0);
        assert!(!s.allow_fallbacks);
        assert_eq!(s.reasoning_effort.as_deref(), Some("none"));
        assert_eq!(s.input_max_chars, 3000);
        assert_eq!(s.max_attempts, 3);
        assert_eq!(s.retry_backoff_ms, 5000);
        assert_eq!(s.monthly_cap_usd, 30.0);
        assert_eq!(s.estimate_prompt_usd_per_1k, Some(0.0001));
        assert_eq!(s.estimate_completion_usd_per_1k, Some(0.0002));

        // Clamps: a malformed or extreme config can never widen the
        // request or the spend.
        let wild = entries_from(
            "[model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n\
             summary.model = \"m\"\n\
             summary.max_tokens = \"1\"\n\
             summary.temperature = \"5\"\n\
             summary.input_max_chars = \"10\"\n\
             summary.retries = \"99\"\n\
             summary.retry_backoff_secs = \"999\"\n\
             summary.monthly_cap_usd = \"0\"\n\
             summary.estimate_prompt_usd_per_1k = \"-1\"\n",
        );
        let s = gist_call_settings(&wild, "summary");
        assert_eq!(s.max_tokens, 64, "below the floor clamps up");
        assert_eq!(s.temperature, 2.0);
        assert_eq!(s.input_max_chars, 500);
        assert_eq!(s.max_attempts, 6, "retries clamp at 5");
        assert_eq!(s.retry_backoff_ms, 60_000);
        assert_eq!(s.monthly_cap_usd, DEFAULT_MONTHLY_CAP_USD, "0 is not a cap");
        assert_eq!(s.estimate_prompt_usd_per_1k, None, "negative price refused");
        // Unparseable values fall back to the defaults, not to errors.
        let junk = entries_from(
            "[model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n\
             summary.model = \"m\"\nsummary.max_tokens = \"big\"\n\
             summary.temperature = \"hot\"\nsummary.retries = \"many\"\n",
        );
        let s = gist_call_settings(&junk, "summary");
        assert_eq!(s.max_tokens, GIST_MAX_TOKENS);
        assert_eq!(s.temperature, GIST_TEMPERATURE);
        assert_eq!(s.max_attempts, 2);

        // C19: the reasoning effort is a closed set, case-insensitive;
        // anything else reads as unset (no reasoning key on the wire).
        let effort = |v: &str| {
            let mut entries = entries_from(
                "[model]\nsummary.endpoint = \"https://openrouter.ai/api/v1\"\n\
                 summary.model = \"m\"\n",
            );
            entries.push(("model.summary.reasoning_effort".to_string(), v.to_string()));
            gist_call_settings(&entries, "summary").reasoning_effort
        };
        assert_eq!(effort("none").as_deref(), Some("none"));
        assert_eq!(effort(" HIGH ").as_deref(), Some("high"));
        assert_eq!(effort("ultra"), None);
        assert_eq!(effort(""), None);
    }

    /// C20: the stdin config feed must close the pipe (EOF) after writing.
    /// Before the fix curl with `-K -` waited on stdin forever (a hang,
    /// not even a timeout) because the parent kept the pipe open.
    #[test]
    fn c20_stdin_config_pipe_closes_after_write() {
        let mut child = Command::new("sh")
            .args(["-c", "cat >/dev/null; exit 0"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn sh");
        feed_stdin_config(&mut child, "header = \"Authorization: Bearer x\"\n").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                panic!("the stdin pipe stayed open: the child blocked waiting for EOF");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// C19 follow-up (required before C20): the eval-validated call shape
    /// turns thinking off. The adapter must send `reasoning: {effort}`
    /// from config; the pinned model reasons by default and with it on the
    /// production cap returns empty content (owner decision 2027-01-01).
    #[test]
    fn c19_reasoning_control_reaches_the_wire() {
        let tight = TempSecret::new("c19-reasoning", FAKE_KEY, 0o600);
        let captured: RefCell<Option<Captured>> = RefCell::new(None);
        let mut settings = c05_settings(1, 0);
        settings.reasoning_effort = Some("none".to_string());
        remote_gist_call(
            &settings,
            "sys",
            "user",
            Some(tight.path().to_str().unwrap()),
            |req| {
                *captured.borrow_mut() = Some(Captured {
                    url: req.url.to_string(),
                    body: req.body.clone(),
                    auth_header: req.auth_header.clone(),
                });
                Ok(c05_ok_reply())
            },
        )
        .unwrap();
        let req = captured.borrow().clone().expect("mock received a request");
        let payload: Value = serde_json::from_slice(&req.body).unwrap();
        assert_eq!(payload["reasoning"]["effort"], "none");
    }

    #[test]
    fn c05_retry_respects_429_then_succeeds() {
        // 429 then a good reply: the retry waits the backoff and lands.
        let tight = TempSecret::new("c05-429", FAKE_KEY, 0o600);
        let attempts = std::cell::Cell::new(0u32);
        let started = std::time::Instant::now();
        let reply = remote_gist_call(
            &c05_settings(2, 25),
            "sys",
            "user",
            Some(tight.path().to_str().unwrap()),
            |_req| {
                let n = attempts.get() + 1;
                attempts.set(n);
                if n == 1 {
                    Ok(RemoteResponse {
                        status: 429,
                        body: br#"{"error":{"message":"rate limited"}}"#.to_vec(),
                    })
                } else {
                    Ok(c05_ok_reply())
                }
            },
        )
        .expect("the retry after a 429 succeeds");
        assert_eq!(reply.text, "The gist text.");
        assert_eq!(attempts.get(), 2, "exactly one retry");
        // The backoff is real: the second attempt never ran sooner than
        // the configured 25 ms after the first.
        assert!(
            started.elapsed().as_millis() >= 25,
            "backoff honoured: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn c05_retries_are_bounded() {
        // Always-429 with one retry: exactly two attempts, then the
        // reason-coded error (never unbounded retries).
        let tight = TempSecret::new("c05-bound", FAKE_KEY, 0o600);
        let attempts = std::cell::Cell::new(0u32);
        let err = remote_gist_call(
            &c05_settings(2, 0),
            "sys",
            "user",
            Some(tight.path().to_str().unwrap()),
            |_req| {
                attempts.set(attempts.get() + 1);
                Ok(RemoteResponse {
                    status: 429,
                    body: Vec::new(),
                })
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::HttpStatus(429));
        assert_eq!(attempts.get(), 2, "the retry bound holds");
        // Transport failures retry too, and stop at the bound.
        attempts.set(0);
        let err = remote_gist_call(
            &c05_settings(3, 0),
            "sys",
            "user",
            Some(tight.path().to_str().unwrap()),
            |_req| {
                attempts.set(attempts.get() + 1);
                Err(RemoteError::Transport)
            },
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::Transport);
        assert_eq!(attempts.get(), 3);
        // max_attempts = 1 (the C04 wrapper shape) never retries.
        attempts.set(0);
        let _ = remote_gist_call(
            &c05_settings(1, 0),
            "sys",
            "user",
            Some(tight.path().to_str().unwrap()),
            |_req| {
                attempts.set(attempts.get() + 1);
                Err(RemoteError::Transport)
            },
        );
        assert_eq!(attempts.get(), 1);
    }

    #[test]
    fn c05_non_retryable_errors_do_not_retry() {
        let tight = TempSecret::new("c05-nonretry", FAKE_KEY, 0o600);
        let key = Some(tight.path().to_str().unwrap());
        // 4xx other than 429: a configuration or client failure; one
        // attempt, no backoff.
        for status in [400u16, 401, 403, 404] {
            let attempts = std::cell::Cell::new(0u32);
            let err = remote_gist_call(&c05_settings(3, 0), "sys", "user", key, |_req| {
                attempts.set(attempts.get() + 1);
                Ok(RemoteResponse {
                    status,
                    body: Vec::new(),
                })
            })
            .unwrap_err();
            assert_eq!(err, RemoteError::HttpStatus(status));
            assert_eq!(attempts.get(), 1, "HTTP {status} is not retried");
        }
        // An oversized response is a cap violation, not a blip.
        let attempts = std::cell::Cell::new(0u32);
        let err = remote_gist_call(&c05_settings(3, 0), "sys", "user", key, |_req| {
            attempts.set(attempts.get() + 1);
            Ok(RemoteResponse {
                status: 200,
                body: vec![b'a'; MAX_RESPONSE_BYTES + 1],
            })
        })
        .unwrap_err();
        assert_eq!(err, RemoteError::ResponseTooLarge);
        assert_eq!(attempts.get(), 1);
        // Key/endpoint/model failures never reach the transport at all.
        let reached = std::cell::Cell::new(false);
        let mock = |_req: &RemoteRequest<'_>| {
            reached.set(true);
            Ok(c05_ok_reply())
        };
        let err = remote_gist_call(
            &c05_settings(3, 0),
            "sys",
            "user",
            Some(&format!("env:RAINBOW_C05_UNSET_VAR_{}", std::process::id())),
            mock,
        )
        .unwrap_err();
        assert_eq!(err, RemoteError::MissingKey);
        assert!(!reached.get(), "a missing key never retries through curl");
        let mut bad_endpoint = c05_settings(3, 0);
        bad_endpoint.endpoint = "https://openrouter.ai.evil/api/v1".to_string();
        let err = remote_gist_call(&bad_endpoint, "sys", "user", key, mock).unwrap_err();
        assert_eq!(err, RemoteError::UnsupportedEndpoint);
        assert!(!reached.get());
    }

    #[test]
    fn c05_invalid_reply_gets_one_repair_retry() {
        // cloud-plan.md §6: one repair retry on invalid output. A bad or
        // empty reply is retried; a good one on the retry lands.
        let tight = TempSecret::new("c05-repair", FAKE_KEY, 0o600);
        let key = Some(tight.path().to_str().unwrap());
        let bad_bodies: [&[u8]; 2] = [b"not json", br#"{"choices":[]}"#];
        for bad_body in bad_bodies {
            let attempts = std::cell::Cell::new(0u32);
            let reply = remote_gist_call(&c05_settings(2, 0), "sys", "user", key, |_req| {
                let n = attempts.get() + 1;
                attempts.set(n);
                if n == 1 {
                    Ok(RemoteResponse {
                        status: 200,
                        body: bad_body.to_vec(),
                    })
                } else {
                    Ok(c05_ok_reply())
                }
            })
            .expect("the repair retry lands a good reply");
            assert_eq!(reply.text, "The gist text.");
            assert_eq!(attempts.get(), 2);
        }
        // Two bad replies: bounded, reason-coded error.
        let attempts = std::cell::Cell::new(0u32);
        let err = remote_gist_call(&c05_settings(2, 0), "sys", "user", key, |_req| {
            attempts.set(attempts.get() + 1);
            Ok(RemoteResponse {
                status: 200,
                body: b"not json".to_vec(),
            })
        })
        .unwrap_err();
        assert_eq!(err, RemoteError::BadReply);
        assert_eq!(attempts.get(), 2);
    }

    #[test]
    fn c05_payload_carries_configured_shape() {
        // The request the provider receives carries the C05 config shape:
        // capped max_tokens, configured temperature and the owner's
        // routing preferences.
        let tight = TempSecret::new("c05-shape", FAKE_KEY, 0o600);
        let mut settings = c05_settings(1, 0);
        settings.max_tokens = 512;
        settings.temperature = 0.0;
        settings.allow_fallbacks = false;
        let captured: RefCell<Option<Captured>> = RefCell::new(None);
        let _ = remote_gist_call(
            &settings,
            "system prompt",
            "story text",
            Some(tight.path().to_str().unwrap()),
            |req| {
                *captured.borrow_mut() = Some(Captured {
                    url: req.url.to_string(),
                    body: req.body.clone(),
                    auth_header: req.auth_header.clone(),
                });
                Ok(c05_ok_reply())
            },
        )
        .expect("mock succeeds");
        let req = captured.borrow().clone().expect("mock received a request");
        let payload: Value = serde_json::from_slice(&req.body).unwrap();
        assert_eq!(payload["model"], "deepseek/deepseek-v4.1-flash");
        assert_eq!(payload["temperature"].as_f64(), Some(0.0));
        assert_eq!(payload["max_tokens"].as_u64(), Some(512));
        assert_eq!(payload["provider"]["sort"], "price");
        assert_eq!(payload["provider"]["data_collection"], "deny");
        assert_eq!(payload["provider"]["allow_fallbacks"], false);
        // Usage still parses for the spend accounting.
        let usage = parse_usage(&serde_json::json!({"usage": {"cost": 0.0002}}));
        assert_eq!(usage.cost, Some(0.0002));
    }
}
