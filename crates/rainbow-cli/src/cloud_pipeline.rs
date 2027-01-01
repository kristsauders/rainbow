//! C06: the cloud gist pipeline - fetch, summarize, discard (cloud-plan.md
//! §3.3, docs/legal-notes.md "the two disciplines").
//!
//! The cloud build runs exactly one model task: the gist (summary). For
//! each gist-eligible story it fetches the full article text through the
//! existing guarded fetcher - but only when the source has not signalled an
//! AI/TDM opt-out (the `[cloud] ai_optout_domains` list, robots.txt TDM
//! directives and the `Content-Signal` response header; see
//! `rainbow_fetch::tdm` for the conservative unclear-reservation rule) -
//! sends the trimmed text to the configured model with C05's call shape,
//! validates the reply with the existing grounding guards, stores only the
//! gist (plus the short validated quotes the format carries), and then
//! clears the full body: `stories.body` and the `article_texts` row are
//! emptied in the same transaction that commits the gist. Full text is
//! never written to the cloud database and never served.
//!
//! When the model is unavailable, the budget is exhausted or the reply
//! fails validation, the existing extractive gist is stored instead; the
//! reader never waits on a model. When the source is opted out, no full
//! text is fetched at all: the gist (if any) is extractive, grounded on
//! the feed body the publisher already delivered.
//!
//! Decision (C06, recorded in docs/build/cloud-worker-notes.md): the cloud
//! gist is a plain gist. Timeline data from a summary@3 reply is dropped,
//! not kept inside the gist payload - the plan's proposal - so the cloud
//! card stays simple and no dated expression travels beyond the gist
//! prose and its short validated quotes.
//!
//! Everything here is cloud-build only (`#[cfg(feature = "cloud")]` at the
//! module declaration) and the discard behaviour additionally requires
//! `profile = "cloud"` at runtime, mirroring C04's remote-selection gate:
//! the local binary never compiles or runs this path.

use crate::{
    article_body, article_fetch_config, config_entries, generate_summary_from_body,
    has_full_article, ingest_limits,
};
use rainbow_config::profile_value;
use rainbow_core::Story;
use rainbow_extract::extract_article;
use rainbow_fetch::{
    check_url, header_value,
    robots::{robots_allows, robots_text_for},
    tdm,
};
use rusqlite::Connection;

/// The robots.txt fetch timeout for the TDM checks (seconds), the same
/// bound the article fetch path already uses for its robots check.
const ROBOTS_TIMEOUT_SECS: u64 = 10;

/// C06: the gist pipeline and its discard discipline apply when the running
/// profile is the cloud posture. The cloud binary refuses any other profile
/// at startup; the check keeps the local build with a `cloud` profile
/// config on local behaviour (C04's selection gate, same shape).
pub(crate) fn cloud_profile_active(entries: &[(String, String)]) -> bool {
    profile_value(entries) == "cloud"
}

