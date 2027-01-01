//! C10: the admin plane - a second listener on loopback only, with the
//! ops numbers and nothing a reader could ever reach (cloud-plan.md §3.5,
//! §9). The public port never registers any `/admin` path (they 404 like
//! every removed route), and the listener binds to `127.0.0.1` only -
//! [`admin_bind_addr`] is the single place the address is built, so a
//! non-loopback bind cannot be constructed by accident. Reach it over an
//! SSH tunnel (`ssh -L 8183:127.0.0.1:8183 <host>`), optionally behind
//! `RAINBOW_ADMIN_TOKEN` (constant-time compare, never logged).
//!
//! Everything the admin surface reports is aggregate: route counters with
//! collapsed labels, budget state, spend vs the $25/month cap, the
//! stories-awaiting-gist backlog, job queue depth, cache hit ratio, asset
//! count (0 in the cloud), database size, last ingest and a bounded ring
//! of recent reason-coded errors. No IP address, no user agent, no query
//! text, no prompt or article body and no path ever appears in a stats
//! response, a metrics scrape or the error ring; the ring sanitizer
//! ([`ring_code`]) drops anything that is not a stable reason-code shape.
//!
//! The whole module is `#[cfg(feature = "cloud")]`: the local build never
//! compiles it, so local behaviour is unchanged.

use crate::{Connection, Value, config_entries, json, now, open_db, params, stats};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Plan default admin port (cloud-plan.md §3.5) when `cloud.admin_port`
/// is absent or malformed; C07's posture check refuses malformed values
/// at validate/startup, so this only guards the read path.
pub(crate) const DEFAULT_ADMIN_PORT: u16 = 8183;

/// The bounded recent-errors ring (cloud-plan.md §9: "bounded ring of
/// recent error summaries with reason codes").
const MAX_RECENT_ERRORS: usize = 50;

/// Readiness queue ceiling: a job backlog past this (the health check's
/// existing warning line) means the pipeline is not keeping up, so the
/// origin reports itself not ready instead of silently ageing.
const READY_QUEUE_MAX: i64 = 100;

/// `cloud.admin_port` (the C07 template pins 8183), clamped to a valid
/// port like every other cloud knob.
pub(crate) fn admin_port(entries: &[(String, String)]) -> u16 {
    use rainbow_config::config_value;
    config_value(entries, "cloud.admin_port")
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(DEFAULT_ADMIN_PORT)
}

/// The one place the admin bind address is built: loopback, always. The
/// unit test pins that no port can ever produce a non-loopback address.
pub(crate) fn admin_bind_addr(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

// ---- the recent-errors ring (reason codes only) ----

static RECENT_ERRORS: std::sync::Mutex<VecDeque<(i64, String)>> =
    std::sync::Mutex::new(VecDeque::new());

/// Keep only stable reason-code shapes: alphanumerics plus `_ : + -`, at
/// most 64 characters. Anything else - a URL, a status sentence, free
/// text, an address - becomes `other`, so the ring can never carry an IP,
/// a URL, a query or article text (C10 hard rule, cloud-plan.md §9).
pub(crate) fn ring_code(raw: &str) -> String {
    let stable = !raw.is_empty()
        && raw.len() <= 64
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'+' | b'-'));
    if stable {
        raw.to_string()
    } else {
        "other".to_string()
    }
}

/// Record one reason-coded event (budget transitions, remote-model
/// failures, pipeline opt-out reasons). Timestamp and code only.
pub(crate) fn note_error(raw: &str) {
    let entry = (now(), ring_code(raw));
    if let Ok(mut ring) = RECENT_ERRORS.lock() {
        ring.push_back(entry);
        while ring.len() > MAX_RECENT_ERRORS {
            ring.pop_front();
        }
    }
}

/// The newest errors, most recent first.
pub(crate) fn recent_errors(limit: usize) -> Vec<(i64, String)> {
    RECENT_ERRORS.lock().map_or_else(
        |_| Vec::new(),
        |ring| ring.iter().rev().take(limit).cloned().collect(),
    )
}

