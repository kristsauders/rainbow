//! C08: the sealed render cache and the CDN cache-header contract
//! (cloud-plan.md §3.2, docs/build/cloud-work.md C08).
//!
//! The cloud feed is public and anonymous, so every visitor in a window
//! must get the exact same bytes: each feed page is rendered once per
//! window into a bounded in-memory cache keyed by window index plus a
//! data fingerprint, relative times are rendered from the window's
//! render clock (never the request clock), and the cached bytes go out
//! with a strong `ETag` and `Cache-Control: public, max-age=<window>,
//! stale-while-revalidate=<2*window>`. A matching `If-None-Match`
//! becomes a 304; compression is left to the edge (no double compress).
//!
//! What is never cached: `/search`, `/healthz`, the admin surface and
//! every non-cloud-build route (the cache is compiled out of the local
//! build entirely - local sealed semantics are unchanged). No response
//! here sets a cookie. Story pages are sealed only in the post-discard
//! state (C06 follow-up): the current-revision gist is stored and the
//! full body is cleared, so sealed bytes can never carry a pre-gist
//! body snapshot. An unsealed story page renders fresh, uncached, with
//! the default `no-cache` headers.
//!
//! The cache is an LRU capped at [`MAX_ENTRIES`] and clears on window
//! rollover, so a window change (or a data change, which rotates the
//! fingerprint in the key) refreshes every page without an explicit
//! purge; the edge TTL is the window, so the CDN follows the same
//! rotation.

use crate::{Connection, Story, config_entries, now};
use rainbow_config::config_value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Bounded in-memory cap (LRU): the feed, the topic feeds in wide use
/// and the hottest story pages fit many times over; beyond this the
/// least recently used page is dropped and re-renders on next request.
pub(crate) const MAX_ENTRIES: usize = 64;

/// Plan default window (cloud-plan.md §3.2) when `cloud.cache_window_secs`
/// is absent or malformed; C07's posture check refuses malformed values
/// at validate/startup, so this only guards the read path.
pub(crate) const DEFAULT_WINDOW_SECS: i64 = 300;

/// The `cloud.cache_window_secs` knob (C07 template pins 300), clamped
/// to a positive integer.
pub(crate) fn window_secs(entries: &[(String, String)]) -> i64 {
    config_value(entries, "cloud.cache_window_secs")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_WINDOW_SECS)
}

/// One sealed-render window: the index rotates every `secs`, and every
/// relative time on a page sealed in this window is rendered from
/// `clock` (the window's render clock), so all bytes in the window are
/// identical and monotonic in age.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct SealedWindow {
    pub(crate) secs: i64,
    pub(crate) index: i64,
    pub(crate) clock: i64,
}

/// Pure clock seam (W01-style): window index/clock for a timestamp.
pub(crate) fn window_for(now_ts: i64, secs: i64) -> SealedWindow {
    let index = now_ts.div_euclid(secs);
    SealedWindow {
        secs,
        index,
        clock: index.saturating_mul(secs),
    }
}

impl SealedWindow {
    pub(crate) fn current() -> Self {
        window_for(now(), window_secs(&config_entries()))
    }
}

/// A cacheable request: the key its bytes are stored under and the
/// window they belong to.
pub(crate) struct SealedPlan {
    pub(crate) key: String,
    pub(crate) window: SealedWindow,
}

/// Aggregate fingerprint of everything the feed and topics pages render:
/// the story rows (count, newest id, revision churn) and the gist rows
/// (count, newest row). Any ingest, revision bump, gist commit or the
/// C06 discard changes it, so the sealed key changes and the page
/// re-renders - that is the "refresh on new ingest" path. When the
/// query cannot run, the fingerprint is unique per call so the page
/// renders fresh instead of being served from a stale key (fail open).
pub(crate) fn feed_fingerprint(conn: &Connection) -> String {
    static UNSTABLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    conn.query_row(
        "SELECT (SELECT COUNT(*) FROM stories) || '|' ||
                (SELECT COALESCE(MAX(id),0) FROM stories) || '|' ||
                (SELECT COALESCE(SUM(revision),0) FROM stories) || '|' ||
                (SELECT COUNT(*) FROM story_summaries) || '|' ||
                (SELECT COALESCE(MAX(rowid),0) FROM story_summaries)",
        [],
        |r| r.get::<_, String>(0),
    )
    .unwrap_or_else(|_| {
        format!(
            "unstable|{}|{}",
            now(),
            UNSTABLE.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        )
    })
}

