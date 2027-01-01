//! ingest seam (G19, moved verbatim out of main.rs).

use crate::{
    FetchJob, FetchOutcome, OutcomeSlot, SharedResults, article_fetch_config, auto_prune_if_due,
    collapse_feed_items, config_entries, data_dir, disk_writes_ok, err_exit, has_full_article,
    ingest_limits, is_forum_thread, maybe_fetch_article, now, open_db, record_feed_note,
    record_source_health, seed,
};
use rainbow_core::strip_tags;
use rainbow_extract::parse_feed;
use rainbow_fetch::fetch_conditional;
use rainbow_store::{StoryWrite, insert_story};
use rusqlite::{Connection, params};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// R01: anonymous browser harvesting (architecture §6). Every denial is
/// final: there is no fallback to another fetch path, because silently
/// switching paths would hide a refusal the owner is entitled to see.
/// - opt-in: off unless `fetch.browser.enabled = true`
/// - no credentials: URLs with userinfo are refused, nothing is submitted
/// - enforcement: the request must also pass [`crate::proxy::browser_request_ok`]
///   (allow-list + the shared SSRF guard), which the built-in loopback proxy
///   re-applies to every request the browser makes, not just this one.
pub(crate) fn browser_policy(entries: &[(String, String)], url: &str) -> Result<(), String> {
    let enabled = entries
        .iter()
        .any(|(k, v)| k == "fetch.browser.enabled" && v == "true");
    if !enabled {
        return Err(
            "browser harvesting is off by default (opt-in via fetch.browser.enabled)".into(),
        );
    }
    crate::proxy::browser_request_ok(entries, url.trim()).map(|_| ())
}

pub(crate) fn browser_binary() -> Option<String> {
    [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
    ]
    .into_iter()
    .find(|bin| {
        Command::new(bin)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
    .map(str::to_string)
}

/// One anonymous navigation in a throwaway profile through the
/// configured proxy. Returns the rendered text or an error; never
/// falls back to curl or any other path.
pub(crate) fn browser_fetch(
    conn: &Connection,
    entries: &[(String, String)],
    url: &str,
) -> Result<String, String> {
    browser_policy(entries, url)?;
    let Some(bin) = browser_binary() else {
        return Err(
            "no chromium/google-chrome binary found; browser harvesting unavailable (no fallback)"
                .into(),
        );
    };
    // The built-in loopback proxy enforces the allow-list and SSRF rules on
    // every request the browser makes (architecture §6), not just this URL.
    let proxy = crate::proxy::BrowserProxy::start(entries.to_vec())?;
    let profile = std::env::temp_dir().join(format!("rb-browser-{}-{}", std::process::id(), now()));
    let _ = std::fs::create_dir_all(&profile);
    let _ = conn.execute(
        "INSERT INTO browser_log(url,ok,created) VALUES(?1,0,?2)",
        params![url, now()],
    );
    let log_id = conn.last_insert_rowid();
    let out = Command::new(bin)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-background-networking",
            "--disable-sync",
            "--virtual-time-budget=15000",
            &format!("--user-data-dir={}", profile.to_string_lossy()),
            &format!("--proxy-server=http://127.0.0.1:{}", proxy.port()),
            "--dump-dom",
            url,
        ])
        .output();
    proxy.stop();
    let _ = std::fs::remove_dir_all(&profile);
    // Persist what the proxy refused during this navigation (off-list or
    // private targets, blocked redirects, mutating methods) so the owner can
    // see the enforcement at work; the proxy itself stays database-free.
    log_browser_denials(conn, &proxy.denials());
    let out = out.map_err(|e| format!("browser navigation failed: {e}; no fallback"))?;
    let ok = out.status.success() && !out.stdout.is_empty();
    let _ = conn.execute(
        "UPDATE browser_log SET ok=?2 WHERE id=?1",
        params![log_id, i64::from(ok)],
    );
    if !ok {
        return Err(format!(
            "browser navigation failed (exit {:?}); no fallback",
            out.status.code()
        ));
    }
    Ok(strip_tags(&String::from_utf8_lossy(&out.stdout)))
}

