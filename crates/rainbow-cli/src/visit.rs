//! Visit/read/seen composition: fresh head, frozen visit pages, anchor
//! resolution. Split out of main.rs so the reading-memory rules live in one
//! small seam with their tests.

use super::{
    Connection, HashMap, PAGE_SIZE, Story, config_entries, dedupe_versions, feature_enabled,
    gravity_adjacent, load_stories_learned_lite,
};
use rusqlite::params;

/// Revision-aware read memory. A story is unseen again when its current
/// revision moves past the revision the reader last opened.
pub(crate) fn read_map(conn: &Connection) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT story_id, revision FROM reads")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
    {
        out.extend(rows.filter_map(Result::ok));
    }
    out
}

pub(crate) fn mark_read(conn: &Connection, story_id: i64, revision: i64, at: i64) -> bool {
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(?1,?2,?3) ON CONFLICT(story_id) DO UPDATE SET revision=excluded.revision,last_at=excluded.last_at",
        params![story_id, revision, at],
    )
    .is_ok()
}

pub(crate) fn is_read(reads: &HashMap<i64, i64>, s: &Story) -> bool {
    reads.get(&s.id).is_some_and(|r| *r >= s.revision)
}

pub(crate) fn changed_since_read(reads: &HashMap<i64, i64>, s: &Story) -> bool {
    reads.get(&s.id).is_some_and(|r| *r < s.revision)
}

pub(crate) fn seen_map(conn: &Connection) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT story_id, revision FROM seen")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
    {
        out.extend(rows.filter_map(Result::ok));
    }
    out
}

pub(crate) fn is_seen(seen: &HashMap<i64, i64>, s: &Story) -> bool {
    seen.get(&s.id).is_some_and(|r| *r >= s.revision)
}

pub(crate) fn mark_seen(conn: &Connection, story_id: i64, revision: i64, at: i64) -> bool {
    conn.execute(
        "INSERT INTO seen(story_id,revision,last_at) VALUES(?1,?2,?3) ON CONFLICT(story_id) DO UPDATE SET revision=excluded.revision,last_at=excluded.last_at",
        params![story_id, revision, at],
    )
    .is_ok()
}

/// T78: the unseen-first feed order plus the gravity adjacency move map
/// (empty when `feature.gravity` is off). `unseen_stories` seals this
/// order into the visit; the story page recomputes it (via
/// `gravity_move_reason`) to explain moves in `why()`. The adjacency pass
/// runs last, on the final composed order, so the sealed first-40 proves
/// both rules even where the seen tail fills the window.
pub(crate) fn unseen_ordering_with_moves(conn: &Connection) -> (Vec<Story>, HashMap<i64, String>) {
    let reads = read_map(conn);
    let seen = seen_map(conn);
    let fresh: Vec<Story> = load_stories_learned_lite(conn)
        .into_iter()
        .filter(|s| !is_read(&reads, s))
        .collect();
    let (primary, secondary): (Vec<Story>, Vec<Story>) =
        fresh.into_iter().partition(|s| !is_seen(&seen, s));
    let mut ordered = primary;
    ordered.extend(secondary);
    let mut ordered = dedupe_versions(conn, ordered);
    let mut moved = HashMap::new();
    let entries = config_entries();
    if feature_enabled(&entries, "gravity") {
        gravity_adjacent(&mut ordered, &mut moved);
    }
    (ordered, moved)
}

/// Ranked stories for a fresh visit: read current revisions are excluded,
/// stories merely seen on screen keep their order but move below unseen
/// stories, and dedupe runs after that so seen copies cannot hide unseen ones.
pub(crate) fn unseen_stories(conn: &Connection) -> Vec<Story> {
    unseen_ordering_with_moves(conn).0
}

pub(crate) fn unseen_ids(conn: &Connection) -> Vec<i64> {
    unseen_stories(conn).iter().map(|s| s.id).collect()
}

/// The active visit's frozen ordering and composition time.
pub(crate) fn active_visit(conn: &Connection) -> Option<(Vec<i64>, i64)> {
    conn.query_row(
        "SELECT ids, created FROM feed_visit WHERE singleton=1",
        [],
        |r| {
            let ids = r.get::<_, String>(0)?;
            let created = r.get::<_, i64>(1)?;
            Ok((serde_json::from_str(&ids).unwrap_or_default(), created))
        },
    )
    .ok()
}

pub(crate) fn visit_page_ids(visit: &[i64], pg: usize) -> Vec<i64> {
    visit
        .iter()
        .skip((pg - 1).saturating_mul(PAGE_SIZE))
        .take(PAGE_SIZE)
        .copied()
        .collect()
}

pub(crate) fn start_visit(conn: &Connection, ids: &[i64], now_ts: i64) {
    // G16: the previous visit's composition time becomes the "since you
    // were last here" anchor for the new visit; the first visit anchors at
    // 0 (no digest). Carried over here so every recomposition path keeps
    // the invariant without each caller threading it.
    let since: i64 = conn
        .query_row(
            "SELECT created FROM feed_visit WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let _ = conn.execute(
        "INSERT INTO feed_visit(singleton,ids,created,since) VALUES(1,?1,?2,?3) ON CONFLICT(singleton) DO UPDATE SET ids=excluded.ids,created=excluded.created,since=excluded.since",
        params![serde_json::to_string(ids).unwrap_or_default(), now_ts, since],
    );
}

