//! Health diagnostics (T34 step: moved out of main.rs). The detection
//! pass `rainbow health` prints and the scheduler logs weekly; every
//! issue is (severity, area, message) for the journal line.
use super::{
    Connection, available_kb, backup_age_days, config_entries, data_dir, maintenance_value,
    newest_backup_mtime, relative_time, retention_days, scheduler_config, strategy_for,
    task_budget_used, task_daily_limit,
};

/// Today's model budget usage per task ("task=used/limit"), for the
/// health line. An exhausted budget already warns via
/// `health_budget_issues`; this shows headroom while budgets are still
/// live, so a task approaching its cap is visible before stories fall
/// back to extractive gists for the rest of the day. Tasks with no
/// configured limit and no usage are left out.
pub(crate) fn health_budget_line(
    conn: &Connection,
    entries: &[(String, String)],
    now: i64,
) -> Option<String> {
    let mut parts = Vec::new();
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        let configured = entries
            .iter()
            .any(|(k, _)| k == &format!("model.{task}.daily_limit"));
        let used = task_budget_used(conn, task, now);
        if configured || used > 0 {
            parts.push(format!(
                "{task}={}/{}",
                used,
                task_daily_limit(entries, task)
            ));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

pub(crate) fn health_checks(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let entries = config_entries();
    let (_, interval, _) = scheduler_config(&entries);
    let mut issues = health_source_issues(conn, now, interval);
    issues.extend(health_feed_issues(conn, now));
    issues.extend(health_job_issues(conn, now));
    issues.extend(health_retention_issues(conn, now, &entries));
    issues.extend(health_revision_churn_issues(conn, now));
    issues.extend(health_budget_issues(conn, now, &entries));
    issues.extend(health_disk_issues());
    issues.extend(health_backup_issues(now, newest_backup_mtime(&data_dir())));
    issues
}

/// Sources: enabled ones failing, stuck, stale, or never fetched.
pub(crate) fn health_source_issues(conn: &Connection, now: i64, interval: u64) -> Vec<HealthIssue> {
    // A source whose feed keeps answering 200 but whose newest stored story
    // is this old is a publisher that stopped writing: it still costs a fetch
    // every tick and delivers nothing. 60 days is far beyond any low-frequency
    // source in the roster (the stalest living one is ~2 weeks), so this only
    // catches genuine zombies. It is a warning, not an action.
    const DORMANT_SECS: i64 = 60 * 86_400;
    let mut issues = Vec::new();
    let stale_secs: i64 = i64::try_from(interval.max(600) * 6)
        .unwrap_or(i64::MAX)
        .max(3600);
    let Ok(mut st) = conn.prepare(
        "SELECT s.name, s.url, s.last_checked, s.last_status, s.fail_count,
                (SELECT MAX(published) FROM stories WHERE source = s.name) AS latest
         FROM sources s WHERE s.enabled=1",
    ) else {
        return issues;
    };
    let Ok(rows) = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, Option<i64>>(5)?,
        ))
    }) else {
        return issues;
    };
    let mut failing: Vec<String> = Vec::new();
    let mut stale: Vec<String> = Vec::new();
    let mut never: Vec<String> = Vec::new();
    let mut dormant: Vec<String> = Vec::new();
    for row in rows.filter_map(Result::ok) {
        let (name, url, last_checked, last_status, fail_count, latest) = row;
        // Fixture sources are synthetic and never meant to be fetched, so
        // they are not "stale" or "never fetched" problems.
        if url.contains("fixture.rainbow.local") {
            continue;
        }
        if fail_count >= 3 {
            failing.push(format!("{name} ({fail_count} fails)"));
        } else if last_checked == 0 {
            never.push(name);
        } else if now - last_checked > stale_secs {
            stale.push(name);
        } else if !last_status.is_empty() && last_status != "ok" && last_status != "not-modified" {
            failing.push(format!("{name} ({last_status})"));
        } else if let Some(latest) = latest {
            // Fetched fine, but the publisher has not written in a long time.
            if now - latest > DORMANT_SECS {
                dormant.push(format!("{name} ({}d silent)", (now - latest) / 86_400));
            }
        }
    }
    if !failing.is_empty() {
        issues.push(HealthIssue {
            severity: "error",
            area: "sources",
            message: format!("failing sources: {}", failing.join(", ")),
        });
    }
    if !stale.is_empty() {
        issues.push(HealthIssue {
            severity: "warn",
            area: "sources",
            message: format!(
                "stale sources (not fetched in {}h): {}",
                stale_secs / 3600,
                stale.join(", ")
            ),
        });
    }
    if !never.is_empty() {
        issues.push(HealthIssue {
            severity: "warn",
            area: "sources",
            message: format!(
                "{} source(s) never fetched yet: {}",
                never.len(),
                never.join(", ")
            ),
        });
    }
    if !dormant.is_empty() {
        issues.push(HealthIssue {
            severity: "warn",
            area: "sources",
            message: format!(
                "dormant sources (feed answers but nothing new in {}d): {}",
                DORMANT_SECS / 86_400,
                dormant.join(", ")
            ),
        });
    }
    issues
}