/// The `[cloud] ai_optout_domains` config list: bare publisher domains
/// (validated in rainbow-config) with a TDM/AI opt-out, lowercased. Empty
/// when the key is absent or empty.
pub(crate) fn ai_optout_domains(entries: &[(String, String)]) -> Vec<String> {
    rainbow_config::config_value(entries, "cloud.ai_optout_domains")
        .unwrap_or_default()
        .split(',')
        .map(|d| d.trim().to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .collect()
}

/// The lowercase host of a URL without brackets or port (the canonical
/// authority parser; `None` for anything the guard would refuse).
fn url_host(url: &str) -> Option<String> {
    rainbow_fetch::parse_http_target(url)
        .ok()
        .map(|(host, _)| host)
}

/// Does the story URL's domain sit in the opt-out list? Exact match or a
/// subdomain of a listed domain; a lookalike (`notoptout.example`,
/// `optout.example.evil.test`) never matches.
pub(crate) fn domain_is_opted_out(url: &str, domains: &[String]) -> bool {
    let Some(host) = url_host(url) else {
        return false;
    };
    domains
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Why full text must not be fetched for this story's gist, if it must not.
///
/// `None` means the pipeline may fetch: the domain is not in the opt-out
/// list and robots.txt carries no AI/TDM reservation (a robots.txt that
/// cannot be fetched is no signal - the documented fail-open; the SSRF
/// guard still fails closed on the fetch itself). The reason codes are
/// stable and carry no article text, so they are safe to log.
pub(crate) fn gist_fetch_block_reason(url: &str, entries: &[(String, String)]) -> Option<String> {
    if domain_is_opted_out(url, &ai_optout_domains(entries)) {
        return Some("ai_optout_domain".to_string());
    }
    if let Some(text) = robots_text_for(url, ROBOTS_TIMEOUT_SECS)
        && let Some(reason) = tdm::robots_tdm_optout(&text)
    {
        return Some(reason);
    }
    None
}

/// The guarded fetch for one gist: every existing guard (URL check, SSRF-
/// pinned hop-by-hop fetch, size cap, robots crawl etiquette) plus the TDM
/// checks - the opt-out list and robots directives before the request, the
/// `Content-Signal` response header after it (the header rides the article
/// response, so an opt-out there is discovered as the body arrives and the
/// body is dropped unparsed and unstored). Returns the cleaned article
/// text and never writes it anywhere: the caller holds it in memory for
/// the gist and the discard discipline bounds retention.
pub(crate) fn fetch_gist_article(
    url: &str,
    entries: &[(String, String)],
) -> Result<String, String> {
    // 1. The operator's known opt-outs: never fetch, never even try.
    if domain_is_opted_out(url, &ai_optout_domains(entries)) {
        return Err("ai_optout_domain".to_string());
    }
    // 2. The ordinary crawl etiquette (unchanged: fail-open by design).
    if !robots_allows(url, ROBOTS_TIMEOUT_SECS) {
        return Err("robots.txt disallows this URL".to_string());
    }
    // 3. TDM reservations in robots.txt (cached text; None = no signal).
    if let Some(text) = robots_text_for(url, ROBOTS_TIMEOUT_SECS)
        && let Some(reason) = tdm::robots_tdm_optout(&text)
    {
        return Err(reason);
    }
    // 4. The fetch itself: the existing SSRF guard, unchanged.
    check_url(url)?;
    let (status, headers, body) =
        rainbow_fetch::fetch_hop_by_hop(url, &[], ingest_limits().0).map_err(|e| e.to_string())?;
    if !status.to_string().starts_with('2') {
        return Err(format!("HTTP {status}"));
    }
    // 5. The response's own signal: an AI/TDM opt-out drops the body here,
    //    before parsing or storage (the bytes arrived, then were discarded).
    if let Some(reason) = tdm::content_signal_optout(header_value(&headers, "content-signal")) {
        return Err(reason);
    }
    if body.is_empty() {
        return Err("empty response".to_string());
    }
    let html = String::from_utf8_lossy(&body).into_owned();
    extract_article(&html).ok_or_else(|| "no clean article text found".to_string())
}

/// The cloud gist job for one story: decide the grounding text (opt-out
/// checks first, then the guarded fetch), run the summary path on it, and
/// return the gist exactly as `generate_summary` would - with one cloud
/// deviation recorded in the module doc: the timeline is dropped (plain
/// gist). `None` means no grounded gist is possible (thin text, guard or
/// model failure); the job layer records the failure.
pub(crate) fn cloud_summary(
    conn: &Connection,
    story: &Story,
) -> Option<(String, String, String, Vec<String>, String)> {
    let entries = config_entries();
    cloud_summary_with_fetch(conn, story, &entries, &|url| {
        fetch_gist_article(url, &entries)
    })
}

/// The testable core of [`cloud_summary`]: the fetch step is injected so
/// the unit tests can drive the opt-out and discard paths without the
/// network (the production closure is the guarded `fetch_gist_article`).
pub(crate) fn cloud_summary_with_fetch(
    conn: &Connection,
    story: &Story,
    entries: &[(String, String)],
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Option<(String, String, String, Vec<String>, String)> {
    // The grounding text: full article text when permitted, otherwise the
    // feed body the publisher already delivered (extractive-only, the
    // card's opt-out acceptance).
    let mut skip_reason: Option<String> = None;
    let fetched: Option<String> = if let Some(reason) = gist_fetch_block_reason(&story.url, entries)
    {
        skip_reason = Some(reason);
        None
    } else if !article_fetch_config(entries).0 {
        // fetch.articles.enabled is off: the operator did not ask for
        // full-article fetching, so none happens (stored text included).
        skip_reason = Some("fetch_articles_disabled".to_string());
        None
    } else if let Some(text) = article_body(conn, story.id) {
        // A full text already stored (a legacy row): reuse it instead of
        // re-fetching; the discard step empties it after the gist.
        Some(text)
    } else {
        match fetch(&story.url) {
            Ok(text) => Some(text),
            Err(e) => {
                skip_reason = Some(e);
                None
            }
        }
    };
    if let Some(reason) = &skip_reason {
        // Reason code only - never the key, never a body (cloud-plan.md §4).
        // C11: the JSON line carries the sanitized reason and no story id
        // (ids collapse, like every log label); free-text fetch errors
        // become `other` through the ring sanitizer.
        crate::cloud_logs::note_event(
            crate::cloud_logs::LEVEL_WARN,
            "gist_grounding_fallback",
            reason,
        );
        // C10: the same reason code joins the admin stats' recent-errors
        // ring; the ring's sanitizer drops anything that is not a stable
        // code shape (no URLs, free text or addresses).
        crate::admin::note_error(reason);
    }
    // Prefer the fetched full text when it is thick enough to ground a
    // gist; otherwise fall back to the stored feed body (which may itself
    // be thin, in which case no gist is possible and the job fails).
    let body = match fetched {
        Some(text) if text.chars().count() >= 160 => text,
        _ => story.body.clone(),
    };
    let (gist, model, citations, _timeline, sentence_citations) =
        generate_summary_from_body(entries, conn, story, &body)?;
    // C06 decision: plain gist - the timeline never rides a cloud card.
    Some((gist, model, citations, Vec::new(), sentence_citations))
}

/// Clear a story's full text after its gist is stored: `stories.body` is
/// emptied and the `article_texts` row (with its search-index entry) is
/// removed. Runs in the same transaction that commits the gist, so a story
/// can never sit with both a gist and a stored full body. Never fails
/// silently: the job layer treats an error as a lost commit and retries.
pub(crate) fn discard_full_text(conn: &Connection, story_id: i64) -> Result<(), String> {
    conn.execute("UPDATE stories SET body='' WHERE id=?1", [story_id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM article_texts WHERE story_id=?1", [story_id])
        .map_err(|e| e.to_string())?;
    // Keep the article-text search index in step (the same discipline
    // write_article_success follows); the contentless table tolerates a
    // missing row.
    let _ = conn.execute("DELETE FROM article_fts WHERE rowid=?1", [story_id]);
    Ok(())
}
