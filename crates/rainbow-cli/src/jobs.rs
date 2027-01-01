//! jobs seam (G19, moved verbatim out of main.rs).

use crate::{
    active_visit, cluster_candidates, cluster_key, cmd_ingest, commit_job, comparison_eligible_ids,
    comparison_for, config_entries, display_body, fetch_article_text, generate_cluster_verdict,
    generate_comparison, generate_figures, generate_summary, get_story, has_full_article,
    ingest_limits, now, open_db, placeholder_only, prepare_lead_image, register_local_asset,
    research_story, stored_figures, story_by_url, summary_for, task_budget_remaining,
    visit_head_ids, write_article_failure, write_article_success, write_cluster_judgment,
    write_comparison, write_figures, write_research_result, write_summary,
};
use rainbow_llm::{provider_available, strategy_for};
use rusqlite::{Connection, params};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// A payload must not be re-enqueued when a job of the same kind is already
/// active (queued/leased) or already failed within the current budget day.
/// Re-enqueueing a payload that just failed (for example one that spent the
/// daily model budget) would only fail again until the budget refreshes at
/// the UTC day boundary, so skipping those stops the per-tick churn of failed
/// jobs. The day boundary mirrors `claim_budget` (`now / 86_400`).
pub(crate) fn job_active_or_failed_today(
    conn: &Connection,
    kind: &str,
    payload: &str,
    now_ts: i64,
) -> bool {
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    conn.query_row(
        "SELECT COUNT(*) FROM jobs WHERE kind=?1 AND payload=?2 AND (status IN ('queued','leased') OR (status='failed' AND created>=?3))",
        params![kind, payload, day_start],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

/// S02: enqueue gist jobs for page-1 stories that lack a summary for their
/// current revision. Sealed page order is already major-first; bounded per
/// run so one tick cannot flood the worker.
pub(crate) fn enqueue_head_summaries(conn: &Connection, cap: usize) -> i64 {
    let ids = visit_head_ids(conn);
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if summary_for(conn, id, story.revision).is_some() {
            continue;
        }
        // T69: inspect the stored feed body first (already loaded by
        // get_story); only read the fetched article via display_body when
        // the feed body is thin. Preserves the enqueue decision while
        // dropping the per-candidate article_texts read for thick stories.
        if story.body.chars().count() < 160 && display_body(conn, &story).chars().count() < 160 {
            continue; // thin stories get no gist; don't cycle failed jobs
        }
        if job_active_or_failed_today(conn, "summary", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "summary", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// Broaden gists beyond the current head: every visible story can lead its
/// feed card with a grounded gist once the job worker processes it. Bounded
/// per tick; model daily budget still gates actual model calls.
pub(crate) fn enqueue_visible_summaries(conn: &Connection, cap: usize) -> i64 {
    let Ok(mut st) = conn.prepare(
        "SELECT id FROM stories WHERE significance > 0 AND source <> 'Fixture Wire (synthetic)' ORDER BY significance DESC, published DESC, id DESC LIMIT 1000",
    ) else {
        return 0;
    };
    let ids: Vec<i64> = match st.query_map([], |r| r.get::<_, i64>(0)) {
        Ok(rows) => rows.filter_map(Result::ok).collect(),
        Err(_) => return 0,
    };
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if summary_for(conn, id, story.revision).is_some() {
            continue;
        }
        // T69: feed body first (in memory); only read the fetched article
        // when it is thin, so a thick story gists without an article_texts
        // read. The enqueue decision is unchanged.
        if story.body.chars().count() < 160 && display_body(conn, &story).chars().count() < 160 {
            continue;
        }
        if job_active_or_failed_today(conn, "summary", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "summary", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// T49/F5: queue model figures enrichment for visible stories that lack a
/// current-revision `story_figures` row, so `/story/{id}` never calls a
/// model itself. Only queued when a local figures provider is configured;
/// placeholder-only stories have no text to ground on and are skipped.
/// Bounded per tick; the daily budget still gates actual model calls.
pub(crate) fn enqueue_figures_jobs(conn: &Connection, cap: usize) -> i64 {
    let entries = config_entries();
    if !provider_available(&entries, "figures") || strategy_for(&entries, "figures") != "model" {
        return 0;
    }
    let Ok(mut st) = conn.prepare(
        "SELECT id FROM stories WHERE significance > 0 AND source <> 'Fixture Wire (synthetic)' ORDER BY significance DESC, published DESC, id DESC LIMIT 1000",
    ) else {
        return 0;
    };
    let ids: Vec<i64> = match st.query_map([], |r| r.get::<_, i64>(0)) {
        Ok(rows) => rows.filter_map(Result::ok).collect(),
        Err(_) => return 0,
    };
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if placeholder_only(&story) {
            continue;
        }
        if stored_figures(conn, id, story.revision).is_some() {
            continue;
        }
        if job_active_or_failed_today(conn, "figures", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "figures", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// Saved stories are the ones the owner chose to keep, so they get a gist
/// too: newest first, bounded per run, skipping stories that already have a
/// current-revision summary or a pending job.
pub(crate) fn enqueue_saved_summaries(conn: &Connection, cap: usize) -> i64 {
    let Ok(mut st) = conn.prepare("SELECT story_id FROM saved ORDER BY saved_at DESC") else {
        return 0;
    };
    let ids: Vec<i64> = match st.query_map([], |r| r.get(0)) {
        Ok(rows) => rows.filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    };
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if summary_for(conn, id, story.revision).is_some() {
            continue;
        }
        if display_body(conn, &story).chars().count() < 160 {
            continue; // thin stories get no gist; don't cycle failed jobs
        }
        if job_active_or_failed_today(conn, "summary", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "summary", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

pub(crate) fn enqueue_head_comparisons(conn: &Connection, cap: usize) -> i64 {
    let ids = visit_head_ids(conn);
    let eligible = comparison_eligible_ids(conn, &ids);
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        if !eligible.contains(&id) {
            continue;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if comparison_for(conn, id, story.revision).is_some() {
            continue;
        }
        if job_active_or_failed_today(conn, "comparison", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "comparison", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// Enqueue multi-source comparisons across the active visit, not only the
/// head or first pages: a clustered event lower on the feed should also
/// get its neutral coverage note ready for the reader.
pub(crate) fn enqueue_visit_comparisons(conn: &Connection, cap: usize) -> i64 {
    let Some((visit_ids, _)) = active_visit(conn) else {
        return 0;
    };
    let ids = visit_ids;
    let eligible = comparison_eligible_ids(conn, &ids);
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        if !eligible.contains(&id) {
            continue;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if comparison_for(conn, id, story.revision).is_some() {
            continue;
        }
        if job_active_or_failed_today(conn, "comparison", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "comparison", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// S05: enqueue model judgments for loose-floor pairs, bounded per tick.
/// Only when the cluster strategy is model.
pub(crate) fn enqueue_cluster_judgments(conn: &Connection, cap: usize) -> i64 {
    let entries = config_entries();
    enqueue_cluster_judgments_with(conn, cap, &entries, now())
}

/// S05: the budget-aware enqueue core. A cluster verdict has no extractive
/// fallback, so a job that runs with a spent daily budget fails after
/// `MAX_JOB_ATTEMPTS` instead of producing anything. Peek at the remaining
/// budget (read-only; `claim_budget` still charges each run) and skip the
/// batch when it is spent, or shrink it to what the budget can serve, so the
/// scheduler stops queueing jobs that could only fail. Skipped pairs are not
/// marked failed: they stay candidates and are picked up when the budget
/// refreshes at the UTC day boundary.
pub(crate) fn enqueue_cluster_judgments_with(
    conn: &Connection,
    cap: usize,
    entries: &[(String, String)],
    now_ts: i64,
) -> i64 {
    if strategy_for(entries, "cluster") != "model" {
        return 0;
    }
    let remaining = task_budget_remaining(conn, "cluster", entries, now_ts);
    if remaining <= 0 {
        return 0;
    }
    let cap = match usize::try_from(remaining) {
        Ok(r) => cap.min(r),
        Err(_) => cap,
    };
    let mut enqueued = 0;
    for (a_id, b_id) in cluster_candidates(conn, cap, 250, now_ts) {
        let (Some(a), Some(b)) = (get_story(conn, a_id), get_story(conn, b_id)) else {
            continue;
        };
        let payload = cluster_key(&a.url, &b.url);
        let _ = conn.execute(
            "INSERT INTO jobs(kind,payload,created) VALUES('cluster',?1,?2)",
            params![payload, now_ts],
        );
        enqueued += 1;
    }
    i64::from(enqueued)
}

/// Enqueue up to `budget` article jobs for the most visible stories that
/// have a thin feed body (< 160 chars, the same floor the summary and
/// cluster paths use) and no `article_texts` row yet (success or failure:
/// one attempt per story, failures included). Most significant first, so
/// the drain works on stories readers actually see.
pub(crate) fn enqueue_thin_article_fetches(conn: &Connection, budget: usize) -> i64 {
    if budget == 0 {
        return 0;
    }
    let mut enqueued = 0;
    // The synthetic fixture source is excluded: its stories are the learning
    // yardstick with non-resolvable fixture.rainbow.local URLs, so a fetch
    // could only ever fail and would just pollute article_texts with failure
    // rows for fake URLs. Same source-name filter the yardstick comparison
    // uses.
    if let Ok(mut st) = conn.prepare(
        "SELECT id FROM stories
         WHERE LENGTH(body) < 160 AND significance > 0
           AND source <> 'Fixture Wire (synthetic)'
           AND id NOT IN (SELECT story_id FROM article_texts)
         ORDER BY significance DESC, published DESC, id DESC
         LIMIT ?1",
    ) && let Ok(rows) = st
        .query_map(params![i64::try_from(budget).unwrap_or(i64::MAX)], |r| {
            r.get::<_, i64>(0)
        })
        .map(|it| it.filter_map(Result::ok).collect::<Vec<i64>>())
    {
        for id in rows {
            enqueue_job(conn, "article", &id.to_string());
            enqueued += 1;
        }
    }
    enqueued
}

/// Owner 2027-01-01: lead images for the visual feed. The scheduler pass
/// gates this on `fetch.images.enabled`; `cap` is the per-tick drain and
/// `max_stored` a total storage bound so the drain never outruns the disk.
/// Visible stories without a stored asset get a `thumb` job; failures are
/// recorded by the job runner and not retried the same day.
pub(crate) fn enqueue_thumb_jobs(conn: &Connection, cap: usize, max_stored: i64) -> i64 {
    if cap == 0 {
        return 0;
    }
    let stored: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
        .unwrap_or(0);
    if stored >= max_stored {
        return 0;
    }
    // The active/failed-today exclusion lives in SQL (owner 2027-01-01):
    // applied after LIMIT, a window full of blocked or active stories
    // starved the whole drain (the top-20 significance window filled with
    // failed jobs while 1000+ eligible stories sat behind it).
    let day_start = now().div_euclid(86_400) * 86_400;
    let mut enqueued = 0;
    if let Ok(mut st) = conn.prepare(
        "SELECT id FROM stories
         WHERE significance > 0
           AND source <> 'Fixture Wire (synthetic)'
           AND id NOT IN (SELECT story_id FROM assets)
           AND id NOT IN (
                 SELECT CAST(payload AS INTEGER) FROM jobs
                  WHERE kind='thumb'
                    AND (status IN ('queued','leased')
                         OR (status='failed' AND created>=?1)))
         ORDER BY significance DESC, published DESC, id DESC
         LIMIT ?2",
    ) && let Ok(rows) = st
        .query_map(
            params![day_start, i64::try_from(cap).unwrap_or(i64::MAX)],
            |r| r.get::<_, i64>(0),
        )
        .map(|it| it.filter_map(Result::ok).collect::<Vec<i64>>())
    {
        for id in rows {
            enqueue_job(conn, "thumb", &id.to_string());
            enqueued += 1;
        }
    }
    enqueued
}

pub(crate) fn enqueue_research(conn: &Connection, story_id: i64) -> i64 {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM jobs WHERE kind='research' AND payload=?1 AND status IN ('queued','leased') ORDER BY id LIMIT 1",
            [story_id.to_string()],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return id;
    }
    enqueue_job(conn, "research", &story_id.to_string())
}

/// Jobs are payload-keyed (not `story_id`), so the story cascade above misses
/// them. Bound the table on its own: drop finished (done/failed) jobs older
/// than a week. Recent failures stay for debugging; this caps the re-enqueue
/// churn from failed payloads instead of letting the table grow forever.
pub(crate) fn prune_finished_jobs(conn: &Connection, now_ts: i64) -> i64 {
    let cutoff = now_ts - 7 * 86_400;
    conn.execute(
        "DELETE FROM jobs WHERE status IN ('done','failed') AND COALESCE(done_at, created) < ?1",
        [cutoff],
    )
    .unwrap_or(0)
    .try_into()
    .unwrap_or(0)
}

/// T51/F7: the worst-case lease (seconds) for each job kind, computed from
/// the config bounds that constrain the handler. Model kinds (`research`,
/// `summary`, `cluster`) allow one 120 s model call plus a 10 s model-name
/// lookup. `comparison` does two thin-article fetches (a 10 s robots check
/// plus `article_timeout` each) before the model call, clamped to [150, 450].
/// `article` is one fetch (10 s robots plus `article_timeout`), floored at 90
/// for connection overhead. `ingest` loops every enabled feed across three
/// workers, so it is `ceil(feed_count / 3)` feeds per worker times
/// `article_timeout`, plus apply overhead. Everything else (ping, unknown)
/// keeps the short default. Pure so the worst cases are testable without a
/// database; pinned by `w05_lease_covers_the_kind_worst_case`.
pub(crate) fn lease_secs_for(kind: &str, feed_count: usize, article_timeout: u64) -> i64 {
    let timeout = i64::try_from(article_timeout).unwrap_or(i64::MAX);
    match kind {
        "research" | "summary" | "cluster" => 150,
        "comparison" => timeout
            .saturating_add(10)
            .saturating_mul(2)
            .saturating_add(150)
            .clamp(150, 450),
        "article" => timeout.saturating_add(10).max(90),
        "ingest" => {
            let per_worker = i64::try_from(feed_count.div_ceil(3)).unwrap_or(i64::MAX);
            per_worker.saturating_mul(timeout).saturating_add(60)
        }
        _ => 60,
    }
}

pub(crate) fn claim_job(conn: &Connection, owner: &str, now: i64) -> Option<i64> {
    // T51/F7: the lease length is the kind's worst-case handler duration
    // (`lease_secs_for`), computed from the live enabled-feed count and the
    // configured article timeout, so a legitimate long run is never reclaimed
    // mid-flight (which would duplicate the work and spend the model budget
    // twice, then fail the original commit as stale). The SELECT below is only
    // a candidate hint; the UPDATE re-checks claimability in its WHERE, so two
    // workers racing over SQLite can never both lease the same job: the first
    // UPDATE commits a future lease and the second re-check sees it and
    // affects zero rows. Pinned by w05_lease_covers_the_kind_worst_case.
    let (id, kind): (i64, String) = conn
        .query_row(
            "SELECT id, kind FROM jobs WHERE (status='queued' AND retry_after<=?1) OR (status='leased' AND lease_until<?1) ORDER BY id LIMIT 1",
            [now],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    // The ingest lease needs the real feed count; a failed count falls back to
    // the safe starter-pack default so the lease is never under-computed.
    let feed_count: usize = conn
        .query_row("SELECT COUNT(*) FROM sources WHERE enabled=1", [], |r| {
            r.get::<_, i64>(0)
        })
        .ok()
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(65);
    let lease = lease_secs_for(&kind, feed_count, ingest_limits().0);
    conn.query_row(
        "UPDATE jobs SET status='leased', lease_owner=?1, lease_until=?2 + ?3, attempts=attempts+1 WHERE id=?4 AND ((status='queued' AND retry_after<=?5) OR (status='leased' AND lease_until<?5)) RETURNING id",
        params![owner, now, lease, id, now],
        |r| r.get::<_, i64>(0),
    )
    .ok()
}

/// G13: return every lease whose owner ends with `owner_suffix` (the
/// shutting-down process's ":<pid>") to the queue, so the next process
/// resumes the work immediately instead of waiting out the lease
/// expiry. Jobs that already used their attempts are marked failed
/// instead, so a job killed on every deploy eventually stops coming back.
/// Returns (requeued, failed).
pub(crate) fn requeue_leases(conn: &Connection, owner_suffix: &str, now: i64) -> (usize, usize) {
    let pattern = format!("%{owner_suffix}");
    let requeued = conn
        .execute(
            "UPDATE jobs SET status='queued', lease_owner=NULL, lease_until=0, retry_after=0 \
             WHERE status='leased' AND lease_owner LIKE ?1 AND attempts < ?2",
            params![pattern, MAX_JOB_ATTEMPTS],
        )
        .unwrap_or(0);
    let failed = conn
        .execute(
            "UPDATE jobs SET status='failed', lease_owner=NULL, lease_until=0, last_error=?3, done_at=?2 \
             WHERE status='leased' AND lease_owner LIKE ?1 AND attempts >= ?4",
            params![pattern, now, "process shut down with attempts exhausted", MAX_JOB_ATTEMPTS],
        )
        .unwrap_or(0);
    (requeued, failed)
}

/// Return a leased job to `queued` for retry, or mark it `failed`
/// once it has used its attempts. Owner-checked like `commit_job`.
pub(crate) fn fail_job(
    conn: &Connection,
    id: i64,
    owner: &str,
    now: i64,
    max_attempts: i64,
    reason: &str,
) -> bool {
    let attempts: Option<i64> = conn
        .query_row(
            "SELECT attempts FROM jobs WHERE id=?1 AND status='leased' AND lease_owner=?2",
            params![id, owner],
            |r| r.get(0),
        )
        .ok();
    let Some(attempts) = attempts else {
        return false;
    };
    let target = if attempts < max_attempts {
        "queued"
    } else {
        "failed"
    };
    // Backoff the retry: 60 s after the first failure, doubling per attempt,
    // capped at 10 min. A transient fault (a model eviction that answers in
    // ~4 s) used to burn all attempts within seconds and then sit `failed`
    // for the rest of the day; spacing the attempts lets a later one land
    // once the model is back.
    let retry_after = if target == "queued" {
        let mut backoff = JOB_RETRY_BACKOFF_SECS;
        let mut a = attempts;
        while a > 1 && backoff < JOB_RETRY_MAX_BACKOFF_SECS {
            backoff *= 2;
            a -= 1;
        }
        now + backoff.min(JOB_RETRY_MAX_BACKOFF_SECS)
    } else {
        now
    };
    conn.execute(
        "UPDATE jobs SET status=?1, lease_owner=NULL, lease_until=0, last_error=?5, retry_after=?6, done_at=CASE WHEN ?1='failed' THEN ?4 ELSE done_at END WHERE id=?2 AND status='leased' AND lease_owner=?3",
        params![target, id, owner, now, reason, retry_after],
    )
    .is_ok_and(|n| n == 1)
}

pub(crate) fn enqueue_job(conn: &Connection, kind: &str, payload: &str) -> i64 {
    conn.execute(
        "INSERT INTO jobs(kind,payload,created) VALUES(?1,?2,?3)",
        params![kind, payload, now()],
    )
    .unwrap_or(0);
    conn.last_insert_rowid()
}

/// Write a job's result and complete the job in one lease-checked
/// transaction. A stale owner cannot overwrite another worker's result or
/// complete a job it no longer owns.
pub(crate) fn commit_with_result<F>(
    conn: &Connection,
    id: i64,
    owner: &str,
    now: i64,
    write: F,
) -> bool
where
    F: FnOnce(&Connection) -> Result<(), String>,
{
    let Ok(tx) = conn.unchecked_transaction() else {
        return false;
    };
    let lease_count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE id=?1 AND status='leased' AND lease_owner=?2",
            params![id, owner],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if lease_count != 1 {
        return false;
    }
    if write(&tx).is_err() {
        return false;
    }
    let done = tx
        .execute(
            "UPDATE jobs SET status='done', done_at=?1 WHERE id=?2 AND status='leased' AND lease_owner=?3",
            params![now, id, owner],
        )
        .is_ok_and(|n| n == 1);
    done && tx.commit().is_ok()
}

#[allow(clippy::too_many_lines)]
pub(crate) fn run_one_job(conn: &Connection, owner: &str, now: i64) -> Option<i64> {
    let id = claim_job(conn, owner, now)?;
    let kind: String = conn
        .query_row("SELECT kind FROM jobs WHERE id=?1", params![id], |r| {
            r.get(0)
        })
        .unwrap_or_default();
    // C06: the cloud profile runs the gist pipeline only (plus ingest and
    // ping). Comparison, cluster, figures, article, thumb and research
    // jobs are not enqueued there; a legacy row that still exists fails
    // with a plain reason instead of running a local-only path (the
    // article and thumb kinds would store full text or images, which the
    // cloud never retains).
    #[cfg(feature = "cloud")]
    if crate::cloud_pipeline::cloud_profile_active(&config_entries())
        && !matches!(kind.as_str(), "summary" | "ingest" | "ping")
    {
        fail_job(
            conn,
            id,
            owner,
            now,
            MAX_JOB_ATTEMPTS,
            "the cloud profile runs the gist pipeline only (no images, comparisons, figures, ask/research or model cluster)",
        );
        return Some(id);
    }
    if kind == "ingest" {
        if cmd_ingest(&[]) {
            commit_job(conn, id, owner, now);
        } else {
            // Low disk refused the work: retry later instead of claiming done.
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "low disk refused ingest",
            );
        }
    } else if kind == "research" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && get_story(conn, story_id).is_some()
        {
            let ans = research_story(conn, story_id);
            if !commit_with_result(conn, id, owner, now, |c| {
                write_research_result(c, story_id, &ans)
            }) {
                fail_job(
                    conn,
                    id,
                    owner,
                    now,
                    MAX_JOB_ATTEMPTS,
                    "commit lost the lease",
                );
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "story no longer exists",
            );
        }
    } else if kind == "summary" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
        {
            // C06: the cloud profile runs the gist pipeline (opt-out
            // checked fetch -> grounded gist -> discard of the full body);
            // every other build/profile keeps the plain stored-text
            // summary path.
            #[cfg(feature = "cloud")]
            let cloud_job = crate::cloud_pipeline::cloud_profile_active(&config_entries());
            #[cfg(feature = "cloud")]
            let generated = if cloud_job {
                crate::cloud_pipeline::cloud_summary(conn, &story)
            } else {
                generate_summary(conn, &story)
            };
            #[cfg(not(feature = "cloud"))]
            let generated = generate_summary(conn, &story);
            if let Some((body, model, citations, timeline, sentence_citations)) = generated {
                if !commit_with_result(conn, id, owner, now, |c| {
                    let r = write_summary(
                        c,
                        story_id,
                        story.revision,
                        &body,
                        &model,
                        &citations,
                        &timeline,
                        &sentence_citations,
                    );
                    // C06: the gist and the discard commit in one
                    // transaction, so a story can never sit with both a
                    // stored gist and a stored full body.
                    #[cfg(feature = "cloud")]
                    let r = if r.is_ok() && cloud_job {
                        crate::cloud_pipeline::discard_full_text(c, story_id)
                    } else {
                        r
                    };
                    r
                }) {
                    fail_job(
                        conn,
                        id,
                        owner,
                        now,
                        MAX_JOB_ATTEMPTS,
                        "commit lost the lease",
                    );
                }
            } else {
                fail_job(
                    conn,
                    id,
                    owner,
                    now,
                    MAX_JOB_ATTEMPTS,
                    "story gone or no grounded summary (thin source, guard or model)",
                );
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "story gone or no grounded summary (thin source, guard or model)",
            );
        }
    } else if kind == "figures" {
        // T49/F5: model figures enrichment off the read path; the result
        // lands revision-pinned in story_figures for the pure lookup.
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
            && let Some((figures_json, model)) = generate_figures(conn, &story)
        {
            if !commit_with_result(conn, id, owner, now, |c| {
                write_figures(c, story_id, story.revision, &figures_json, &model)
            }) {
                fail_job(
                    conn,
                    id,
                    owner,
                    now,
                    MAX_JOB_ATTEMPTS,
                    "commit lost the lease",
                );
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "story gone or no model figures (extractive config, budget or model)",
            );
        }
    } else if kind == "comparison" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
            && let Some((body, model, citations, sentence_citations)) =
                generate_comparison(conn, &story)
        {
            if !commit_with_result(conn, id, owner, now, |c| {
                write_comparison(
                    c,
                    story_id,
                    story.revision,
                    &body,
                    &model,
                    &citations,
                    &sentence_citations,
                )
            }) {
                fail_job(
                    conn,
                    id,
                    owner,
                    now,
                    MAX_JOB_ATTEMPTS,
                    "commit lost the lease",
                );
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "story gone or no comparable cluster or grounded passages",
            );
        }
    } else if kind == "cluster" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        // Payload is the canonical URL-pair key (pipe-joined; '|' never
        // appears in a valid URL).
        let computed = payload.split_once('|').and_then(|(au, bu)| {
            let (a, b) = (story_by_url(conn, au)?, story_by_url(conn, bu)?);
            let (same, model) = generate_cluster_verdict(conn, &a, &b)?;
            Some((a.url, b.url, same, model))
        });
        if let Some((au, bu, same, model)) = computed {
            if !commit_with_result(conn, id, owner, now, |c| {
                write_cluster_judgment(c, &au, &bu, same, &model)
            }) {
                fail_job(
                    conn,
                    id,
                    owner,
                    now,
                    MAX_JOB_ATTEMPTS,
                    "commit lost the lease",
                );
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "pair unresolvable, no verdict or model unreachable",
            );
        }
    } else if kind == "article" {
        // Backlog drain: one guarded fetch attempt per story; the success or
        // failure row commits atomically with the job completion.
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
            && !has_full_article(conn, story_id)
        {
            let attempt = fetch_article_text(&story.url);
            if !commit_with_result(conn, id, owner, now, |c| match &attempt {
                Ok(text) => write_article_success(c, story_id, &story.url, text),
                Err(e) => write_article_failure(c, story_id, &story.url, e),
            }) {
                fail_job(
                    conn,
                    id,
                    owner,
                    now,
                    MAX_JOB_ATTEMPTS,
                    "commit lost the lease",
                );
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "story gone or already fetched",
            );
        }
    } else if kind == "thumb" {
        // Owner 2027-01-01: visual-feed lead image. One guarded fetch per
        // story; the asset row commits atomically with the job. A story
        // that already carries an asset commits straight away.
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
        {
            let existing: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM assets WHERE story_id=?1",
                    [story_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if existing > 0 {
                commit_job(conn, id, owner, now);
            } else {
                match prepare_lead_image(&story) {
                    Ok((rel, w, h, origin)) => {
                        if !commit_with_result(conn, id, owner, now, |c| {
                            register_local_asset(
                                c,
                                story_id,
                                "still",
                                &rel,
                                w,
                                h,
                                &story.source,
                                &story.title,
                                &origin,
                            )
                            .map(|_| ())
                        }) {
                            fail_job(
                                conn,
                                id,
                                owner,
                                now,
                                MAX_JOB_ATTEMPTS,
                                "commit lost the lease",
                            );
                        }
                    }
                    // Record the specific cause (robots, fetch, sniff or
                    // encode) so a failure is diagnosable; last_error is not
                    // exposed by /stats, which only counts queued jobs.
                    Err(e) => {
                        fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS, &e);
                    }
                }
            }
        } else {
            fail_job(
                conn,
                id,
                owner,
                now,
                MAX_JOB_ATTEMPTS,
                "story gone or no lead image",
            );
        }
    } else if kind == "ping" {
        commit_job(conn, id, owner, now);
    } else {
        fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS, "unknown job kind");
    }
    Some(id)
}

pub(crate) fn spawn_job_worker(stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        loop {
            for _ in 0..2 {
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let conn = open_db();
            let mut ran = 0;
            // G13: pid-suffixed owner so shutdown requeues this process's
            // leases and no other's.
            let owner = format!("job-worker:{}", std::process::id());
            // One panicking story must not end job processing: the loop
            // outlives a panicked handler. The panicking job's lease
            // expires (attempts were counted at claim time), so it retries
            // and requeue_leases fails it after MAX_JOB_ATTEMPTS.
            while ran < 5 {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_one_job(&conn, &owner, now())
                }));
                match outcome {
                    Ok(Some(_)) => ran += 1,
                    Ok(None) => break,
                    Err(_) => {
                        // C11: the cloud line is a reason-coded JSON event
                        // (payload-free, like every cloud log line); the
                        // local line is unchanged.
                        #[cfg(feature = "cloud")]
                        crate::cloud_logs::note_event(
                            crate::cloud_logs::LEVEL_ERROR,
                            "job_handler_panicked",
                            "job_handler_panicked",
                        );
                        #[cfg(not(feature = "cloud"))]
                        eprintln!(
                            "rainbow: a job handler panicked; worker survives, the job \
                             retries after its lease expires"
                        );
                        break;
                    }
                }
            }
        }
    });
}

pub(crate) const MAX_JOB_ATTEMPTS: i64 = 3;
/// Retry backoff: a failed job is re-queued no sooner than this many seconds
/// out, doubling per attempt up to the cap (60, 120, 240, ... capped). Gives
/// a transient fault (model eviction) time to clear before the next attempt.
pub(crate) const JOB_RETRY_BACKOFF_SECS: i64 = 60;
pub(crate) const JOB_RETRY_MAX_BACKOFF_SECS: i64 = 600;
