//! C11: the privacy-safe log posture (cloud-plan.md §9). Every request
//! line and every event the cloud service writes to stderr is one JSON
//! object with a fixed, closed field set: `ts`, `level`, `event`, and
//! whichever of `route`, `status`, `duration_ms`, `bytes`, `cache`,
//! `reason`, `month_spend_usd`, `monthly_cap_usd`, `percent_used` and
//! `port` apply to the event. There is no field for an IP address, a user
//! agent, a query string, a header, a prompt, an article body or a secret,
//! and [`LogEvent`] cannot be built with one - the struct is the allowlist.
//! The one plain exception is the unknown-config-key startup warning: a
//! config key is operator-authored syntax, not reader data, and the
//! reason sanitizer would collapse it to `other`.
//!
//! Error logging is redacted: a reason that is not a stable code shape
//! (the C10 ring sanitizer, [`crate::admin::ring_code`]) becomes `other`,
//! so a free-text error carrying a URL or an address can never reach the
//! journal. Static asset requests are sampled (1 in
//! [`ASSET_LOG_SAMPLE_EVERY`]) because they are the flood surface; the
//! metrics in [`crate::cloud_metrics`] still count every request.
//!
//! The level filter is config (`cloud.log_level`: error < warn < info <
//! debug, default info). Logs stay on the box: stderr only, journald
//! captures and caps them (the deploy unit sets `SystemMaxUse=100M` and
//! `MaxRetentionSec=14day`, C13); nothing is ever sent off-box.
//!
//! The whole module is `#[cfg(feature = "cloud")]`: the local build keeps
//! its existing logging behaviour unchanged.

use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::io::Write;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Log levels, ordered: a line is written when its level is at or below
/// the configured threshold (`error` < `warn` < `info` < `debug`).
pub(crate) const LEVEL_ERROR: u8 = 1;
pub(crate) const LEVEL_WARN: u8 = 2;
pub(crate) const LEVEL_INFO: u8 = 3;
pub(crate) const LEVEL_DEBUG: u8 = 4;

/// The level name in the JSON line (stable, lowercase).
pub(crate) fn level_name(level: u8) -> &'static str {
    match level {
        LEVEL_ERROR => "error",
        LEVEL_WARN => "warn",
        LEVEL_INFO => "info",
        _ => "debug",
    }
}

/// `cloud.log_level` parsed to a rank; an absent or malformed value is the
/// default (`info`). C07's posture check refuses malformed values at
/// validate and startup, so the fallback only guards the read path.
pub(crate) fn log_level(entries: &[(String, String)]) -> u8 {
    use rainbow_config::config_value;
    config_value(entries, "cloud.log_level").map_or(LEVEL_INFO, |v| {
        match v.to_ascii_lowercase().as_str() {
            "error" => LEVEL_ERROR,
            "warn" => LEVEL_WARN,
            "debug" => LEVEL_DEBUG,
            _ => LEVEL_INFO,
        }
    })
}

/// The configured threshold for this process. The config is read once; a
/// restart picks up a change (the same lifecycle as every other cloud knob
/// consumer that snapshots at start).
fn configured_level() -> u8 {
    static LEVEL: LazyLock<u8> = LazyLock::new(|| log_level(&crate::config_entries()));
    *LEVEL
}

/// True when an event at `level` is written under the configured threshold.
pub(crate) fn enabled(level: u8) -> bool {
    level <= configured_level()
}

/// One JSON line's worth of fields. The struct IS the allowlist: a field
/// that is not here cannot appear in a log line, so an IP, a query string,
/// a header, a body or a secret can never be logged by construction.
#[derive(Default)]
pub(crate) struct LogEvent {
    pub level: u8,
    pub event: &'static str,
    pub route: Option<String>,
    pub status: Option<u16>,
    pub duration_ms: Option<u64>,
    pub bytes: Option<u64>,
    /// `"hit"` or `"miss"` (the sealed cache); absent when the route is not
    /// cacheable.
    pub cache: Option<&'static str>,
    /// A stable reason code only (the C10 sanitizer's output shape).
    pub reason: Option<String>,
    pub month_spend_usd: Option<f64>,
    pub monthly_cap_usd: Option<f64>,
    pub percent_used: Option<f64>,
    pub port: Option<u16>,
}