/// Feed freshness: no story in 24h means the pipeline stalled.
pub(crate) fn health_feed_issues(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let newest: i64 = conn
        .query_row("SELECT COALESCE(MAX(published),0) FROM stories", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    if newest > 0 && now - newest > 86_400 {
        issues.push(HealthIssue {
            severity: "error",
            area: "feed",
            message: format!(
                "no story in the last 24h (newest {})",
                relative_time(newest, now)
            ),
        });
    }
    issues
}

/// Job queue health: backlog, stuck leases, and a day of failures.
pub(crate) fn health_job_issues(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let queued: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE status='queued'", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    let stuck: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='leased' AND lease_until < ?1",
            [now - 120],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let failed_day: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1",
            [now - 86_400],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if queued > 100 {
        issues.push(HealthIssue {
            severity: "warn",
            area: "jobs",
            message: format!("job backlog: {queued} queued"),
        });
    }
    if stuck > 0 {
        issues.push(HealthIssue {
            severity: "error",
            area: "jobs",
            message: format!("{stuck} lease(s) stuck past expiry"),
        });
    }
    if failed_day > 20 {
        // H8: a bare count told an operator nothing. Break the warning down
        // by kind, name the newest few failures, and count numeric payloads
        // whose story no longer exists (historical noise from pruned
        // stories). The threshold itself is unchanged.
        let cutoff = now - 86_400;
        let mut kind_parts = Vec::new();
        if let Ok(mut st) = conn.prepare(
            "SELECT kind, COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1 GROUP BY kind ORDER BY COUNT(*) DESC, kind",
        ) && let Ok(rows) = st.query_map([cutoff], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for (kind, n) in rows.flatten() {
                kind_parts.push(format!("{kind}={n}"));
            }
        }
        let mut newest = Vec::new();
        if let Ok(mut st) = conn.prepare(
            "SELECT kind, payload, attempts, COALESCE(done_at,created), last_error FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1 ORDER BY 4 DESC, id DESC LIMIT 3",
        ) && let Ok(rows) = st.query_map([cutoff], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
            ))
        }) {
            for (kind, payload, attempts, when, last_error) in rows.flatten() {
                let shown: String = payload.chars().take(30).collect();
                let ellipsis = if payload.chars().count() > 30 { "…" } else { "" };
                // T61/F30: append the recorded failure reason (plain text; never
                // rendered as HTML, so no escaping) so the health log and
                // `rainbow health` show why a job failed, not just that it did.
                let err: String = last_error.chars().take(80).collect();
                let reason = if err.is_empty() {
                    String::new()
                } else {
                    format!(" last_error={err}")
                };
                newest.push(format!(
                    "{kind} {shown}{ellipsis} (x{attempts}, {}){reason}",
                    relative_time(when, now)
                ));
            }
        }
        let missing: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1 AND payload GLOB '[0-9]*' AND CAST(payload AS INTEGER) NOT IN (SELECT id FROM stories)",
                [cutoff],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut message = format!(
            "{failed_day} job(s) failed in the last 24h ({})",
            kind_parts.join(", ")
        );
        {
            use std::fmt::Write as _;
            if missing > 0 {
                let _ = write!(message, "; {missing} reference removed stories");
            }
            if !newest.is_empty() {
                let _ = write!(message, "; newest: {}", newest.join("; "));
            }
        }
        issues.push(HealthIssue {
            severity: "warn",
            area: "jobs",
            message,
        });
    }
    issues
}

