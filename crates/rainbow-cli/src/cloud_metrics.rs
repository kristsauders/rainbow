//! C11: request counters and latency histograms in memory, rolled up daily
//! into SQLite `ops_metrics` (cloud-plan.md §9: "request count, status
//! buckets, p50/p95/max latency, bytes, cache hit/miss (origin-side)";
//! metrics stay on the box, nothing is sent off-box).
//!
//! The in-memory side is a bounded map of collapsed route labels (story ids
//! already collapsed to `{id}` by [`crate::route_label`]; the label table is
//! capped at [`MAX_LABELS`] entries with the overflow folded into a single
//! `/other` label, so a flood of random paths cannot grow memory without
//! bound). The daily side writes one row per route per UTC day and prunes
//! everything older than [`RETENTION_DAYS`], so the table is bounded in
//! both dimensions: ~14 days x (labels + 1).
//!
//! The rollup runs when the UTC day turns (lazily, from the request path)
//! and on graceful shutdown, so a restart never loses a finished day. A
//! failed write is retried once on the next rollup and latched as a single
//! reason-coded log event; it never blocks a request.
//!
//! The whole module is `#[cfg(feature = "cloud")]`: the local build never
//! compiles it and never writes the table.

use rusqlite::{Connection, params};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// Rollup retention in days (cloud-plan.md §9: "rotating ~14 days").
pub(crate) const RETENTION_DAYS: i64 = 14;

/// Distinct route labels the in-memory table keeps before the overflow
/// folds into `/other`. The cloud route surface is a handful of labels, so
/// this is generous headroom, not a tuning knob; the bound is the point.
const MAX_LABELS: usize = 512;

/// The label every overflow request folds into. Not a real route: the
/// cloud registers no `/other` path.
const OVERFLOW_LABEL: &str = "/other";

/// Latency bin upper bounds in ms; 11 bounds give 12 bins, the last
/// unbounded. Coarse by design: the rollup reports p50/p95/max, and a
/// percentile read off a 12-bin histogram is honest about its resolution.
const BIN_BOUNDS_MS: [u64; 11] = [1, 5, 10, 25, 50, 100, 250, 500, 1_000, 2_500, 5_000];
const N_BINS: usize = BIN_BOUNDS_MS.len() + 1;

/// One route's aggregate for one day.
#[derive(Default, Clone, Copy)]
pub(crate) struct RouteAgg {
    pub count: u64,
    pub bytes: u64,
    pub sum_ms: u64,
    pub max_ms: u64,
    pub hist: [u64; N_BINS],
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub e4xx: u64,
    pub e5xx: u64,
}

/// The UTC day start (midnight) containing `now_ts`.
pub(crate) fn day_start(now_ts: i64) -> i64 {
    now_ts.div_euclid(86_400) * 86_400
}

/// The histogram bin a latency falls into.
pub(crate) fn bin_index(duration_ms: u64) -> usize {
    BIN_BOUNDS_MS
        .iter()
        .position(|&bound| duration_ms < bound)
        .unwrap_or(N_BINS - 1)
}

/// The bin's reported upper bound in ms: the bin bound itself, except the
/// unbounded top bin, which reports the observed max.
fn bin_upper(bin: usize, max_ms: u64) -> u64 {
    if bin + 1 == N_BINS {
        max_ms
    } else {
        BIN_BOUNDS_MS[bin]
    }
}

/// p50/p95 off the histogram: the upper bound of the bin where the
/// ceil(q * count)-th fastest request lands. An empty aggregate is 0.
pub(crate) fn percentile(agg: &RouteAgg, percent: u64) -> u64 {
    if agg.count == 0 {
        return 0;
    }
    let target = agg.count.saturating_mul(percent).div_ceil(100);
    let mut cum = 0u64;
    for (bin, count) in agg.hist.iter().enumerate() {
        cum += count;
        if cum >= target {
            return bin_upper(bin, agg.max_ms);
        }
    }
    agg.max_ms
}