impl LogEvent {
    /// The serialized line (no trailing newline), with `ts` pinned by the
    /// caller so tests can assert the exact output. Fields are omitted
    /// when absent; the key set is fixed.
    pub fn to_json_line(&self, ts: i64) -> String {
        // Fixed key order, closed field set: absent fields are simply not
        // in the list, so no reader field can appear by any path.
        let mut fields: Vec<(&str, Value)> = vec![
            ("ts", Value::String(iso_utc(ts))),
            ("level", Value::String(level_name(self.level).to_string())),
            ("event", Value::String(self.event.to_string())),
        ];
        if let Some(route) = &self.route {
            fields.push(("route", Value::String(route.clone())));
        }
        if let Some(status) = self.status {
            fields.push(("status", json!(status)));
        }
        if let Some(ms) = self.duration_ms {
            fields.push(("duration_ms", json!(ms)));
        }
        if let Some(bytes) = self.bytes {
            fields.push(("bytes", json!(bytes)));
        }
        if let Some(cache) = self.cache {
            fields.push(("cache", json!(cache)));
        }
        if let Some(reason) = &self.reason {
            fields.push(("reason", Value::String(reason.clone())));
        }
        if let Some(spend) = self.month_spend_usd {
            fields.push(("month_spend_usd", json!(spend)));
        }
        if let Some(cap) = self.monthly_cap_usd {
            fields.push(("monthly_cap_usd", json!(cap)));
        }
        if let Some(pct) = self.percent_used {
            fields.push(("percent_used", json!(pct)));
        }
        if let Some(port) = self.port {
            fields.push(("port", json!(port)));
        }
        let m: Map<String, Value> = fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        Value::Object(m).to_string()
    }
}

