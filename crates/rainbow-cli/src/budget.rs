//! C05: cloud budget telemetry and budget-exhaustion visibility
//! (cloud-plan.md §9, owner requirement 2027-01-01). When the monthly
//! `OpenRouter` cap is approached or hit and the service can no longer run
//! model gists for new stories, telemetry says so plainly, not just
//! silently degrades: a reason-coded log event (`budget_near_limit` at
//! 80% of the cap, `budget_exhausted` at 100%), month-to-date spend vs
//! the cap, percent used, and a backlog count of stories awaiting a model
//! gist. C10 exposes these numbers on the admin port; nothing here writes
//! reader data, prompts, bodies or secrets.
//!
//! Division of brakes (cloud-plan.md §6/§11): the hard daily cap is the
//! atomic `budget_claims` claim taken before each model call (E04, in the
//! crate root); the $25/month cap is enforced key-side on the `OpenRouter`
//! key and *tracked* here - this module reports and warns, it never
//! blocks a call on its own.

use rainbow_config::config_value;
use rainbow_llm::remote::{DEFAULT_MONTHLY_CAP_USD, NEAR_LIMIT_FRACTION};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU8, Ordering};

use crate::{task_budget_used, task_daily_limit};

/// Budget states: nothing to report, near the cap, cap reached.
const STATE_OK: u8 = 0;
const STATE_NEAR: u8 = 1;
const STATE_EXHAUSTED: u8 = 2;

/// The configured monthly spend cap for the summary task:
/// `model.summary.monthly_cap_usd` when it is a finite value in
/// 0.01..=1000 USD, else the owner-confirmed $25/month default
/// (2027-01-01). A zero or negative cap is a typo, not a policy.
pub(crate) fn monthly_cap_usd(entries: &[(String, String)]) -> f64 {
    config_value(entries, "model.summary.monthly_cap_usd")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && (0.01..=1000.0).contains(v))
        .unwrap_or(DEFAULT_MONTHLY_CAP_USD)
}

/// Month-to-date spend (USD) for the summary task: the sum of stored
/// costs (reported actuals and unit-price estimates alike; rows the
/// provider billed nothing for add 0). UTC calendar month, compared with
/// SQLite's own `strftime` so the boundary needs no host clock math.
pub(crate) fn month_spend_usd(conn: &Connection, now_ts: i64) -> f64 {
    conn.query_row(
        "SELECT COALESCE(SUM(cost), 0.0) FROM model_usage WHERE task='summary' AND strftime('%Y-%m', created, 'unixepoch') = strftime('%Y-%m', ?1, 'unixepoch')",
        params![now_ts],
        |r| r.get::<_, f64>(0),
    )
    .unwrap_or(0.0)
}

/// Budget state from month-to-date spend vs the cap: 80% of the cap is
/// the near-limit line (cloud-plan.md §9), 100% is exhausted.
pub(crate) fn budget_state(spend_usd: f64, cap_usd: f64) -> u8 {
    if cap_usd <= 0.0 {
        return STATE_OK;
    }
    if spend_usd >= cap_usd {
        STATE_EXHAUSTED
    } else if spend_usd >= cap_usd * NEAR_LIMIT_FRACTION {
        STATE_NEAR
    } else {
        STATE_OK
    }
}

/// The reason code for a state: the stable event names cloud-plan.md §9
/// pins. Never contains a secret, a body or a path.
pub(crate) fn budget_event_code(state: u8) -> Option<&'static str> {
    match state {
        STATE_NEAR => Some("budget_near_limit"),
        STATE_EXHAUSTED => Some("budget_exhausted"),
        _ => None,
    }
}

/// The state as a stable label for the admin stats and metrics: the same
/// three states, named without the `budget_` event prefix.
pub(crate) fn budget_state_name(spend_usd: f64, cap_usd: f64) -> &'static str {
    match budget_state(spend_usd, cap_usd) {
        STATE_NEAR => "near_limit",
        STATE_EXHAUSTED => "exhausted",
        _ => "ok",
    }
}

