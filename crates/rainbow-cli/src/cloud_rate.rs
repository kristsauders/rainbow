//! C09: the origin-side rate limits for the read-only public surface
//! (cloud-plan.md §4: "in-memory rate limiting only; no access log of
//! IPs"). One in-memory token bucket per client, two allowances:
//!
//! - `/search` (the only uncached dynamic route) gets the tighter
//!   [`search_rate_per_min`] bucket;
//! - every other route gets the generous [`global_rate_per_min`]
//!   catch-all, the backstop for anything else abusable (unsealed story
//!   pages, `?refresh=`, floods of 404s).
//!
//! The client key is the peer address, or the first `X-Forwarded-For`
//! entry **only** when `cloud.trust_forwarded_for` is on - the chosen
//! edge is Azure Front Door Standard (owner decision 2027-01-01) and the
//! origin's NSG admits nothing else (C16), so the only sender of
//! forwarded headers is the edge itself. Addresses live in memory as map
//! keys only: never logged, never persisted, never sent anywhere
//! (cloud-plan.md §4/§9). The buckets are bounded like the sealed cache:
//! past [`MAX_TRACKED_CLIENTS`] the oldest entry is evicted.
//!
//! The whole module is `#[cfg(feature = "cloud")]`; the local build keeps
//! its existing per-peer windows for pairing/ask/research untouched.

use crate::config_entries;
use rainbow_config::config_value;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// Default `/search` allowance: requests per minute per client.
pub(crate) const DEFAULT_SEARCH_RATE_PER_MIN: u32 = 30;
/// Default catch-all allowance: requests per minute per client.
pub(crate) const DEFAULT_GLOBAL_RATE_PER_MIN: u32 = 600;
/// Upper bound on tracked clients; past it the oldest entry is evicted
/// (memory bounded like the sealed cache and the local `RateLimiter`).
pub(crate) const MAX_TRACKED_CLIENTS: usize = 4096;

/// Pure token-bucket step (unit-testable without a clock): refill from
/// `last` to `now` at `rate_per_sec` up to `capacity`, then spend one
/// unit when allowed. Returns `(tokens, last, allowed)`; the caller
/// stores the first two either way, so a refused request still advances
/// the refill clock (its elapsed time is not counted twice).
pub(crate) fn bucket_step(
    tokens: f64,
    last: f64,
    now: f64,
    rate_per_sec: f64,
    capacity: f64,
) -> (f64, f64, bool) {
    // A clock that jumped backwards refills nothing (elapsed clamps to 0).
    let elapsed = (now - last).max(0.0);
    let tokens = (tokens + elapsed * rate_per_sec).min(capacity);
    if tokens >= 1.0 {
        (tokens - 1.0, now, true)
    } else {
        (tokens, now, false)
    }
}

/// Per-client token buckets: `(tokens, last_refill_secs)` keyed by the
/// client address. One instance per allowance (search / global).
#[derive(Default)]
pub(crate) struct TokenBucket {
    entries: HashMap<IpAddr, (f64, f64)>,
}

impl TokenBucket {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Consume one unit for `key` at `now_secs` with an allowance of
    /// `rate_per_min` requests per minute (bucket capacity = one full
    /// minute of allowance). Returns false (without spending) when the
    /// bucket is empty. A brand-new client starts full.
    pub(crate) fn allow(&mut self, key: IpAddr, now_secs: f64, rate_per_min: u32) -> bool {
        let capacity = f64::from(rate_per_min.max(1));
        let rate_per_sec = capacity / 60.0;
        if self.entries.len() >= MAX_TRACKED_CLIENTS && !self.entries.contains_key(&key) {
            // Bound memory: drop the entry that refilled earliest.
            if let Some(oldest) = self
                .entries
                .iter()
                .min_by(|a, b| {
                    a.1.1
                        .partial_cmp(&b.1.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(k, _)| *k)
            {
                self.entries.remove(&oldest);
            }
        }
        let (tokens, last, allowed) = match self.entries.get(&key) {
            Some(&(t, l)) => bucket_step(t, l, now_secs, rate_per_sec, capacity),
            None => (capacity - 1.0, now_secs, true),
        };
        self.entries.insert(key, (tokens, last));
        allowed
    }

    /// Test seam: tracked clients (no touch, no spend).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

static GLOBAL_BUCKET: OnceLock<Mutex<TokenBucket>> = OnceLock::new();
static SEARCH_BUCKET: OnceLock<Mutex<TokenBucket>> = OnceLock::new();

fn global_bucket() -> &'static Mutex<TokenBucket> {
    GLOBAL_BUCKET.get_or_init(|| Mutex::new(TokenBucket::new()))
}

fn search_bucket() -> &'static Mutex<TokenBucket> {
    SEARCH_BUCKET.get_or_init(|| Mutex::new(TokenBucket::new()))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// C09: `cloud.trust_forwarded_for` - whether an edge-supplied
/// `X-Forwarded-For` is ever read as the client key. Default off: with
/// no edge configured, the peer address is the key and forwarded headers
/// are ignored entirely.
pub(crate) fn trust_forwarded_for() -> bool {
    config_value(&config_entries(), "cloud.trust_forwarded_for")
        .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "on"))
}

/// The `/search` allowance (`cloud.search_rate_limit`, default 30/min),
/// clamped to a positive integer like every other cloud knob.
pub(crate) fn search_rate_per_min() -> u32 {
    config_value(&config_entries(), "cloud.search_rate_limit")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_SEARCH_RATE_PER_MIN)
}