/// Write one event to stderr when its level passes the filter. A write
/// failure is ignored: the journal must never take the feed down.
pub(crate) fn emit(ev: &LogEvent) {
    if ev.level > configured_level() {
        return;
    }
    let line = ev.to_json_line(crate::now());
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

/// The request line (cloud-plan.md §9's core event): collapsed route label,
/// status, duration, bytes and the cache state, nothing else.
pub(crate) fn request_event(route: &str, status: u16, duration_ms: u64, bytes: u64, cache: &str) {
    emit(&LogEvent {
        level: LEVEL_INFO,
        event: "request",
        route: Some(route.to_string()),
        status: Some(status),
        duration_ms: Some(duration_ms),
        bytes: Some(bytes),
        cache: match cache {
            "hit" => Some("hit"),
            "miss" => Some("miss"),
            _ => None,
        },
        ..Default::default()
    });
}

/// A reason-coded event (errors, budget states, fallbacks). The reason is
/// sanitized through the C10 ring sanitizer: anything that is not a stable
/// code shape becomes `other`, so free-text error strings - which could
/// carry a URL, an address or a body - never reach the journal.
pub(crate) fn note_event(level: u8, event: &'static str, reason: &str) {
    emit(&LogEvent {
        level,
        event,
        reason: Some(crate::admin::ring_code(reason)),
        ..Default::default()
    });
}

/// The panic hook's line: payload-free by construction (no path, no panic
/// message, no request data).
pub(crate) fn panic_event() {
    emit(&LogEvent {
        level: LEVEL_ERROR,
        event: "handler_panicked",
        ..Default::default()
    });
}

/// Unix seconds to an ISO-8601 UTC timestamp (`2027-01-01T00:00:00Z`),
/// the Howard Hinnant civil-from-days algorithm. Journal-friendly and
/// dependency-free.
pub(crate) fn iso_utc(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

// ---- the per-request response snapshot (thread-local, cloud-only) ----

/// What the response helpers recorded for the request being served. The
/// request event and the metrics rollup read it once the handler returns.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RespMeta {
    /// 0 when no response was written (an EOF before a full request, say).
    pub status: u16,
    pub bytes: u64,
    /// `"hit"` or `"miss"`; empty when the route is not cacheable.
    pub cache: &'static str,
}

thread_local! {
    static RESP_META: RefCell<RespMeta> = const {
        RefCell::new(RespMeta {
            status: 0,
            bytes: 0,
            cache: "",
        })
    };
}

/// Record the status and body size of the response being written. Called
/// from the shared response helpers (status and bytes only; the cache state
/// is recorded separately by the sealed path).
pub(crate) fn note_response(status: u16, bytes: u64) {
    RESP_META.with(|m| {
        let mut m = m.borrow_mut();
        m.status = status;
        m.bytes = bytes;
    });
}

/// Record the sealed cache state (`hit`/`miss`) for this request; anything
/// else is stored as `miss` (the only callers pass the two C08 states).
pub(crate) fn note_cache_state(state: &str) {
    let s = if state == "hit" { "hit" } else { "miss" };
    RESP_META.with(|m| m.borrow_mut().cache = s);
}

/// Take the snapshot for the finished request and reset it (a connection
/// serves one request; the reset keeps the next thread-local reuse clean).
pub(crate) fn take_resp_meta() -> RespMeta {
    RESP_META.with(|m| {
        let mut m = m.borrow_mut();
        let v = *m;
        *m = RespMeta {
            status: 0,
            bytes: 0,
            cache: "",
        };
        v
    })
}

// ---- static asset sampling ----

/// Static asset requests are the flood surface (immutable bytes, edge
/// cached), so their log lines are sampled: 1 in this many is written. The
/// card does not pin a rate; 1% keeps the journal useful under a bot flood
/// while the metrics still count every request. The counter is process-wide
/// and monotonic, so the sampled line is deterministic per position.
const ASSET_LOG_SAMPLE_EVERY: u64 = 100;
static ASSET_REQUESTS: AtomicU64 = AtomicU64::new(0);

/// True for the embedded static assets (the `/assets/*` route family).
pub(crate) fn is_static_asset(route: &str) -> bool {
    route.starts_with("/assets/")
}

/// True when THIS asset request's log line is written (1 in
/// [`ASSET_LOG_SAMPLE_EVERY`]).
pub(crate) fn asset_line_sampled() -> bool {
    let n = ASSET_REQUESTS.fetch_add(1, Ordering::Relaxed) + 1;
    n % ASSET_LOG_SAMPLE_EVERY == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c11_iso_utc_formats_known_instants() {
        // 2027-01-01T00:00:00Z (the repo's fixture clock year).
        assert_eq!(iso_utc(1_798_761_600), "2027-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_798_761_600 + 3661), "2027-01-01T01:01:01Z");
        // A leap year and a year boundary.
        assert_eq!(iso_utc(1_735_689_600), "2025-01-01T00:00:00Z");
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        // Negative instants stay ISO (pre-epoch, defensive only).
        assert!(iso_utc(-86_400).starts_with("1969-12-31T"));
    }

    #[test]
    fn c11_log_level_reads_the_key_and_defaults_to_info() {
        let (entries, _) = rainbow_config::parse_config("profile = \"cloud\"\n");
        assert_eq!(log_level(&entries), LEVEL_INFO);
        for (v, want) in [
            ("error", LEVEL_ERROR),
            ("warn", LEVEL_WARN),
            ("info", LEVEL_INFO),
            ("debug", LEVEL_DEBUG),
            ("INFO", LEVEL_INFO),
        ] {
            let (entries, _) =
                rainbow_config::parse_config(&format!("[cloud]\nlog_level = \"{v}\"\n"));
            assert_eq!(log_level(&entries), want, "{v}");
        }
        // A malformed value falls back to the default, never to silence.
        let (entries, _) = rainbow_config::parse_config("[cloud]\nlog_level = \"verbose\"\n");
        assert_eq!(log_level(&entries), LEVEL_INFO);
    }

    #[test]
    fn c11_event_keys_are_the_closed_allowlist() {
        // The fully populated event: every key the struct can emit.
        let ev = LogEvent {
            level: LEVEL_INFO,
            event: "request",
            route: Some("/feed".to_string()),
            status: Some(200),
            duration_ms: Some(3),
            bytes: Some(8123),
            cache: Some("miss"),
            reason: Some("daily_budget_exhausted".to_string()),
            month_spend_usd: Some(21.0),
            monthly_cap_usd: Some(25.0),
            percent_used: Some(84.0),
            port: Some(8183),
        };
        let line = ev.to_json_line(1_798_761_600);
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "bytes",
                "cache",
                "duration_ms",
                "event",
                "level",
                "month_spend_usd",
                "monthly_cap_usd",
                "percent_used",
                "port",
                "reason",
                "route",
                "status",
                "ts",
            ],
            "the field set is closed: {keys:?}"
        );
        // A bare event carries only ts/level/event: no reader field can
        // leak by absence either.
        let bare = LogEvent {
            level: LEVEL_ERROR,
            event: "handler_panicked",
            ..Default::default()
        };
        let v: serde_json::Value = serde_json::from_str(&bare.to_json_line(0)).unwrap();
        assert_eq!(
            v.as_object().unwrap().len(),
            3,
            "a bare event has exactly ts, level and event"
        );
    }

    #[test]
    fn c11_reason_redaction_drops_unstable_shapes() {
        // The reason goes through the C10 ring sanitizer: stable codes
        // survive, anything free-text or address-shaped becomes `other`.
        for stable in [
            "budget_near_limit",
            "ai_optout_domain",
            "robots_tdm_disallow:SomeBot",
        ] {
            assert_eq!(crate::admin::ring_code(stable), stable);
        }
        for raw in [
            "fetch error: connection refused to 203.0.113.9",
            "https://example.invalid/story?q=secret",
            "User-Agent: curl/8.5.0",
            "GET /search?q=moon HTTP/1.1",
        ] {
            assert_eq!(crate::admin::ring_code(raw), "other", "{raw}");
        }
        // note_event sanitizes, so a crafted reason can never land raw.
        // (The emit path writes to stderr; the sanitization itself is the
        // ring_code call above, which the emitted line always goes through.)
    }

    #[test]
    fn c11_asset_sampling_is_one_in_every() {
        // The counter is process-wide and monotonic; every 100th request
        // (positions 1, 101, 201, ...) logs, the rest are sampled out. Any
        // 200 consecutive positions contain exactly 2 of them, and this is
        // the only caller in the suite.
        let start = ASSET_REQUESTS.load(Ordering::Relaxed);
        let mut logged = 0;
        for _ in 0..200 {
            if asset_line_sampled() {
                logged += 1;
            }
        }
        assert_eq!(logged, 2, "200 consecutive asset requests log 2 lines");
        assert_eq!(ASSET_REQUESTS.load(Ordering::Relaxed), start + 200);
        assert!(is_static_asset("/assets/ui.css"));
        assert!(!is_static_asset("/feed"));
        assert!(!is_static_asset("/asset"));
    }

    #[test]
    fn c11_resp_meta_records_then_resets() {
        // note_response keeps the cache state set separately; take resets.
        note_cache_state("hit");
        note_response(200, 4096);
        let meta = take_resp_meta();
        assert_eq!(
            meta,
            RespMeta {
                status: 200,
                bytes: 4096,
                cache: "hit"
            }
        );
        let fresh = take_resp_meta();
        assert_eq!(fresh.status, 0, "take resets the snapshot");
        assert_eq!(fresh.cache, "");
    }
}