/// The event for a state change: only a transition logs, so a long run
/// near the cap says it once, not per job. A drop back to OK (a new
/// month) is silent - there is nothing to warn about.
pub(crate) fn event_for_transition(prev: u8, next: u8) -> Option<&'static str> {
    if next == prev {
        None
    } else {
        budget_event_code(next)
    }
}

/// Stories awaiting a model gist: the stories the gist scheduler would
/// enqueue (significant, not synthetic fixtures, enough text to ground a
/// gist in the feed body or a fetched article) that carry no summary for
/// their current revision. This is the number that shows the owner how
/// much processing the cap is blocking (cloud-plan.md §9).
pub(crate) fn gist_backlog(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM stories s
         LEFT JOIN story_summaries ss ON ss.story_id = s.id AND ss.revision = s.revision
         WHERE s.significance > 0
           AND s.source <> 'Fixture Wire (synthetic)'
           AND ss.story_id IS NULL
           AND (LENGTH(s.body) >= 160
                OR EXISTS (SELECT 1 FROM article_texts at2
                            WHERE at2.story_id = s.id AND LENGTH(at2.body) >= 160))",
        [],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
}

/// Today's (UTC day) call count, token totals and cost for the summary
/// task, from the usage rows only.
fn today_usage(conn: &Connection, now_ts: i64) -> (i64, i64, i64, f64) {
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(prompt_tokens), 0), COALESCE(SUM(completion_tokens), 0), COALESCE(SUM(cost), 0.0) FROM model_usage WHERE task='summary' AND created>=?1",
        params![day_start],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .unwrap_or((0, 0, 0, 0.0))
}

/// Emit the reason-coded budget event when the state changed since the
/// last check in this process. Spend and cap only - no secrets, no
/// bodies, no reader data (cloud-plan.md §9).
pub(crate) fn note_monthly_budget_with(
    conn: &Connection,
    entries: &[(String, String)],
    now_ts: i64,
    last: &AtomicU8,
) {
    let spend = month_spend_usd(conn, now_ts);
    let cap = monthly_cap_usd(entries);
    let next = budget_state(spend, cap);
    let prev = last.load(Ordering::Relaxed);
    if event_for_transition(prev, next).is_none() {
        return;
    }
    last.store(next, Ordering::Relaxed);
    // C10: the transition also joins the admin stats' recent-errors ring
    // (reason code only, no spend figures beyond what the ring's own
    // numbers carry; see cloud-plan.md §9).
    if let Some(code) = budget_event_code(next) {
        crate::admin::note_error(code);
    }
    let pct = if cap > 0.0 { spend / cap * 100.0 } else { 0.0 };
    // C11: the reason-coded event as a JSON line (cloud-plan.md §9): the
    // spend/cap/percent numbers and the stable reason code, nothing else -
    // no secrets, no bodies, no reader data.
    let event = |level: u8, code: &'static str| crate::cloud_logs::LogEvent {
        level,
        event: "budget",
        reason: Some(code.to_string()),
        month_spend_usd: Some(spend),
        monthly_cap_usd: Some(cap),
        percent_used: Some(pct),
        ..Default::default()
    };
    match next {
        STATE_NEAR => {
            crate::cloud_logs::emit(&event(crate::cloud_logs::LEVEL_WARN, "budget_near_limit"));
        }
        STATE_EXHAUSTED => {
            crate::cloud_logs::emit(&event(crate::cloud_logs::LEVEL_ERROR, "budget_exhausted"));
        }
        _ => {}
    }
}

/// The process-wide transition latch: one event per state change per
/// process, so a cap sitting at 85% logs once, not per job.
static LAST_BUDGET_EVENT_STATE: AtomicU8 = AtomicU8::new(STATE_OK);