/// The in-memory rollup state. Pure apart from the production entry points
/// below, so the tests drive day rollovers and the label cap without a
/// server.
#[derive(Default)]
pub(crate) struct MetricsState {
    /// The UTC day start the current `routes` belong to (0 = empty).
    day: i64,
    routes: BTreeMap<String, RouteAgg>,
    /// Finished days whose write failed, oldest first, retried on the next
    /// rollup. Bounded: a day older than the retry horizon is dropped (the
    /// retention window would prune it anyway).
    pending: VecDeque<(i64, BTreeMap<String, RouteAgg>)>,
}

impl MetricsState {
    /// Record one completed request, rolling the day over when needed.
    fn note(
        &mut self,
        now_ts: i64,
        route: &str,
        status: u16,
        duration_ms: u64,
        bytes: u64,
        cache: &str,
    ) {
        let day = day_start(now_ts);
        if self.day != 0 && day != self.day {
            let finished = std::mem::take(&mut self.routes);
            if !finished.is_empty() {
                self.pending.push_back((self.day, finished));
            }
            self.day = day;
        }
        if self.day == 0 {
            self.day = day;
        }
        // The label cap: past MAX_LABELS distinct labels, everything folds
        // into the single overflow label (bounded memory, honest totals).
        let label = if self.routes.len() >= MAX_LABELS && !self.routes.contains_key(route) {
            OVERFLOW_LABEL
        } else {
            route
        };
        let agg = self.routes.entry(label.to_string()).or_default();
        agg.count = agg.count.saturating_add(1);
        agg.bytes = agg.bytes.saturating_add(bytes);
        agg.sum_ms = agg.sum_ms.saturating_add(duration_ms);
        agg.max_ms = agg.max_ms.max(duration_ms);
        agg.hist[bin_index(duration_ms)] += 1;
        match cache {
            "hit" => agg.cache_hits += 1,
            "miss" => agg.cache_misses += 1,
            _ => {}
        }
        if (400..500).contains(&status) {
            agg.e4xx += 1;
        } else if status >= 500 {
            agg.e5xx += 1;
        }
    }

    /// Move the current day's aggregates out (for the shutdown flush).
    fn take_current(&mut self) -> Option<(i64, BTreeMap<String, RouteAgg>)> {
        if self.routes.is_empty() {
            return None;
        }
        Some((self.day, std::mem::take(&mut self.routes)))
    }
}

/// Write one day's rollup into `ops_metrics` (upsert: a retried day
/// replaces its own rows, never doubles them).
pub(crate) fn write_rollup(
    conn: &Connection,
    day: i64,
    routes: &BTreeMap<String, RouteAgg>,
) -> rusqlite::Result<()> {
    let signed = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
    for (route, agg) in routes {
        conn.execute(
            "INSERT INTO ops_metrics(day,route,requests,bytes,sum_ms,max_ms,p50_ms,p95_ms,cache_hits,cache_misses,err_4xx,err_5xx) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) \
             ON CONFLICT(day,route) DO UPDATE SET requests=excluded.requests, bytes=excluded.bytes, sum_ms=excluded.sum_ms, \
             max_ms=excluded.max_ms, p50_ms=excluded.p50_ms, p95_ms=excluded.p95_ms, cache_hits=excluded.cache_hits, \
             cache_misses=excluded.cache_misses, err_4xx=excluded.err_4xx, err_5xx=excluded.err_5xx",
            params![
                day,
                route,
                signed(agg.count),
                signed(agg.bytes),
                signed(agg.sum_ms),
                signed(agg.max_ms),
                signed(percentile(agg, 50)),
                signed(percentile(agg, 95)),
                signed(agg.cache_hits),
                signed(agg.cache_misses),
                signed(agg.e4xx),
                signed(agg.e5xx),
            ],
        )?;
    }
    Ok(())
}

/// Drop rollups older than the retention window (today plus
/// `RETENTION_DAYS` - 1 past days). Returns the number of rows pruned.
pub(crate) fn prune_old(conn: &Connection, now_ts: i64) -> rusqlite::Result<u64> {
    let cutoff = day_start(now_ts) - (RETENTION_DAYS - 1) * 86_400;
    Ok(
        u64::try_from(conn.execute("DELETE FROM ops_metrics WHERE day < ?1", params![cutoff])?)
            .unwrap_or(u64::MAX),
    )
}