// ---- optional constant-time token auth ----

/// `RAINBOW_ADMIN_TOKEN` when set and non-empty. The token is read once
/// per admin listener start, compared in constant time (below) and never
/// logged, never written anywhere.
pub(crate) fn admin_token() -> Option<String> {
    std::env::var("RAINBOW_ADMIN_TOKEN")
        .ok()
        .filter(|t| !t.is_empty())
}

/// Constant-time equality: no early exit on the first differing byte.
/// The callers compare fixed-length SHA-256 digests, so even the length
/// never leaks.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Token gate for the admin listener: open when no token is configured
/// (loopback-only is the baseline), otherwise the
/// `X-Rainbow-Admin-Token` header must match. Pure over its inputs so the
/// tests drive it without touching the process environment.
pub(crate) fn token_ok(headers: &HashMap<String, String>, expected: Option<&str>) -> bool {
    let Some(expected) = expected else {
        return true;
    };
    let Some(given) = headers.get("x-rainbow-admin-token") else {
        return false;
    };
    constant_time_eq(
        crate::auth::sha256_hex(given).as_bytes(),
        crate::auth::sha256_hex(expected).as_bytes(),
    )
}

// ---- the stats snapshot ----

/// This month's (UTC, same window as [`crate::budget::month_spend_usd`])
/// provider call and token totals for the summary task.
pub(crate) fn provider_month_summary(conn: &Connection, now_ts: i64) -> (i64, i64, i64) {
    conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(completion_tokens), 0) FROM model_usage WHERE task='summary' AND strftime('%Y-%m', created, 'unixepoch') = strftime('%Y-%m', ?1, 'unixepoch')",
        params![now_ts],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .unwrap_or((0, 0, 0))
}

/// Aggregate route counters from the in-memory telemetry (labels already
/// collapse story ids to `{id}`; no query strings, no reader data).
fn routes_json() -> Vec<Value> {
    let (_uptime, routes) = stats::snapshot();
    routes
        .iter()
        .map(|(r, a)| {
            json!({
                "route": r,
                "requests": a.count,
                "avg_ms": a.sum_ms.checked_div(a.count).unwrap_or(0),
                "max_ms": a.max_ms,
            })
        })
        .collect()
}

/// Per-model call/cost breakdown for the month, costliest first (the
/// model slug is the pinned config value, not a secret).
fn provider_models_json(conn: &Connection, now_ts: i64) -> Vec<Value> {
    let month = "strftime('%Y-%m', created, 'unixepoch') = strftime('%Y-%m', ?1, 'unixepoch')";
    let Ok(mut st) = conn.prepare(&format!(
        "SELECT model, COUNT(*), COALESCE(SUM(cost), 0.0) FROM model_usage WHERE task='summary' AND {month} GROUP BY model ORDER BY COALESCE(SUM(cost), 0.0) DESC, model LIMIT 5"
    )) else {
        return Vec::new();
    };
    st.query_map(params![now_ts], |r| {
        Ok(json!({
            "model": r.get::<_, String>(0)?,
            "calls": r.get::<_, i64>(1)?,
            "cost_usd": (r.get::<_, f64>(2)? * 100.0).round() / 100.0,
        }))
    })
    .map_or_else(|_| Vec::new(), |rows| rows.filter_map(Result::ok).collect())
}

/// Job queue block: depth by status, stuck leases (a worker died holding
/// them) and the last-24h failure count. Counts only - job payloads and
/// `last_error` text stay out of the admin surface.
fn jobs_json(conn: &Connection, now_ts: i64) -> Value {
    let count = |sql: &str, p: Option<i64>| match p {
        Some(p) => conn
            .query_row(sql, params![p], |r| r.get::<_, i64>(0))
            .unwrap_or(0),
        None => conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0),
    };
    let queued = count("SELECT COUNT(*) FROM jobs WHERE status='queued'", None);
    let leased = count("SELECT COUNT(*) FROM jobs WHERE status='leased'", None);
    let stuck = count(
        "SELECT COUNT(*) FROM jobs WHERE status='leased' AND lease_until < ?1",
        Some(now_ts - 120),
    );
    let failed_24h = count(
        "SELECT COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1",
        Some(now_ts - 86_400),
    );
    let mut queued_by_kind: Vec<Value> = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT kind, COUNT(*) FROM jobs WHERE status='queued' GROUP BY kind ORDER BY kind",
    ) {
        queued_by_kind = st
            .query_map([], |r| {
                Ok(json!({"kind": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)?}))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect());
    }
    json!({
        "queued": queued,
        "leased": leased,
        "stuck_leases": stuck,
        "failed_24h": failed_24h,
        "queued_by_kind": queued_by_kind,
    })
}