/// The catch-all allowance (`cloud.rate_limit_per_min`, default 600/min).
pub(crate) fn global_rate_per_min() -> u32 {
    config_value(&config_entries(), "cloud.rate_limit_per_min")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_GLOBAL_RATE_PER_MIN)
}

/// The rate-limit client key: the peer address, or the first
/// `X-Forwarded-For` entry when the edge trust switch is on and it parses
/// as an address. A missing peer falls back to loopback (the same
/// fail-safe as the local limiter). The address is a map key only - it is
/// never logged or persisted.
pub(crate) fn client_key(
    headers: &HashMap<String, String>,
    peer: Option<IpAddr>,
    trust_ff: bool,
) -> IpAddr {
    let fallback = peer.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    // C20 audit (2027-01-02, live finding): Azure Front Door APPENDS the
    // client socket IP to any inbound X-Forwarded-For header (MS docs:
    // "if there's an existing XFF header, Front Door appends the client
    // socket IP to it"). The FIRST entry is therefore client-controlled
    // and spoofable - rotating a made-up first entry bypassed the C09
    // /search bucket live. The LAST entry is the socket IP the edge
    // observed (and equals the sole entry when no header was sent).
    if trust_ff
        && let Some(last) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.rsplit(',').next())
        && let Ok(ip) = last.trim().parse::<IpAddr>()
    {
        return ip;
    }
    fallback
}

/// The catch-all bucket: every cloud request spends one unit (the
/// abusable-path backstop, cloud-plan.md §4).
pub(crate) fn allow_global(key: IpAddr) -> bool {
    lock(global_bucket()).allow(key, now_secs(), global_rate_per_min())
}

/// The `/search` bucket: the tighter allowance on the one uncached
/// dynamic route.
pub(crate) fn allow_search(key: IpAddr) -> bool {
    lock(search_bucket()).allow(key, now_secs(), search_rate_per_min())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c09_token_bucket_bursts_refills_and_stays_bounded() {
        // Pure step: refill to capacity, spend one unit, refuse when empty.
        let (tokens, last, allowed) = bucket_step(0.5, 10.0, 11.0, 1.0, 5.0);
        assert!(allowed && (tokens - 0.5).abs() < 1e-9 && (last - 11.0).abs() < 1e-9);
        let (tokens, last, allowed) = bucket_step(0.5, 10.0, 10.2, 1.0, 5.0);
        assert!(!allowed && (tokens - 0.7).abs() < 1e-9 && (last - 10.2).abs() < 1e-9);
        // A clock that jumped backwards refills nothing.
        let (_, _, allowed) = bucket_step(0.0, 10.0, 5.0, 1.0, 5.0);
        assert!(!allowed);
        // Capacity caps the refill: idle forever still holds one minute.
        let (tokens, _, _) = bucket_step(0.0, 0.0, 100_000.0, 1.0, 60.0);
        assert!((tokens - 59.0).abs() < 1e-9);

        // The struct: a new client bursts a full minute of allowance, is
        // then refused, and refills at rate/60 per second.
        let mut b = TokenBucket::new();
        let ip = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
        let t0 = 1_000_000.0;
        for i in 0..60 {
            assert!(b.allow(ip, t0, 60), "burst unit {i}");
        }
        assert!(!b.allow(ip, t0, 60), "empty after the burst");
        assert!(b.allow(ip, t0 + 1.0, 60), "one token back after 1 s");
        assert!(!b.allow(ip, t0 + 1.0, 60), "spent again");
        // Different clients have independent buckets.
        let other = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 2));
        assert!(b.allow(other, t0, 60), "a new client starts full");

        // Tracked clients stay bounded: past the cap the oldest evicts.
        let mut big = TokenBucket::new();
        for i in 0..=(MAX_TRACKED_CLIENTS + 1) {
            let ip = IpAddr::V4(std::net::Ipv4Addr::new(
                10,
                u8::try_from(i >> 8).unwrap_or(0),
                u8::try_from(i & 0xff).unwrap_or(0),
                7,
            ));
            assert!(big.allow(ip, t0, 60));
        }
        assert!(big.len() <= MAX_TRACKED_CLIENTS, "the bucket stays bounded");
    }

    #[test]
    fn c09_client_key_trusts_forwarded_only_when_configured() {
        let peer_ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9));
        let peer = Some(peer_ip);
        let mut headers = HashMap::new();
        headers.insert(
            "x-forwarded-for".to_string(),
            "198.51.100.7, 192.0.2.1".to_string(),
        );
        // Untrusted (the default): the peer is the key, the header ignored.
        assert_eq!(client_key(&headers, peer, false), peer_ip);
        // Trusted: the LAST entry (the socket IP the edge appended) is
        // the key. The first entry is client-controlled behind Azure
        // Front Door, which appends the socket IP to any inbound XFF.
        assert_eq!(
            client_key(&headers, peer, true),
            IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))
        );
        // A single entry (no client-supplied header) is still the key.
        let mut single = HashMap::new();
        single.insert("x-forwarded-for".to_string(), "198.51.100.7".to_string());
        assert_eq!(
            client_key(&single, peer, true),
            IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))
        );
        // A malformed header falls back to the peer, never to a guess.
        let mut bad = HashMap::new();
        bad.insert("x-forwarded-for".to_string(), "not-an-ip".to_string());
        assert_eq!(client_key(&bad, peer, true), peer_ip);
        // No peer and no usable header: the loopback fail-safe.
        assert_eq!(
            client_key(&bad, None, true),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
    }
}