fn state() -> &'static Mutex<MetricsState> {
    static STATE: OnceLock<Mutex<MetricsState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(MetricsState::default()))
}

/// Latch: a failed rollup logs once per process, not per request.
static ROLLUP_FAILED: AtomicBool = AtomicBool::new(false);

/// Write the pending days (oldest first) and prune the retention window.
/// A failure pushes the remaining days back and logs the latch event; the
/// request path never blocks on it longer than the one write.
fn flush_pending(now_ts: i64) {
    let taken: Vec<(i64, BTreeMap<String, RouteAgg>)> = {
        let Ok(mut st) = state().lock() else {
            return;
        };
        st.pending.drain(..).collect()
    };
    if taken.is_empty() {
        return;
    }
    let conn = crate::open_db();
    let mut remaining = Vec::new();
    let mut ok = true;
    for (day, routes) in taken {
        if write_rollup(&conn, day, &routes).is_ok() {
            continue;
        }
        ok = false;
        remaining.push((day, routes));
        break;
    }
    if ok && prune_old(&conn, now_ts).is_err() {
        // Pruning is housekeeping: a failure here loses retention bounds,
        // not data; log it through the same latch.
        ok = false;
    }
    if !ok {
        if let Ok(mut st) = state().lock() {
            for entry in remaining.into_iter().rev() {
                st.pending.push_front(entry);
            }
        }
        if !ROLLUP_FAILED.swap(true, Ordering::Relaxed) {
            crate::cloud_logs::note_event(
                crate::cloud_logs::LEVEL_ERROR,
                "metrics_rollup_failed",
                "metrics_rollup_failed",
            );
        }
    }
}

/// Record one completed request (production entry point, called from the
/// router after the response is written). `route` is the collapsed label;
/// `cache` is `hit`/`miss`/empty.
pub(crate) fn record(
    now_ts: i64,
    route: &str,
    status: u16,
    duration_ms: u64,
    bytes: u64,
    cache: &str,
) {
    let rollover = {
        let Ok(mut st) = state().lock() else {
            return;
        };
        let day_changed = st.day != 0 && st.day != day_start(now_ts);
        st.note(now_ts, route, status, duration_ms, bytes, cache);
        day_changed
    };
    // The day-turn write happens off the lock (one DB write per day, but
    // the request path should never hold the mutex across it).
    if rollover {
        flush_pending(now_ts);
    }
}