/// The cache block from the sealed cache's counters (a "miss" is any
/// cacheable request not served from the sealed cache; the uncached
/// routes never touch it).
fn cache_json() -> Value {
    let (hits, misses) = crate::sealed_cache::cache().counts();
    let total = hits.saturating_add(misses);
    json!({
        "hits": hits,
        "misses": misses,
        "hit_ratio_percent": hits
            .saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0),
    })
}

/// The full admin stats document (cloud-plan.md §9): uptime, version,
/// route aggregates, the budget block (month spend vs the $25/month cap,
/// percent used, the stories-awaiting-gist backlog, fallback rate), the
/// provider call/cost summary, cache hit ratio, asset count (0 in the
/// cloud), database size, last ingest, the job queue and the recent
/// reason-coded errors. Aggregate numbers only - no IP, no reader data,
/// no paths (the database is reported as a byte count, never a path).
pub(crate) fn admin_stats_json(
    conn: &Connection,
    entries: &[(String, String)],
    now_ts: i64,
    uptime_secs: u64,
) -> Value {
    let budget = crate::budget::budget_telemetry_json(conn, entries, now_ts);
    let (calls, prompt, completion) = provider_month_summary(conn, now_ts);
    let last_ingest: Option<i64> = conn
        .query_row("SELECT MAX(published) FROM stories", [], |r| {
            r.get::<_, Option<i64>>(0)
        })
        .unwrap_or(None);
    let assets: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
        .unwrap_or(0);
    let db_bytes = std::fs::metadata(crate::db_path()).map_or(0, |m| m.len());
    let recent_errors: Vec<Value> = recent_errors(20)
        .into_iter()
        .map(|(ts, code)| json!({"ts": ts, "code": code}))
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_secs": uptime_secs,
        "routes": routes_json(),
        "budget": budget,
        "provider": {
            "month_calls": calls,
            "month_prompt_tokens": prompt,
            "month_completion_tokens": completion,
            "models": provider_models_json(conn, now_ts),
        },
        "cache": cache_json(),
        "jobs": jobs_json(conn, now_ts),
        "assets": assets,
        "db_bytes": db_bytes,
        "last_ingest": last_ingest,
        "recent_errors": recent_errors,
    })
}

/// Readiness (cloud-plan.md §3.5: the admin plane carries the full
/// readiness, the public `/healthz` stays minimal): the database answers,
/// no lease is stuck past expiry and the job queue is not backed up.
/// `ok` is true only when all three hold; the body names the failed
/// checks so an operator sees why.
pub(crate) fn readyz_json(conn: &Connection, now_ts: i64) -> (bool, Value) {
    let db = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |_| Ok(()))
        .is_ok();
    let stuck: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='leased' AND lease_until < ?1",
            params![now_ts - 120],
            |r| r.get(0),
        )
        .unwrap_or(-1);
    let leases = stuck == 0;
    let queued: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE status='queued'", [], |r| {
            r.get(0)
        })
        .unwrap_or(i64::MAX);
    let queue = queued <= READY_QUEUE_MAX;
    let ok = db && leases && queue;
    (
        ok,
        json!({
            "ok": ok,
            "checks": {"db": db, "leases": leases, "queue": queue},
        }),
    )
}

/// One Prometheus gauge sample with its HELP/TYPE preamble.
fn gauge(out: &mut String, name: &str, help: &str, value: impl std::fmt::Display) {
    use std::fmt::Write as _;
    let _ = writeln!(
        out,
        "# HELP {name} {help}\n# TYPE {name} gauge\n{name} {value}"
    );
}