/// The production entry point: check the monthly cap state after spend
/// may have moved (a usage row stored) or before a model call, and log
/// the event on transition.
pub(crate) fn note_monthly_budget(conn: &Connection, entries: &[(String, String)], now_ts: i64) {
    note_monthly_budget_with(conn, entries, now_ts, &LAST_BUDGET_EVENT_STATE);
}

/// Cents, for spend figures (no float noise in logs or stats).
fn round_cents(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The admin-stats budget block (cloud-plan.md §9; C10 consumes it):
/// month-to-date spend vs cap, percent used, today's calls/tokens/cost,
/// the stories-awaiting-gist backlog, the extractive-fallback count and
/// rate, and today's daily budget used/limit. Aggregate numbers only.
pub(crate) fn budget_telemetry_json(
    conn: &Connection,
    entries: &[(String, String)],
    now_ts: i64,
) -> Value {
    let spend = month_spend_usd(conn, now_ts);
    let cap = monthly_cap_usd(entries);
    let (calls, prompt, completion, today_cost) = today_usage(conn, now_ts);
    let (gists_total, gists_extractive): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN model='extractive' THEN 1 ELSE 0 END), 0) FROM story_summaries",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));
    // Story counts never approach f64's mantissa, and the rate is a
    // display figure; the targeted allow matches the repo's convention.
    #[allow(clippy::cast_precision_loss)]
    let fallback_rate = if gists_total > 0 {
        gists_extractive as f64 / gists_total as f64 * 100.0
    } else {
        0.0
    };
    let percent_used = if cap > 0.0 { spend / cap * 100.0 } else { 0.0 };
    json!({
        "state": budget_state_name(spend, cap),
        "month_spend_usd": round_cents(spend),
        "monthly_cap_usd": round_cents(cap),
        "percent_used": (percent_used * 10.0).round() / 10.0,
        "today_calls": calls,
        "today_prompt_tokens": prompt,
        "today_completion_tokens": completion,
        "today_spend_usd": round_cents(today_cost),
        "gist_backlog": gist_backlog(conn),
        "gists_total": gists_total,
        "gists_extractive": gists_extractive,
        "fallback_rate": (fallback_rate * 10.0).round() / 10.0,
        "daily_budget_used": task_budget_used(conn, "summary", now_ts),
        "daily_budget_limit": task_daily_limit(entries, "summary"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c05_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(rainbow_store::SCHEMA).unwrap();
        conn
    }

    /// A fixed "now" inside a known month, plus the SQL-computed month
    /// start so the month-boundary tests hold whatever the clock says.
    fn c05_month(now_ts: i64) -> (i64, i64) {
        let month_start: i64 = rusqlite::Connection::open_in_memory()
            .unwrap()
            .query_row(
                "SELECT CAST(strftime('%s', datetime(?1, 'unixepoch', 'start of month')) AS INTEGER)",
                params![now_ts],
                |r| r.get(0),
            )
            .unwrap();
        (now_ts, month_start)
    }

    #[test]
    fn c05_month_spend_sums_current_month_only() {
        let conn = c05_conn();
        let now = 1_798_761_600; // 2027-01-01T00:00:00Z-ish; the SQL computes the month
        let (_, month_start) = c05_month(now);
        let in_month = month_start + 3600; // one hour into the month
        let prev_month = month_start - 3600; // one hour before it
        for (created, cost) in [(in_month, 1.5), (in_month + 60, 0.25), (prev_month, 99.0)] {
            conn.execute(
                "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',10,5,?1,?2)",
                params![cost, created],
            )
            .unwrap();
        }
        // A row without cost adds nothing, never a panic.
        conn.execute(
            "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,created) VALUES('summary',1,'m',10,5,?1)",
            params![in_month],
        )
        .unwrap();
        assert!(
            (month_spend_usd(&conn, in_month) - 1.75).abs() < 1e-9,
            "only the current month sums: {}",
            month_spend_usd(&conn, in_month)
        );
    }

    #[test]
    fn c05_budget_state_thresholds() {
        // The 80% near-limit line and the 100% exhausted line (§9).
        assert_eq!(budget_state(0.0, 25.0), STATE_OK);
        assert_eq!(budget_state(19.99, 25.0), STATE_OK);
        assert_eq!(budget_state(20.0, 25.0), STATE_NEAR, "80% is near");
        assert_eq!(budget_state(24.99, 25.0), STATE_NEAR);
        assert_eq!(budget_state(25.0, 25.0), STATE_EXHAUSTED);
        assert_eq!(budget_state(30.0, 25.0), STATE_EXHAUSTED);
        // Events are the reason codes §9 pins.
        assert_eq!(budget_event_code(STATE_NEAR), Some("budget_near_limit"));
        assert_eq!(budget_event_code(STATE_EXHAUSTED), Some("budget_exhausted"));
        assert_eq!(budget_event_code(STATE_OK), None);
        // Only transitions log: a stable state is silent, a new month is
        // silent, a jump straight past the cap logs once.
        assert_eq!(event_for_transition(STATE_NEAR, STATE_NEAR), None);
        assert_eq!(
            event_for_transition(STATE_OK, STATE_NEAR),
            Some("budget_near_limit")
        );
        assert_eq!(
            event_for_transition(STATE_NEAR, STATE_EXHAUSTED),
            Some("budget_exhausted")
        );
        assert_eq!(event_for_transition(STATE_EXHAUSTED, STATE_EXHAUSTED), None);
        assert_eq!(event_for_transition(STATE_EXHAUSTED, STATE_OK), None);
        assert_eq!(
            event_for_transition(STATE_OK, STATE_EXHAUSTED),
            Some("budget_exhausted")
        );
    }

    #[test]
    fn c05_monthly_cap_default_and_override() {
        let (entries, _) = rainbow_config::parse_config("profile = \"cloud\"\n");
        assert_eq!(monthly_cap_usd(&entries), DEFAULT_MONTHLY_CAP_USD);
        let (entries, _) =
            rainbow_config::parse_config("[model]\nsummary.monthly_cap_usd = \"30\"\n");
        assert_eq!(monthly_cap_usd(&entries), 30.0);
        // A zero, negative or unparseable cap is a typo: the default
        // stands rather than a nonsense cap.
        for v in ["0", "-5", "abc"] {
            let (entries, _) = rainbow_config::parse_config(&format!(
                "[model]\nsummary.monthly_cap_usd = \"{v}\"\n"
            ));
            assert_eq!(monthly_cap_usd(&entries), DEFAULT_MONTHLY_CAP_USD, "{v}");
        }
    }

    #[test]
    fn c05_gist_backlog_counts_awaiting_stories() {
        let conn = c05_conn();
        let long = "x".repeat(200);
        let thin = "too short";
        let insert = |conn: &Connection, source: &str, sig: i64, body: &str, revision: i64| {
            conn.execute(
                "INSERT INTO stories(url,title,source,topic,body,significance,revision,published) VALUES(?1,'T',?2,'world',?3,?4,?5,1)",
                params![format!("https://ex.com/{}", conn.last_insert_rowid() + 1000), source, body, sig, revision],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        // (a) significant, thick, no summary: awaiting.
        let a = insert(&conn, "TestWire", 5, &long, 1);
        // (b) significant, thick, current-revision summary: done.
        let b = insert(&conn, "TestWire", 5, &long, 1);
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,created) VALUES(?1,1,'gist','model',1)",
            params![b],
        )
        .unwrap();
        // (c) significant, thin, no article: never enqueued.
        insert(&conn, "TestWire", 5, thin, 1);
        // (d) significant, thin feed body, thick fetched article: awaiting.
        let d = insert(&conn, "TestWire", 5, thin, 1);
        conn.execute(
            "INSERT INTO article_texts(story_id,body,url,fetched,error) VALUES(?1,?2,'https://ex.com/d',1,'')",
            params![d, "y".repeat(400)],
        )
        .unwrap();
        // (e) not significant: not part of the gist backlog.
        insert(&conn, "TestWire", 0, &long, 1);
        // (f) synthetic fixture source: test material, not production.
        insert(&conn, "Fixture Wire (synthetic)", 5, &long, 1);
        // (g) revised story whose summary is stale: awaiting the new gist.
        let g = insert(&conn, "TestWire", 5, &long, 2);
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,created) VALUES(?1,1,'old gist','extractive',1)",
            params![g],
        )
        .unwrap();
        assert_eq!(gist_backlog(&conn), 3, "a, d and g await a model gist");
        // The backlog drops when the story is gisted at its revision.
        // (Story a sits at revision 1, so its gist must too.)
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,created) VALUES(?1,1,'new gist','model',2)",
            params![a],
        )
        .unwrap();
        assert_eq!(gist_backlog(&conn), 2);
    }

    #[test]
    fn c05_telemetry_json_has_the_owner_numbers() {
        let conn = c05_conn();
        let now = 1_798_761_600;
        let (_, month_start) = c05_month(now);
        conn.execute(
            "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',1200,80,0.0003,?1)",
            params![month_start + 60],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,topic,body,significance,revision,published) VALUES('https://ex.com/t','T','TestWire','world',?1,5,1,1)",
            params!["x".repeat(200)],
        )
        .unwrap();
        let (entries, _) = rainbow_config::parse_config("[model]\nsummary.daily_limit = \"7\"\n");
        let v = budget_telemetry_json(&conn, &entries, now);
        assert_eq!(v["month_spend_usd"], json!(0.0));
        assert_eq!(v["monthly_cap_usd"], json!(25.0));
        assert_eq!(v["gist_backlog"], json!(1));
        assert_eq!(v["today_calls"], json!(1));
        assert_eq!(v["today_prompt_tokens"], json!(1200));
        assert_eq!(v["today_completion_tokens"], json!(80));
        assert_eq!(v["daily_budget_limit"], json!(7));
        assert_eq!(v["daily_budget_used"], json!(0));
        assert_eq!(v["gists_total"], json!(0));
        assert_eq!(v["gists_extractive"], json!(0));
        // The month boundary is what decides "today" vs "month-to-date":
        // spend a year ago lands in neither.
        let old = month_start - 400 * 86_400;
        conn.execute(
            "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',10,5,5.0,?1)",
            params![old],
        )
        .unwrap();
        let v = budget_telemetry_json(&conn, &entries, now);
        assert_eq!(
            v["month_spend_usd"],
            json!(0.0),
            "old spend is not month-to-date"
        );
        assert_eq!(v["today_calls"], json!(1), "old calls are not today's");
    }

    #[test]
    fn c05_note_budget_event_latches_per_state() {
        // The latch: the same state never logs twice, a change does.
        let conn = c05_conn();
        let now = 1_798_761_600;
        let (_, month_start) = c05_month(now);
        let last = AtomicU8::new(STATE_OK);
        let entries: Vec<(String, String)> = Vec::new();
        // No spend: OK stays quiet.
        note_monthly_budget_with(&conn, &entries, now, &last);
        assert_eq!(last.load(Ordering::Relaxed), STATE_OK);
        // Spend at 84% of the cap: near-limit latches.
        conn.execute(
            "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',10,5,21.0,?1)",
            params![month_start + 60],
        )
        .unwrap();
        note_monthly_budget_with(&conn, &entries, now, &last);
        assert_eq!(last.load(Ordering::Relaxed), STATE_NEAR);
        // Same state again: no change (the event already logged once).
        note_monthly_budget_with(&conn, &entries, now, &last);
        assert_eq!(last.load(Ordering::Relaxed), STATE_NEAR);
        // Spend past the cap: exhausted latches over near.
        conn.execute(
            "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',10,5,6.0,?1)",
            params![month_start + 120],
        )
        .unwrap();
        note_monthly_budget_with(&conn, &entries, now, &last);
        assert_eq!(last.load(Ordering::Relaxed), STATE_EXHAUSTED);
    }
}