/// Record proxy denials as failed `browser_log` rows (ok=0). Bounded by the
/// proxy's denial cap and pruned by the same retention window as every other
/// `browser_log` row, so the audit cannot grow without bound.
pub(crate) fn log_browser_denials(conn: &Connection, denials: &[String]) {
    for target in denials {
        let _ = conn.execute(
            "INSERT INTO browser_log(url,ok,created) VALUES(?1,0,?2)",
            params![target, now()],
        );
    }
}

pub(crate) fn cmd_browse(args: &[String]) {
    let Some(url) = args.first() else {
        eprintln!("usage: rainbow browse <url>   # anonymous, opt-in, allow-listed only");
        std::process::exit(2);
    };
    let conn = open_db();
    match browser_fetch(&conn, &config_entries(), url) {
        Ok(text) => println!("{}", text.chars().take(2000).collect::<String>()),
        Err(e) => err_exit(&e),
    }
}

/// Explicit `ingest <url>` resolves name/topic from the registered
/// source when the URL matches one, so stories land under the source
/// name and its topic instead of the bare URL and "world" (the
/// scheduler path already does this; the explicit path used to bypass
/// it, which stored Gödel's Lost Letter stories under the feed URL).
/// Unregistered URLs keep the old behaviour.
pub(crate) fn source_identity(conn: &Connection, url: &str) -> (String, String) {
    conn.query_row("SELECT name, topic FROM sources WHERE url=?1", [url], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })
    .unwrap_or_else(|_| (url.to_string(), "world".to_string()))
}