/// Route counters, labels escaped. Labels are already aggregate route
/// labels (story ids collapsed), never queries or reader data.
fn gauge_routes(out: &mut String, routes: &[Value]) {
    use std::fmt::Write as _;
    let _ = writeln!(
        out,
        "# HELP rainbow_routes_requests_total Requests served per route (aggregate; story ids collapsed).\n# TYPE rainbow_routes_requests_total counter"
    );
    for route in routes {
        let label = route["route"]
            .as_str()
            .unwrap_or("")
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let _ = writeln!(
            out,
            "rainbow_routes_requests_total{{route=\"{label}\"}} {}",
            route["requests"].as_u64().unwrap_or(0)
        );
    }
}

/// The budget block: spend vs cap, percent used and the backlog/fallback
/// numbers the owner watches (cloud-plan.md §9).
fn gauge_budget(out: &mut String, budget: &Value) {
    let usd = |key: &str| {
        budget[key]
            .as_f64()
            .map_or_else(|| "0".to_string(), |f| f.to_string())
    };
    gauge(
        out,
        "rainbow_budget_month_spend_usd",
        "month-to-date model spend in USD",
        usd("month_spend_usd"),
    );
    gauge(
        out,
        "rainbow_budget_monthly_cap_usd",
        "the monthly spend cap in USD",
        usd("monthly_cap_usd"),
    );
    gauge(
        out,
        "rainbow_budget_percent_used",
        "percent of the monthly cap used",
        usd("percent_used"),
    );
    gauge(
        out,
        "rainbow_gist_backlog",
        "stories awaiting a model gist",
        budget["gist_backlog"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_gists_total",
        "stored gists",
        budget["gists_total"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_gists_extractive_total",
        "gists written by the extractive fallback",
        budget["gists_extractive"].as_i64().unwrap_or(0),
    );
}

/// The job queue and the sealed-cache counters.
fn gauge_ops(out: &mut String, jobs: &Value, cache: &Value) {
    gauge(
        out,
        "rainbow_jobs_queued",
        "queued jobs",
        jobs["queued"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_jobs_leased",
        "leased jobs",
        jobs["leased"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_jobs_stuck_leases",
        "leases stuck past expiry",
        jobs["stuck_leases"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_jobs_failed_24h",
        "job failures in the last 24h",
        jobs["failed_24h"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_cache_hits_total",
        "cacheable requests served from the sealed cache",
        cache["hits"].as_u64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_cache_misses_total",
        "cacheable requests rendered fresh",
        cache["misses"].as_u64().unwrap_or(0),
    );
}

/// Host-shape numbers: assets (0 in the cloud), database size and the
/// provider call count.
fn gauge_host(out: &mut String, stats: &Value) {
    gauge(
        out,
        "rainbow_assets",
        "stored assets (0 in the cloud)",
        stats["assets"].as_i64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_db_bytes",
        "database file size in bytes",
        stats["db_bytes"].as_u64().unwrap_or(0),
    );
    gauge(
        out,
        "rainbow_provider_month_calls_total",
        "provider summary calls this month",
        stats["provider"]["month_calls"].as_i64().unwrap_or(0),
    );
}

/// The optional `/admin/metrics` Prometheus text (cloud-plan.md §3.5):
/// the same aggregate numbers as the stats JSON, scrapeable. Route
/// labels are escaped; nothing reader-side ever reaches the text.
pub(crate) fn metrics_text(
    conn: &Connection,
    entries: &[(String, String)],
    now_ts: i64,
    uptime_secs: u64,
) -> String {
    let stats = admin_stats_json(conn, entries, now_ts, uptime_secs);
    let mut out = String::new();
    gauge(
        &mut out,
        "rainbow_uptime_seconds",
        "seconds since process start",
        uptime_secs,
    );
    if let Some(routes) = stats["routes"].as_array() {
        gauge_routes(&mut out, routes);
    }
    gauge_budget(&mut out, &stats["budget"]);
    gauge_ops(&mut out, &stats["jobs"], &stats["cache"]);
    gauge_host(&mut out, &stats);
    out
}

// ---- the loopback listener ----

/// The admin response writer: `Cache-Control: no-store` always (stats are
/// a live snapshot), `Content-Length` set, body skipped for HEAD. No
/// access log exists anywhere on this surface (cloud-plan.md §4: no IP
/// logging), and the token is never part of any response or log line.
fn admin_respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &str, head_only: bool) {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nCache-Control: no-store\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len(),
        reason = crate::status_reason(status),
    );
    let _ = stream.write_all(header.as_bytes());
    if head_only {
        return;
    }
    let _ = stream.write_all(body.as_bytes());
}

// The owned token crosses the thread boundary (the listener loop clones
// it per connection), so it is taken by value even though only a borrow
// is used here.
#[allow(clippy::needless_pass_by_value)]
fn handle_admin_connection(stream: &mut TcpStream, started: Instant, token: Option<String>) {
    let (method, target, _body, headers) = match crate::parse_request(stream) {
        Ok(Some(v)) => v,
        Ok(None) => return,
        Err(()) => {
            admin_respond(
                stream,
                400,
                "text/plain; charset=utf-8",
                "bad request",
                false,
            );
            return;
        }
    };
    // The admin plane is read-only too: GET and HEAD only.
    if method != "GET" && method != "HEAD" {
        admin_respond(
            stream,
            405,
            "text/plain; charset=utf-8",
            "method not allowed",
            false,
        );
        return;
    }
    let head_only = method == "HEAD";
    // Auth before routing: an unauthorised peer learns nothing, not even
    // which admin paths exist.
    if !token_ok(&headers, token.as_deref()) {
        admin_respond(
            stream,
            401,
            "application/json; charset=utf-8",
            &json!({"error": "unauthorized"}).to_string(),
            head_only,
        );
        return;
    }
    let path = target.split('?').next().unwrap_or("/");
    let conn = open_db();
    let entries = config_entries();
    let now_ts = now();
    match path {
        "/admin/stats" => {
            let body =
                admin_stats_json(&conn, &entries, now_ts, started.elapsed().as_secs()).to_string();
            admin_respond(
                stream,
                200,
                "application/json; charset=utf-8",
                &body,
                head_only,
            );
        }
        "/admin/readyz" => {
            let (ok, body) = readyz_json(&conn, now_ts);
            let status = if ok { 200 } else { 503 };
            admin_respond(
                stream,
                status,
                "application/json; charset=utf-8",
                &body.to_string(),
                head_only,
            );
        }
        "/admin/metrics" => {
            let body = metrics_text(&conn, &entries, now_ts, started.elapsed().as_secs());
            admin_respond(
                stream,
                200,
                "text/plain; version=0.0.4; charset=utf-8",
                &body,
                head_only,
            );
        }
        _ => admin_respond(
            stream,
            404,
            "application/json; charset=utf-8",
            &json!({"error": "not found"}).to_string(),
            head_only,
        ),
    }
}

/// The admin listener: binds loopback only, serves until the shared stop
/// flag flips (graceful shutdown like the public loop). A bind failure
/// (port taken) is reported on stderr and the public feed keeps serving;
/// the journal shows the admin plane down, which C13's unit restarts on.
pub(crate) fn serve_admin(port: u16, started: Instant, stop: &Arc<AtomicBool>) {
    let bind = admin_bind_addr(port);
    // C11: the failure is a reason-coded JSON event; the io error text
    // (which could name an address) never reaches the log. The public feed
    // keeps serving either way.
    let Ok(listener) = TcpListener::bind(&bind) else {
        crate::cloud_logs::note_event(
            crate::cloud_logs::LEVEL_ERROR,
            "admin_bind_failed",
            "admin_bind_failed",
        );
        return;
    };
    // C11: the listen event carries the port only - never the bind address.
    crate::cloud_logs::emit(&crate::cloud_logs::LogEvent {
        level: crate::cloud_logs::LEVEL_INFO,
        event: "admin_listen",
        port: Some(port),
        ..Default::default()
    });
    if listener.set_nonblocking(true).is_err() {
        crate::cloud_logs::note_event(
            crate::cloud_logs::LEVEL_ERROR,
            "admin_nonblocking_failed",
            "admin_nonblocking_failed",
        );
        return;
    }
    let token = admin_token();
    while !stop.load(Ordering::SeqCst) {
        let Ok((mut s, _addr)) = listener.accept() else {
            // WouldBlock (nothing pending) or a transient error: retry.
            std::thread::sleep(std::time::Duration::from_millis(50));
            continue;
        };
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
        let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(10)));
        let _ = s.set_nodelay(true);
        let token = token.clone();
        std::thread::spawn(move || handle_admin_connection(&mut s, started, token));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params as sql_params;

    fn c10_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(rainbow_store::SCHEMA).unwrap();
        conn
    }

    #[test]
    fn c10_admin_bind_addr_is_always_loopback() {
        // The hard rule: the admin listener can never bind 0.0.0.0 or any
        // other address - the bind string is built here and nowhere else.
        for port in [1u16, 8183, 65_535] {
            let addr = admin_bind_addr(port);
            assert_eq!(addr, format!("127.0.0.1:{port}"));
            assert!(!addr.contains("0.0.0.0"), "never wildcard: {addr}");
        }
        assert_eq!(admin_port(&[]), DEFAULT_ADMIN_PORT);
        let (entries, _) = rainbow_config::parse_config("[cloud]\nadmin_port = \"9100\"\n");
        assert_eq!(admin_port(&entries), 9100);
        // A malformed knob falls back to the plan default, never to a
        // surprise address.
        let (entries, _) = rainbow_config::parse_config("[cloud]\nadmin_port = \"0\"\n");
        assert_eq!(admin_port(&entries), DEFAULT_ADMIN_PORT);
    }

    #[test]
    fn c10_ring_code_keeps_stable_codes_only() {
        for code in [
            "budget_exhausted",
            "budget_near_limit",
            "missing_api_key",
            "robots_tdm_disallow:SomeBot",
            "content_signal_unclear",
            "ai_optout_domain",
        ] {
            assert_eq!(ring_code(code), code);
        }
        // Anything URL-shaped, free text, oversized or address-shaped is
        // replaced: the ring can never carry an IP, a query or a body.
        for raw in [
            "https://example.com/story/1",
            "HTTP 500",
            "192.0.2.1:8181",
            "fetch error: connection refused to 203.0.113.9",
            "",
            &"x".repeat(65),
        ] {
            assert_eq!(ring_code(raw), "other", "{raw}");
        }
    }

    #[test]
    fn c10_token_gate_is_optional_and_constant_time() {
        let mut headers = HashMap::new();
        // No token configured: the loopback bind is the gate.
        assert!(token_ok(&headers, None));
        headers.insert(
            "x-rainbow-admin-token".to_string(),
            "correct-token".to_string(),
        );
        assert!(token_ok(&headers, Some("correct-token")));
        assert!(!token_ok(&headers, Some("wrong-token")));
        assert!(!token_ok(&headers, Some("")));
        let empty = HashMap::new();
        assert!(!token_ok(&empty, Some("correct-token")));
        // The compare itself: equal, differing, different lengths.
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    /// A home-shaped snapshot: one month-old usage row at 84% of the $25
    /// cap and one story awaiting a model gist.
    fn c10_seeded() -> (Connection, i64) {
        let conn = c10_conn();
        let now_ts = now();
        conn.execute(
            "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',1200,80,21.0,?1)",
            sql_params![now_ts],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,topic,body,significance,revision,published,created) VALUES('https://example.invalid/c10','T','C10 Test Wire','world',?1,5,1,?2,?2)",
            sql_params!["x".repeat(200), now_ts],
        )
        .unwrap();
        (conn, now_ts)
    }

    #[test]
    fn c10_admin_stats_json_has_the_owner_numbers() {
        let (conn, now_ts) = c10_seeded();
        let (entries, _) = rainbow_config::parse_config("[model]\nsummary.daily_limit = \"500\"\n");
        let v = admin_stats_json(&conn, &entries, now_ts, 42);
        assert_eq!(v["version"], json!(env!("CARGO_PKG_VERSION")));
        assert_eq!(v["uptime_secs"], json!(42));
        // The owner numbers (cloud-plan.md §9): month spend vs the $25
        // cap, percent used and the stories-awaiting-gist backlog.
        assert_eq!(v["budget"]["month_spend_usd"], json!(21.0));
        assert_eq!(v["budget"]["monthly_cap_usd"], json!(25.0));
        assert_eq!(v["budget"]["percent_used"].as_f64(), Some(84.0));
        assert_eq!(v["budget"]["state"], json!("near_limit"));
        assert_eq!(v["budget"]["gist_backlog"], json!(1));
        assert_eq!(v["budget"]["daily_budget_limit"], json!(500));
        assert_eq!(v["provider"]["month_calls"], json!(1));
        assert_eq!(v["provider"]["models"][0]["model"], json!("m"));
        assert_eq!(v["assets"], json!(0), "the cloud serves no images");
        assert!(v["db_bytes"].is_number());
        assert_eq!(v["last_ingest"], json!(now_ts));
        assert!(v["routes"].is_array());
        assert!(v["cache"]["hit_ratio_percent"].is_number());
        assert_eq!(v["jobs"]["queued"], json!(0));
        assert!(v["recent_errors"].is_array());
        // The privacy rule: no address, no path, no reader data anywhere
        // in the serialized document.
        let text = v.to_string();
        for needle in [
            "127.0.0.1",
            "0.0.0.0",
            "sqlite",
            "/home",
            "example.invalid/c10",
        ] {
            assert!(!text.contains(needle), "stats carry {needle}");
        }
    }

    #[test]
    fn c10_readyz_flags_stuck_leases_and_a_backlog() {
        let conn = c10_conn();
        let now_ts = now();
        let (ok, v) = readyz_json(&conn, now_ts);
        assert!(ok, "a fresh database is ready: {v}");
        // A lease stuck past expiry (the worker died holding it): not ready.
        conn.execute(
            "INSERT INTO jobs(kind,payload,status,lease_owner,lease_until,created) VALUES('summary','1','leased','w',?1,?1)",
            sql_params![now_ts - 200],
        )
        .unwrap();
        let (ok, v) = readyz_json(&conn, now_ts);
        assert!(!ok && v["checks"]["leases"] == json!(false), "{v}");
        // A backlog past the readiness line: not ready, even with no
        // stuck lease.
        let conn2 = c10_conn();
        for i in 0..=READY_QUEUE_MAX {
            conn2.execute(
                "INSERT INTO jobs(kind,payload,status,created) VALUES('summary',?1,'queued',?2)",
                sql_params![i.to_string(), now_ts],
            )
            .unwrap();
        }
        let (ok, v) = readyz_json(&conn2, now_ts);
        assert!(!ok && v["checks"]["queue"] == json!(false), "{v}");
    }

    #[test]
    fn c10_metrics_text_carries_the_numbers_and_no_reader_data() {
        let (conn, now_ts) = c10_seeded();
        let (entries, _) = rainbow_config::parse_config("profile = \"cloud\"\n");
        let text = metrics_text(&conn, &entries, now_ts, 7);
        assert!(text.contains("rainbow_uptime_seconds 7"), "{text}");
        assert!(text.contains("rainbow_budget_month_spend_usd 21"), "{text}");
        assert!(text.contains("rainbow_budget_monthly_cap_usd 25"), "{text}");
        assert!(text.contains("rainbow_gist_backlog 1"), "{text}");
        assert!(text.contains("rainbow_assets 0"), "{text}");
        assert!(text.contains("# TYPE rainbow_uptime_seconds gauge"));
        for needle in ["127.0.0.1", "example.invalid", "sqlite"] {
            assert!(!text.contains(needle), "metrics carry {needle}");
        }
    }
}