/// Retention-backlog signal. Auto-prune runs at most once a day (S01, gated
/// by `last_auto_prune`), so on a healthy system the oldest unsaved story is
/// at most about window+1d — anything older should already be gone. Unsaved
/// stories well past that mean auto-prune is not keeping up (scheduler off,
/// repeated prune failures, or a pre-retention binary). The predicate matches
/// `try_prune_old_at` exactly, so the count is what a prune now would remove;
/// saved stories are kept by design and excluded. Skipped when retention is
/// disabled (`retention_days` is None), where old stories are expected. The
/// grace (window + 2d) is one day past the healthy worst case, so a transient
/// same-day backlog stays silent. Operational diagnostic, not a feed
/// threshold: same judgment-call band as the jobs/disk checks.
pub(crate) fn health_retention_issues(
    conn: &Connection,
    now: i64,
    entries: &[(String, String)],
) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let Some(days) = retention_days(entries) else {
        return issues;
    };
    let window = days.saturating_mul(86_400);
    let cutoff = now.saturating_sub(window);
    let Ok(mut st) = conn.prepare(
        "SELECT COUNT(*), MIN(published) FROM stories WHERE published < ?1 AND id NOT IN (SELECT story_id FROM saved)",
    ) else {
        return issues;
    };
    let Ok((backlog, oldest)) = st.query_row([cutoff], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
    }) else {
        return issues;
    };
    if backlog == 0 {
        return issues;
    }
    let oldest_age = oldest.map_or(0, |o| now.saturating_sub(o));
    if oldest_age > window + 2 * 86_400 {
        let last = maintenance_value(conn, "last_auto_prune")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let since = if last > 0 {
            relative_time(last, now)
        } else {
            "never".to_string()
        };
        let oldest_days = oldest_age / 86_400;
        issues.push(HealthIssue {
            severity: "warn",
            area: "retention",
            message: format!(
                "retention backlog: {backlog} unsaved stories past the {days}d window, oldest {oldest_days}d (auto-prune last ran {since})"
            ),
        });
    }
    issues
}

/// G5: revision-churn signal. A story rewritten many times a day points at
/// an unstable source or a fetch problem; snapshot time is `saved_at` (kept
/// even when G1 stubs older bodies). Warn when any story exceeds 10
/// revisions in 24h and name the top 3 churners so the operator can check
/// the source.
pub(crate) fn health_revision_churn_issues(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let churn_cutoff = now - 86_400;
    let churny: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM (SELECT story_id FROM story_revisions WHERE saved_at > ?1 GROUP BY story_id HAVING COUNT(*) > 10)",
            [churn_cutoff],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if churny == 0 {
        return Vec::new();
    }
    let mut top = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT r.story_id, COALESCE(s.title, '(removed)'), COUNT(*) FROM story_revisions r LEFT JOIN stories s ON s.id = r.story_id WHERE r.saved_at > ?1 GROUP BY r.story_id HAVING COUNT(*) > 10 ORDER BY COUNT(*) DESC, r.story_id LIMIT 3",
    ) && let Ok(rows) = st.query_map([churn_cutoff], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    }) {
        for (id, title, n) in rows.flatten() {
            let shown: String = title.chars().take(40).collect();
            let ellipsis = if title.chars().count() > 40 { "…" } else { "" };
            top.push(format!("#{id} {shown}{ellipsis} x{n}"));
        }
    }
    let mut message = format!(
        "{churny} stor{} revised >10 times in 24h",
        if churny == 1 { "y" } else { "ies" }
    );
    {
        use std::fmt::Write as _;
        if !top.is_empty() {
            let _ = write!(message, "; top churn: {}", top.join("; "));
        }
    }
    vec![HealthIssue {
        severity: "warn",
        area: "revisions",
        message,
    }]
}