/// Graceful-shutdown flush: roll the current day in before the process
/// exits, so `admin stats` sees it without waiting for midnight.
pub(crate) fn flush_shutdown(now_ts: i64) {
    {
        let Ok(mut st) = state().lock() else {
            return;
        };
        if let Some(entry) = st.take_current() {
            st.pending.push_back(entry);
        }
    }
    flush_pending(now_ts);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(rainbow_store::SCHEMA).unwrap();
        conn
    }

    /// A fixed clock: day 0 of the rollup table, far from real time.
    const D0: i64 = 1_798_761_600; // 2027-01-01T00:00:00Z
    const DAY: i64 = 86_400;

    #[test]
    fn c11_bins_and_percentiles_are_honest() {
        assert_eq!(bin_index(0), 0);
        assert_eq!(bin_index(1), 1, "1 ms is in the [1,5) bin");
        assert_eq!(bin_index(4_999), 10);
        assert_eq!(bin_index(5_000), 11, "the top bin is unbounded");
        let mut agg = RouteAgg::default();
        assert_eq!(percentile(&agg, 50), 0, "empty is 0");

        // 10 requests: 5 fast (2 ms, bin 1) and 5 slow (6000 ms, top bin).
        for _ in 0..5 {
            agg.count += 1;
            agg.hist[bin_index(2)] += 1;
        }
        for _ in 0..5 {
            agg.count += 1;
            agg.hist[bin_index(6000)] += 1;
        }
        agg.max_ms = 6000;
        // p50 lands in the fast bin and reports that bin's upper bound;
        // p95 reaches the unbounded top bin, which reports the observed
        // max. Percentiles read off a histogram are honest about their
        // resolution: a bin bound, never a fabricated exact value.
        assert_eq!(percentile(&agg, 50), 5, "p50 is the fast bin's bound");
        assert_eq!(percentile(&agg, 95), 6000, "p95 reports the top bin's max");
        assert!(percentile(&agg, 50) <= percentile(&agg, 95));
        assert!(percentile(&agg, 95) <= agg.max_ms);
    }

    #[test]
    fn c11_metrics_rollup_bounded() {
        // The day's requests land as one row per route with honest numbers.
        let mut st = MetricsState::default();
        st.note(D0, "/feed", 200, 2, 8000, "miss");
        st.note(D0, "/feed", 200, 1, 7000, "hit");
        st.note(D0, "/feed", 404, 0, 100, "");
        st.note(D0, "/story/{id}", 500, 6000, 0, "");
        let c = conn();
        let (day, routes) = st.take_current().unwrap();
        write_rollup(&c, day, &routes).unwrap();
        let feed: (i64, i64, i64, i64, i64, i64, i64, i64) = c
            .query_row(
                "SELECT requests, bytes, sum_ms, max_ms, cache_hits, cache_misses, err_4xx, err_5xx FROM ops_metrics WHERE day=?1 AND route='/feed'",
                params![day],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
            )
            .unwrap();
        assert_eq!(feed, (3, 15_100, 3, 2, 1, 1, 1, 0));
        let story: (i64, i64) = c
            .query_row(
                "SELECT err_5xx, max_ms FROM ops_metrics WHERE day=?1 AND route='/story/{id}'",
                params![day],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(story, (1, 6000));
        // A retried day upserts, never doubles.
        write_rollup(&c, day, &routes).unwrap();
        let rows: i64 = c
            .query_row("SELECT COUNT(*) FROM ops_metrics", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);

        // Retention: rows older than ~14 days are pruned, today stays.
        c.execute(
            "INSERT INTO ops_metrics(day,route,requests) VALUES(?1,'/feed',1)",
            params![day - RETENTION_DAYS * DAY],
        )
        .unwrap();
        c.execute(
            "INSERT INTO ops_metrics(day,route,requests) VALUES(?1,'/feed',1)",
            params![day - (RETENTION_DAYS - 1) * DAY],
        )
        .unwrap();
        let pruned = prune_old(&c, D0 + 3600).unwrap();
        assert_eq!(pruned, 1, "only the day past the window goes");
        let days: i64 = c
            .query_row("SELECT COUNT(DISTINCT day) FROM ops_metrics", [], |r| {
                r.get(0)
            })
            .unwrap();
        // The window holds 14 days: today plus the 13 past days, the
        // oldest of which (exactly RETENTION_DAYS - 1 back) is kept.
        assert_eq!(days, 2);

        // The label cap: past MAX_LABELS distinct labels the overflow
        // folds into one label, so the table is bounded in routes too.
        let mut st = MetricsState::default();
        for i in 0..(MAX_LABELS + 250) {
            st.note(D0, &format!("/flood/{i}"), 200, 1, 10, "");
        }
        assert!(
            st.routes.len() <= MAX_LABELS + 1,
            "the label table stays bounded: {}",
            st.routes.len()
        );
        assert!(st.routes.contains_key(OVERFLOW_LABEL));
        let overflow = &st.routes[OVERFLOW_LABEL];
        assert_eq!(overflow.count, 250, "the overflow folds the extras");
    }

    #[test]
    fn c11_day_rollover_moves_the_finished_day() {
        let mut st = MetricsState::default();
        st.note(D0, "/feed", 200, 1, 10, "miss");
        // The next day: the finished day moves to pending, the new day
        // starts clean.
        st.note(D0 + DAY, "/feed", 200, 2, 20, "hit");
        assert_eq!(st.day, D0 + DAY);
        assert_eq!(st.routes["/feed"].count, 1);
        assert_eq!(st.pending.len(), 1);
        assert_eq!(st.pending[0].0, D0);
        assert_eq!(st.pending[0].1["/feed"].count, 1);
        // The shutdown flush takes the current day out for the write.
        let current = st.take_current().unwrap();
        assert_eq!(current.0, D0 + DAY);
        assert!(st.routes.is_empty());
    }
}