/// G16: the "since you were last here" anchor (the previous visit's
/// composition time), or 0 on a first visit.
pub(crate) fn visit_since(conn: &Connection) -> i64 {
    conn.query_row("SELECT since FROM feed_visit WHERE singleton=1", [], |r| {
        r.get(0)
    })
    .unwrap_or(0)
}

/// A clean visit after the refresh window recomposes only when the unseen
/// order changed (new stories, read state, preferences). Explicit refresh
/// (force) always starts a new visit. Returns true when a new visit started.
///
/// F18: the unseen order is only recomputed when a cheap fingerprint of
/// everything it reads has changed since the visit was composed. With the
/// default `head_refresh_secs = 0` every clean page-1 visit used to pay
/// the full ranking scan; the fingerprint gate makes the steady state O(1)
/// while keeping the exact S06 semantics: any candidate change falls
/// through to the scan, which still decides whether the order moved.
pub(crate) fn ensure_visit(conn: &Connection, now_ts: i64, min_secs: i64, force: bool) -> bool {
    let Some((ids, created)) = active_visit(conn) else {
        let fp = input_fingerprint(conn);
        let fresh = unseen_ids(conn);
        start_visit(conn, &fresh, now_ts);
        stamp_fingerprint(conn, fp);
        return true;
    };
    if !force && now_ts.saturating_sub(created) < min_secs {
        return false;
    }
    // Fingerprint computed before the scan and stored with the ids it
    // describes: a change landing mid-scan can never make the visit look
    // newer than its inputs, so the worst case is one extra scan.
    let fp = input_fingerprint(conn);
    if !force && fp.as_deref() == Some(stored_visit_fingerprint(conn).as_str()) {
        let _ = conn.execute(
            "UPDATE feed_visit SET created=?1 WHERE singleton=1",
            [now_ts],
        );
        return false;
    }
    let fresh = unseen_ids(conn);
    if force || fresh != ids {
        start_visit(conn, &fresh, now_ts);
        stamp_fingerprint(conn, fp);
        true
    } else {
        let _ = conn.execute(
            "UPDATE feed_visit SET created=?1, fingerprint=COALESCE(?2, fingerprint) WHERE singleton=1",
            params![now_ts, fp],
        );
        false
    }
}

/// F18: a conservative fingerprint of every input the unseen ordering
/// reads: story rows (count, newest id, revision churn, significance,
/// publish time), read and seen memory, cached cluster verdicts, explicit
/// and learned topic deltas (preferences, feedback, experiments). Any
/// change invalidates the visit's fingerprint; the full scan then decides
/// whether the order really moved. A title-only change with an identical
/// body is the known blind spot (it can shift dedupe groupings without
/// touching any aggregate); the next real change or ?refresh=1 catches up.
/// Returns None when the fingerprint cannot be computed; callers treat
/// that as "not stable" and scan anyway.
pub(crate) fn input_fingerprint(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT (SELECT COUNT(*) FROM stories) || '|' ||
                (SELECT COALESCE(MAX(id),0) FROM stories) || '|' ||
                (SELECT COALESCE(SUM(revision),0) FROM stories) || '|' ||
                (SELECT COALESCE(SUM(significance),0) FROM stories) || '|' ||
                (SELECT COALESCE(MAX(published),0) FROM stories) || '|' ||
                (SELECT COUNT(*) FROM reads) || '|' ||
                (SELECT COALESCE(MAX(last_at),0) FROM reads) || '|' ||
                (SELECT COUNT(*) FROM seen) || '|' ||
                (SELECT COALESCE(MAX(last_at),0) FROM seen) || '|' ||
                (SELECT COUNT(*) FROM cluster_judgments) || '|' ||
                (SELECT COALESCE(SUM(verdict),0) FROM cluster_judgments) || '|' ||
                (SELECT COUNT(*) FROM preferences) || '|' ||
                (SELECT COALESCE(SUM(weight),0) FROM preferences) || '|' ||
                (SELECT COUNT(*) FROM feedback) || '|' ||
                (SELECT COALESCE(MAX(created),0) FROM feedback) || '|' ||
                (SELECT COUNT(*) FROM experiments) || '|' ||
                (SELECT COALESCE(MAX(evaluated),0) FROM experiments)",
        [],
        |r| r.get::<_, String>(0),
    )
    .ok()
}

fn stored_visit_fingerprint(conn: &Connection) -> String {
    conn.query_row(
        "SELECT fingerprint FROM feed_visit WHERE singleton=1",
        [],
        |r| r.get::<_, String>(0),
    )
    .unwrap_or_default()
}

fn stamp_fingerprint(conn: &Connection, fp: Option<String>) {
    if let Some(fp) = fp {
        let _ = conn.execute(
            "UPDATE feed_visit SET fingerprint=?1 WHERE singleton=1",
            params![fp],
        );
    }
}

pub(crate) fn anchor_page(visit: &[i64], anchor: i64) -> Option<usize> {
    visit
        .iter()
        .position(|&id| id == anchor)
        .map(|pos| pos / PAGE_SIZE + 1)
}

pub(crate) fn visit_head_ids(conn: &Connection) -> Vec<i64> {
    active_visit(conn).map_or_else(Vec::new, |(ids, _)| visit_page_ids(&ids, 1))
}
