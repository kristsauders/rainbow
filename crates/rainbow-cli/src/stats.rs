//! Request telemetry (owner 2027-01-01): aggregate-only counters so
//! experiments on the live service can be judged with numbers. Route
//! labels come from `route_label`, which collapses story ids to `{id}`,
//! so no reader data, query strings or story ids are ever stored. The
//! snapshot feeds the `/stats` route; nothing here writes to the DB.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Default, Clone, Copy)]
pub(crate) struct RouteAgg {
    pub count: u64,
    pub sum_ms: u64,
    pub max_ms: u64,
}

struct State {
    started: Instant,
    routes: HashMap<String, RouteAgg>,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            started: Instant::now(),
            routes: HashMap::new(),
        })
    })
}

/// Record one completed request. Called from the `handle` wrapper after
/// the response has been written, so the latency includes serving.
pub(crate) fn record(route: &str, ms: u64) {
    if let Ok(mut s) = state().lock() {
        let e = s.routes.entry(route.to_string()).or_default();
        e.count = e.count.saturating_add(1);
        e.sum_ms = e.sum_ms.saturating_add(ms);
        e.max_ms = e.max_ms.max(ms);
    }
}

/// Uptime seconds plus every route's aggregate, busiest first.
pub(crate) fn snapshot() -> (u64, Vec<(String, RouteAgg)>) {
    match state().lock() {
        Ok(s) => {
            let mut routes: Vec<(String, RouteAgg)> =
                s.routes.iter().map(|(k, v)| (k.clone(), *v)).collect();
            routes.sort_by_key(|(_, v)| std::cmp::Reverse(v.count));
            (s.started.elapsed().as_secs(), routes)
        }
        Err(_) => (0, Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_accumulates_and_snapshot_sorts_by_count() {
        record("/stats-test-{id}", 10);
        record("/stats-test-{id}", 30);
        record("/feed", 5);
        let (uptime, routes) = snapshot();
        assert!(uptime < 3600, "uptime is sane: {uptime}");
        let feed = routes.iter().find(|(r, _)| r == "/feed");
        assert!(feed.is_some(), "feed route recorded");
        let (r, agg) = routes[0].clone();
        assert_eq!(agg.count, 2, "busiest route first: {r}");
        assert_eq!(agg.sum_ms, 40);
        assert_eq!(agg.max_ms, 30);
    }
}