#[allow(clippy::too_many_lines)]
pub(crate) fn cmd_ingest(args: &[String]) -> bool {
    if !disk_writes_ok(&data_dir()) {
        eprintln!("low disk: refusing ingest writes; feed reads unaffected");
        return false;
    }
    let conn = open_db();
    let urls: Vec<String> = args
        .iter()
        .filter(|a| a.starts_with("http"))
        .cloned()
        .collect();
    let mut jobs: Vec<(String, String, String, i64)> = urls
        .into_iter()
        .map(|u| {
            let (name, topic) = source_identity(&conn, &u);
            (u.clone(), name, topic, 0)
        })
        .collect();
    if jobs.is_empty() {
        // Poll configured sources; on empty store, seed fixtures so first launch is readable.
        let rows: Vec<(String, String, String, i64)> =
            match conn.prepare("SELECT url,name,topic,next_retry FROM sources WHERE enabled=1") {
                Ok(mut st) => st
                    .query_map([], |r| {
                        Ok((
                            r.get::<usize, String>(0)?,
                            r.get::<usize, String>(1)?,
                            r.get::<usize, String>(2)?,
                            r.get::<usize, i64>(3).unwrap_or(0),
                        ))
                    })
                    .map_or_default(|it| it.filter_map(Result::ok).collect()),
                Err(_) => Vec::new(),
            };
        jobs = rows;
        if jobs.is_empty() {
            seed(&conn);
            println!("No sources configured; seeded local fixture corpus.");
            return true;
        }
    }
    // T21: bounded parallel fetch (3 workers), sequential single-writer apply.
    let now_ts = now();
    let mut pending: Vec<FetchJob> = Vec::new();
    for (url, name, topic, next_retry) in &jobs {
        if url.contains("fixture.rainbow.local") {
            eprintln!("{url}: fixture source, skipped (no network fetch)");
            continue;
        }
        if args.is_empty() && *next_retry > now_ts {
            println!(
                "{url}: skipped (backoff, retry in {}s)",
                next_retry - now_ts
            );
            continue;
        }
        let (etag, last_modified): (String, String) = conn
            .query_row(
                "SELECT etag, last_modified FROM sources WHERE url=?1",
                params![url],
                |r| Ok((r.get(0).unwrap_or_default(), r.get(1).unwrap_or_default())),
            )
            .unwrap_or_default();
        pending.push(FetchJob {
            url: url.clone(),
            name: name.clone(),
            topic: topic.clone(),
            etag,
            last_modified,
        });
    }
    let pending = Arc::new(pending);
    let results: SharedResults = Arc::new(Mutex::new((0..pending.len()).map(|_| None).collect()));
    let workers = pending.len().clamp(1, 3);
    let mut handles = Vec::new();
    for w in 0..workers {
        let pending = Arc::clone(&pending);
        let results = Arc::clone(&results);
        handles.push(std::thread::spawn(move || {
            let mut i = w;
            while i < pending.len() {
                let job = &pending[i];
                let res =
                    fetch_conditional(&job.url, &job.etag, &job.last_modified, ingest_limits().0);
                if let Ok(mut slots) = results.lock() {
                    slots[i] = Some(res);
                }
                i += workers;
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let (_timeout_secs, max_per_feed) = ingest_limits();
    let (articles_enabled, mut articles_left) = article_fetch_config(&config_entries());
    // C06: the cloud profile never stores full article text. The gist
    // pipeline fetches article text on demand (opt-out checked) and
    // discards it after the gist, so the per-ingest storing fetch stays
    // off here; the local path is unchanged.
    #[cfg(feature = "cloud")]
    let cloud = crate::cloud_pipeline::cloud_profile_active(&config_entries());
    #[cfg(not(feature = "cloud"))]
    let cloud = false;
    let mut new_count = 0;
    let mut revised_count = 0;
    let mut unchanged_count = 0;
    let mut outcomes: Vec<OutcomeSlot> = results
        .lock()
        .map_or_default(|mut g| g.iter_mut().map(Option::take).collect());
    for (i, job) in pending.iter().enumerate() {
        let Some(outcome) = outcomes.get_mut(i).and_then(Option::take) else {
            continue;
        };
        let url = &job.url;
        let name = &job.name;
        let topic = &job.topic;
        match outcome {
            Ok(FetchOutcome::Fresh(body, etag, lm)) => {
                record_source_health(&conn, url, "ok", &etag, &lm);
                let mut items = parse_feed(&body, name, topic);
                let parsed = items.len();
                // J2: forum discussion threads are not news items.
                let threads = items
                    .iter()
                    .filter(|it| is_forum_thread(url, &it.title))
                    .count();
                if threads > 0 {
                    items.retain(|it| !is_forum_thread(url, &it.title));
                    eprintln!("{url}: skipped {threads} forum thread item(s)");
                }
                let (items, collapsed, unkeyed) = collapse_feed_items(items);
                // H1: the anomaly outlives the stderr warning; it is
                // recorded per source and cleared on the next clean fetch.
                let note = if collapsed > 0 || unkeyed > 0 {
                    format!("{collapsed} share a link, {unkeyed} without one")
                } else {
                    String::new()
                };
                if !note.is_empty() {
                    eprintln!("{url}: warning: {note}; kept one per link");
                }
                record_feed_note(&conn, url, &note);
                for it in items.iter().take(max_per_feed) {
                    match insert_story(&conn, it) {
                        Ok(StoryWrite::New) => new_count += 1,
                        Ok(StoryWrite::Revised) => revised_count += 1,
                        Ok(StoryWrite::Unchanged) => unchanged_count += 1,
                        // Not stored: skip the article fetch for it.
                        Err(_) => continue,
                    }
                    if articles_enabled && articles_left > 0 && !cloud {
                        let sid: Option<i64> = conn
                            .query_row("SELECT id FROM stories WHERE url=?1", [&it.url], |r| {
                                r.get(0)
                            })
                            .ok();
                        if let Some(sid) = sid
                            && !has_full_article(&conn, sid)
                        {
                            let _ = maybe_fetch_article(&conn, sid, &it.url);
                            articles_left -= 1;
                        }
                    }
                }
                println!("{url}: {parsed} stories");
            }
            Ok(FetchOutcome::NotModified) => {
                record_source_health(&conn, url, "not-modified", "", "");
                println!("{url}: not modified (304)");
            }
            Err(e) => {
                record_source_health(&conn, url, &format!("error: {e}"), "", "");
                eprintln!("{url}: skipped ({e})");
            }
        }
    }
    println!(
        "Ingest complete: {new_count} new, {revised_count} revised, {unchanged_count} unchanged (deduped by URL)."
    );
    // T72: a scheduled poll can bring in old-dated items; run the retention
    // prune at the end so they respect the window. A manual `ingest <url>`
    // does not prune. auto_prune_if_due is idempotent within a tick, so the
    // scheduler calling both is harmless.
    if args.is_empty() {
        auto_prune_if_due(&conn, now_ts);
    }
    true
}