/// C08 seal rule (C06 follow-up): a story page is sealable only in the
/// post-discard state - the current-revision gist is stored and the full
/// body is cleared - so sealed bytes can never carry a pre-gist body
/// snapshot. Returns the per-story fingerprint (plan §3.2: "cached per
/// story revision") or None while the story is not sealed; the story
/// page then renders fresh, uncached, under the default no-cache.
pub(crate) fn story_fingerprint(conn: &Connection, s: &Story) -> Option<String> {
    if !s.body.is_empty() {
        return None;
    }
    let gist: String = conn
        .query_row(
            "SELECT body FROM story_summaries WHERE story_id=?1 AND revision=?2",
            rusqlite::params![s.id, s.revision],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|g| !g.trim().is_empty())?;
    // Everything the cloud story page renders, hashed together: a title,
    // source, topic, publish-time or gist change rotates the key even
    // when the aggregate story counts do not move.
    Some(crate::auth::sha256_hex(&format!(
        "{}|{}|{}|{}|{}|{}|{}",
        s.id, s.revision, s.published, s.title, s.source, s.topic, gist
    )))
}

/// Plan for a feed page (`/`, `/feed`, incl. `?topic=`/`?page=`). The
/// `?refresh=` and `?anchor=` params mutate or redirect the visit and
/// are never cached; everything else keys on the target (so `/` and
/// `/feed` share one entry), the window and the feed fingerprint.
pub(crate) fn plan_feed(
    conn: &Connection,
    target: &str,
    path: &str,
    params: &HashMap<String, String>,
) -> Option<SealedPlan> {
    if params.contains_key("refresh") || params.contains_key("anchor") {
        return None;
    }
    let window = SealedWindow::current();
    let route = if path == "/" { "/feed" } else { path };
    let query = target.split_once('?').map_or("", |(_, q)| q);
    Some(SealedPlan {
        key: format!(
            "{route}?{query}|{}|{}",
            window.index,
            feed_fingerprint(conn)
        ),
        window,
    })
}

/// Plan for the topics page (every story card; no visit state). Always
/// cacheable: the key carries the window and the feed fingerprint.
pub(crate) fn plan_topics(conn: &Connection) -> SealedPlan {
    let window = SealedWindow::current();
    SealedPlan {
        key: format!("/topics|{}|{}", window.index, feed_fingerprint(conn)),
        window,
    }
}

/// Plan for a story page. None while the story is not sealed (see
/// [`story_fingerprint`]); the key carries the story id, the window and
/// the per-story fingerprint.
pub(crate) fn plan_story(conn: &Connection, s: &Story) -> Option<SealedPlan> {
    let fingerprint = story_fingerprint(conn, s)?;
    let window = SealedWindow::current();
    Some(SealedPlan {
        key: format!("/story/{}|{}|{}", s.id, window.index, fingerprint),
        window,
    })
}

/// Plan for the static text pages (`/about`, `/privacy`, C12): no time
/// content, cached per window like the plan's CDN rules say (cache
/// `/about`). The key carries the route so the two pages never share an
/// entry.
pub(crate) fn plan_static(route: &str) -> SealedPlan {
    let window = SealedWindow::current();
    SealedPlan {
        key: format!("{route}|{}|static", window.index),
        window,
    }
}

struct SealedEntry {
    body: Arc<str>,
    etag: String,
    window: i64,
    seq: u64,
}