/// Model budgets exhausted today (informational: falls back to extractive).
pub(crate) fn health_budget_issues(
    conn: &Connection,
    now: i64,
    entries: &[(String, String)],
) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    for task in [
        "ask",
        "research",
        "summary",
        "comparison",
        "cluster",
        "figures",
    ] {
        if strategy_for(entries, task) != "model" {
            continue;
        }
        let limit = task_daily_limit(entries, task);
        let used = task_budget_used(conn, task, now);
        if used >= limit {
            // T61/F30: cluster has no extractive fallback — `generate_cluster_verdict`
            // returns None and the pair job fails for a later retry when the daily
            // budget is spent, and `cluster_candidates` skips same-day-failed pairs
            // until the UTC day boundary. The message must not claim a fallback that
            // does not exist; the other tasks do fall back to extractive.
            let message = if task == "cluster" {
                format!(
                    "{task} daily budget exhausted ({used}/{limit}); candidate pairs are skipped or fail until the UTC day boundary"
                )
            } else {
                format!("{task} daily budget exhausted ({used}/{limit}); using extractive fallback")
            };
            issues.push(HealthIssue {
                severity: "warn",
                area: "budget",
                message,
            });
        }
    }
    issues
}

/// Disk headroom (writes stop at the 10 MiB floor; warn well before).
pub(crate) fn health_disk_issues() -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    match available_kb(&data_dir()) {
        None => issues.push(HealthIssue {
            severity: "error",
            area: "disk",
            message: "disk free unknown (df unavailable); writes blocked".to_string(),
        }),
        Some(kb) => {
            if kb < 100 * 1024 {
                issues.push(HealthIssue {
                    severity: "error",
                    area: "disk",
                    message: format!("only {} MiB free on the data volume", kb / 1024),
                });
            } else if kb < 500 * 1024 {
                issues.push(HealthIssue {
                    severity: "warn",
                    area: "disk",
                    message: format!("{} MiB free on the data volume", kb / 1024),
                });
            }
        }
    }
    issues
}

/// G18: warn when the newest backup is absent or more than two days old.
pub(crate) fn health_backup_issues(
    now: i64,
    mtime: Option<std::time::SystemTime>,
) -> Vec<HealthIssue> {
    match mtime.and_then(|mt| backup_age_days(now, mt)) {
        None => vec![HealthIssue {
            severity: "warn",
            area: "backup",
            message: "no backup yet (rainbow backup or the scheduled timer)".to_string(),
        }],
        Some(age) if age > 2 => vec![HealthIssue {
            severity: "warn",
            area: "backup",
            message: format!("newest backup is {age}d old (warns after 2)"),
        }],
        _ => vec![],
    }
}

/// Health telemetry (owner 2026-12-30): one deterministic detection pass
/// used by both `rainbow health` and the scheduler tick, so regular
/// maintenance and on-demand checks agree. Empty result = healthy.
/// severity is "warn" (worth knowing) or "error" (act on it). Cheap enough
/// to run every tick (a few indexed queries + one df).
#[derive(Clone)]
pub(crate) struct HealthIssue {
    pub(crate) severity: &'static str,
    pub(crate) area: &'static str,
    pub(crate) message: String,
}