#[derive(Default)]
struct Inner {
    entries: HashMap<String, SealedEntry>,
    window: Option<i64>,
    next_seq: u64,
    // C10: aggregate cache telemetry for the admin stats (hit ratio).
    // Counters only - no keys, no request data.
    hits: u64,
    misses: u64,
}

/// The bounded LRU itself. One process-wide instance; a window rollover
/// clears it (only the current window's entries can ever be served
/// again), and beyond [`MAX_ENTRIES`] the least recently used page is
/// evicted.
#[derive(Default)]
pub(crate) struct SealedCache(Mutex<Inner>);

impl SealedCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The exact bytes and `ETag` for `key`, only if they were sealed in
    /// `window`. A stale-window or unknown key is a miss (the stale
    /// entry is dropped).
    pub(crate) fn get(&self, key: &str, window: i64) -> Option<(Arc<str>, String)> {
        let mut inner = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // C10: hit/miss counters for the admin stats. The owned clone
        // ends the borrow first, so the counters can move in the same
        // critical section.
        let found = inner
            .entries
            .get(key)
            .filter(|e| e.window == window)
            .map(|e| (e.body.clone(), e.etag.clone()));
        let Some((body, etag)) = found else {
            inner.misses += 1;
            inner.entries.remove(key);
            return None;
        };
        inner.hits += 1;
        // LRU touch: a fresh sequence moves the entry to the back of
        // the eviction order.
        inner.next_seq += 1;
        let seq = inner.next_seq;
        if let Some(slot) = inner.entries.get_mut(key) {
            slot.seq = seq;
        }
        Some((body, etag))
    }

    /// Seal `body` (with its strong `ETag`) under `key` for `window`,
    /// clearing any older window first and evicting the least recently
    /// used entry when the cap is passed.
    pub(crate) fn put(&self, key: &str, window: i64, body: Arc<str>, etag: String) {
        let mut inner = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Clear on window rollover (C08 card): entries from an older
        // window can never be served again - the key carries the window
        // index - so they go now rather than waiting for the LRU.
        if inner.window != Some(window) {
            inner.entries.retain(|_, e| e.window == window);
            inner.window = Some(window);
        }
        inner.next_seq += 1;
        let seq = inner.next_seq;
        inner.entries.insert(
            key.to_string(),
            SealedEntry {
                body,
                etag,
                window,
                seq,
            },
        );
        while inner.entries.len() > MAX_ENTRIES
            && let Some(oldest) = inner
                .entries
                .iter()
                .min_by_key(|(_, e)| e.seq)
                .map(|(k, _)| k.clone())
        {
            inner.entries.remove(&oldest);
        }
    }

    /// C10 telemetry: cumulative hits and misses over cacheable
    /// requests (a miss is any cacheable request not served from the
    /// sealed cache). Counters only - the keys never leave this module.
    pub(crate) fn counts(&self) -> (u64, u64) {
        let inner = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (inner.hits, inner.misses)
    }

    /// Test seam: entries currently held.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entries
            .len()
    }

    /// Test seam: whether `key` is held for `window` (no LRU touch).
    #[cfg(test)]
    pub(crate) fn has(&self, key: &str, window: i64) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entries
            .get(key)
            .is_some_and(|e| e.window == window)
    }
}

static SEALED: OnceLock<SealedCache> = OnceLock::new();

/// The process-wide sealed cache.
pub(crate) fn cache() -> &'static SealedCache {
    SEALED.get_or_init(SealedCache::new)
}

/// The strong `ETag` for sealed bytes: the SHA-256 of the exact bytes
/// served, quoted per HTTP semantics (plan §3.2: the `ETag` is the
/// strong hash of the bytes).
pub(crate) fn etag_for(body: &str) -> String {
    format!("\"{}\"", crate::auth::sha256_hex(body))
}

/// Whether an `If-None-Match` header value matches `etag` (a list of
/// candidates, or the `*` wildcard).
pub(crate) fn if_none_match_matches(header: &str, etag: &str) -> bool {
    header == "*" || header.split(',').any(|candidate| candidate.trim() == etag)
}
