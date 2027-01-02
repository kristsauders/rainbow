//! HTTP routing: the request dispatch and route handlers (G19 step 2, moved
//! verbatim out of main.rs).
use crate::{
    CSS, EMBEDDING_MODEL, HEAD_ONLY, JS, PAGE_SIZE, PWA_APPLE_ICON, PWA_ICON_192, PWA_ICON_512,
    PWA_ICON_SVG, PWA_MANIFEST, SEARCH_PAGE_SIZE, SEARCH_RANK_CAP, TcpStream, Value, active_visit,
    anchor_page, assets_html, background_html, card_inner, changed_since_read, comparison_for,
    comparison_html, config_entries, correction_notice, deck_summary, detect_trends, display_body,
    enqueue_job, ensure_visit, esc, exhaustion_state, feature_enabled, figures_html_for_story,
    get_story, gist_html, gists_for, gravity_move_reason, has_full_article, host_without_port,
    is_local_host, iso_day, job_active_or_failed_today, json, keywords, layout_script,
    load_stories_by_ids, load_stories_lite, load_stories_sorted, model_same_set, now, open_db,
    open_original_button, page, page_with_head, pager_html, paragraphs, parse_request, plain_text,
    query_params, quotes_for, quotes_html_for, read_map, read_next_html, readable_body,
    reading_time, related_html, related_versions_same, relative_time, render_feed_cards,
    research_result, respond, respond_bytes_extra, respond_not_found, respond_redirect,
    respond_with_extra, route_label, safe_snippet, scheduler_config, search_article_fts,
    search_fts, search_ranked, set_api_route, stats, stories_for_ranked_ids, story_timeline,
    suggested_questions_for, summary_for, topic_feed_html, url_encode, visit_page_ids,
    warm_head_jobs, welcome_panel_html, what_changed_html, why_clustered, why_structured,
};
// C03: the local /topics tiles come from `topic_tiles`; the cloud topics
// page builds its picker from the same helper inside render.rs, so the
// router only needs the import in the local build.
#[cfg(not(feature = "cloud"))]
use crate::topic_tiles;
// C01: imports only the local-only routes use. The cloud feature compiles
// those routes out (below), so these names go with them.
#[cfg(not(feature = "cloud"))]
use crate::{
    ASK_RATE, ASK_RATE_LIMIT, ByteRange, DISCOVER_RATE, DISCOVER_RATE_LIMIT, MAX_PREFERENCE_TOPIC,
    MAX_QUESTION_CHARS, PAIR_RATE, RESEARCH_RATE, RESEARCH_RATE_LIMIT, SECURITY_HEADERS, Story,
    Write, add_source_packs, add_source_row, ask, chat_completion, chat_completion_stream,
    consume_pairing, data_dir, delete_source, diary_html, discover_source_feeds, enqueue_research,
    head_only, install_opml, issue_session, listen_cache_key, listen_segments, mark_read,
    mark_seen, media_content_type, opml_export, pair_page_html, pairing_valid, params,
    parse_byte_range, preferences_html, prompt_for, provider_for, record_feedback,
    remove_preference, reset_learned_state, reset_source_backoff, resolve_strategy, safe_asset_rel,
    save_story, saved_ids, set_preference, settings_html, sources_html, sse_event, sse_open,
    stream_bounded, task_daily_limit, toggle_source, undo_diary, unsave_story,
};
// C02: the cloud route surface uses its own presentation seam (minimal
// story page, gist-card search); those live in render.rs behind the same
// feature. C12 adds the About/Privacy pages and their config links.
#[cfg(feature = "cloud")]
use crate::{
    CloudSiteLinks, ROBOTS_TXT, about_html, cloud_search_html, cloud_story_html, cloud_topics_html,
    privacy_html,
};

/// Preference topics are learned labels, not free text: the API bounds
/// them (after trimming) so a client cannot store arbitrarily large
/// strings in preferences/diary. C01: preferences are a local-only
/// surface (the cloud filters topics client-side), so the helper and its
/// routes are compiled out of the cloud build.
#[cfg(not(feature = "cloud"))]
fn preference_topic_ok(topic: &str) -> bool {
    !topic.is_empty() && topic.chars().count() <= MAX_PREFERENCE_TOPIC
}

#[cfg(not(feature = "cloud"))]
fn preference_topic_error() -> String {
    json!({"error": format!("topic must be 1-{MAX_PREFERENCE_TOPIC} characters")}).to_string()
}

/// The feature flags `/stats` reports (owner 2027-01-01). Kept explicit so
/// the snapshot is a stable contract; a flag added to code but not here is
/// simply not reported. C01: `/stats` is local-only (the cloud exposes no
/// public stats), so the list is compiled out with it.
#[cfg(not(feature = "cloud"))]
pub(crate) const KNOWN_FEATURES: [&str; 12] = [
    "gravity",
    "forms",
    "voices",
    "ask_questions",
    "ask_stream",
    "content_visibility",
    "prefetch",
    "header_autohide",
    "why_view",
    "mobile_headlines",
    "lemmy_threads",
    "images",
];

/// C12: the site links for the About/Privacy pages, read from the
/// `[cloud]` config knobs. An empty string counts as unset (the page then
/// carries its placeholder line); the shapes themselves are refused by
/// `validate` (base/download https, contact https or mailto), so the
/// renderer only ever sees clean values.
#[cfg(feature = "cloud")]
fn cloud_site_links(entries: &[(String, String)]) -> CloudSiteLinks {
    let opt =
        |key: &str| rainbow_config::config_value(entries, key).filter(|v| !v.trim().is_empty());
    CloudSiteLinks {
        base: opt("cloud.base_url"),
        contact: opt("cloud.contact_url"),
        download: opt("cloud.download_url"),
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn handle(stream: &mut TcpStream) {
    // Owner 2027-01-01: aggregate request telemetry. The route label is
    // set inside `handle_inner` (ids collapsed to `{id}`); the wrapper
    // records count + latency once the response is written.
    let t0 = std::time::Instant::now();
    handle_inner(stream);
    // as_millis() is u128; clamp into u64 without a lossy cast.
    let ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Some(route) = LAST_ROUTE.with(|r| r.borrow().clone()) {
        stats::record(&route, ms);
        // C11: the privacy-safe request log line and the bounded metrics
        // rollup (cloud build only; the local build compiles nothing here).
        #[cfg(feature = "cloud")]
        cloud_request_done(&route, ms);
    }
}

/// C11: one finished request: the metrics always see it (every request
/// counts, assets included), the log line sees it too - except static asset
/// requests, which are sampled 1 in 100 because they are the flood surface
/// (the card leaves the rate open; 1% keeps the journal useful under a bot
/// flood). The fields are the closed allowlist of [`crate::cloud_logs`]:
/// collapsed route label, status, duration, bytes, cache state - never an
/// IP, a user agent, a query, a header, a body or a secret.
#[cfg(feature = "cloud")]
fn cloud_request_done(route: &str, ms: u64) {
    let meta = crate::cloud_logs::take_resp_meta();
    if meta.status == 0 {
        // No response was written (an EOF before a full request, say):
        // nothing to log or count.
        return;
    }
    crate::cloud_metrics::record(crate::now(), route, meta.status, ms, meta.bytes, meta.cache);
    if crate::cloud_logs::is_static_asset(route) && !crate::cloud_logs::asset_line_sampled() {
        return;
    }
    crate::cloud_logs::request_event(route, meta.status, ms, meta.bytes, meta.cache);
}

thread_local! {
    static LAST_ROUTE: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// C08: store a freshly rendered page under the sealed cache key (when
/// this request was planned cacheable) and serve it with the CDN
/// contract; without a plan the page goes out under the default
/// no-cache, exactly as before C08. The strong `ETag` is the hash of
/// the exact bytes stored, so the cached bytes and the served bytes can
/// never drift apart.
#[cfg(feature = "cloud")]
fn sealed_render_response(
    stream: &mut TcpStream,
    html: &str,
    sealed: Option<&crate::sealed_cache::SealedPlan>,
    headers: &std::collections::HashMap<String, String>,
) {
    let Some(plan) = sealed else {
        respond(stream, 200, "text/html; charset=utf-8", html);
        return;
    };
    let etag = crate::sealed_cache::etag_for(html);
    crate::sealed_cache::cache().put(
        &plan.key,
        plan.window.index,
        std::sync::Arc::from(html),
        etag.clone(),
    );
    crate::serve_sealed_html(
        stream,
        html,
        &etag,
        plan.window.secs,
        "miss",
        headers.get("if-none-match").map(String::as_str),
    );
}

#[allow(clippy::too_many_lines)]
fn handle_inner(stream: &mut TcpStream) {
    let (method, target, body, headers) = match parse_request(stream) {
        Ok(Some(v)) => v,
        Ok(None) => return,
        Err(()) => {
            respond(stream, 400, "text/plain; charset=utf-8", "bad request");
            return;
        }
    };
    HEAD_ONLY.with(|c| c.set(method == "HEAD"));
    // T76: /api/ requests carry their normalized route label on every
    // response (including the pre-dispatch 403s), so health scripts and
    // logs can group by route without story ids in headers.
    let route_path = target.split('?').next().unwrap_or("/");
    LAST_ROUTE.with(|r| *r.borrow_mut() = Some(route_label(route_path)));
    if route_path.starts_with("/api/") {
        set_api_route(Some(route_label(route_path)));
    }
    // X01: assets from a non-loopback peer need a live pairing code.
    // C01: peer identity only feeds local pairing and rate-limited
    // routes. C09: the cloud build reads the peer too, but only as the
    // in-memory rate-limit key (never logged); the request body is
    // rejected there rather than parsed, since no mutation routes exist.
    let peer_addr = stream.peer_addr().ok();
    #[cfg(not(feature = "cloud"))]
    let peer_local = peer_addr.is_some_and(|a| a.ip().is_loopback());
    // T70: rate-limit windows key by peer IP; a peer whose address cannot be
    // read shares the loopback bucket as a fail-safe.
    #[cfg(not(feature = "cloud"))]
    let peer_ip = peer_addr.map_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), |a| {
        a.ip()
    });
    // C09: the read-only origin guard's client key. The peer address, or
    // the edge's forwarded address when `cloud.trust_forwarded_for` is on
    // (Azure Front Door Standard, owner decision 2027-01-01). Used as a
    // map key only - never logged (cloud-plan.md §4).
    #[cfg(feature = "cloud")]
    let client_ip = crate::cloud_rate::client_key(
        &headers,
        peer_addr.map(|a| a.ip()),
        crate::cloud_rate::trust_forwarded_for(),
    );
    // I07: Host must be loopback or a private LAN address; POST Origin,
    // when present, must match the full Host authority including port
    // (blocks cross-site and cross-port mutation).
    let host_header = headers
        .get("host")
        .map_or_else(String::new, |h| h.trim().to_string());
    // C20 (2027-01-02, live finding on the first edge deploy): the local
    // I07 guard rejected the public hostname Front Door sends (the site
    // host www.meadow.news, or the endpoint's *.azurefd.net default host)
    // with 403 "forbidden host", so the edge could not serve the origin.
    // The guard's job (cross-site/cross-port mutation and DNS rebinding
    // against a local app) does not exist in the cloud build: GET/HEAD
    // only, no cookies, no per-user state, reachable only from the edge
    // (NSG). The local build keeps the guard unchanged.
    #[cfg(not(feature = "cloud"))]
    {
        let host = host_without_port(&host_header);
        if !is_local_host(&host) {
            respond(stream, 403, "text/plain", "forbidden host");
            return;
        }
    }
    // C09: the read-only public boundary (cloud-plan.md §4). Only GET and
    // HEAD are accepted on any route - everything else (POST, OPTIONS,
    // PUT, ...) is a 405 with the Allow list, never silently allowed -
    // and no request bodies exist on this surface. The method gate runs
    // before routing, so removed mutation routes answer 405 too.
    #[cfg(feature = "cloud")]
    if method != "GET" && method != "HEAD" {
        crate::respond_method_not_allowed(stream);
        return;
    }
    #[cfg(feature = "cloud")]
    if !body.is_empty() {
        respond(stream, 400, "text/plain; charset=utf-8", "bad request");
        return;
    }
    // C09: the catch-all token bucket (in memory, keyed by client address,
    // never logged): the abusable-path backstop on top of the sealed
    // cache, so floods of anything - unsealed pages, 404s, ?refresh= -
    // cannot outrun the origin. /search adds its own tighter bucket.
    #[cfg(feature = "cloud")]
    if !crate::cloud_rate::allow_global(client_ip) {
        crate::respond_rate_limited(stream);
        return;
    }
    if method == "POST"
        && let Some(origin) = headers.get("origin")
    {
        let authority = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
            .and_then(|rest| rest.split('/').next());
        if !authority.is_some_and(|a| a.eq_ignore_ascii_case(&host_header)) {
            respond(stream, 403, "text/plain", "forbidden origin");
            return;
        }
    }
    let path = target.split('?').next().unwrap_or("/").to_string();
    // T55/F23: fast-path the static assets and the health probe before the
    // database opens. They are pure responses, so a warm server answers them
    // without touching (or migrating) the DB. GET/HEAD only, like the rest of
    // the read surface.
    if method == "GET" || method == "HEAD" {
        // C12: the cloud build serves a plain robots.txt from the fast
        // path (no DB). The public surface is crawlers' food - gists and
        // links, every article at its publisher - so everything is
        // allowed; the service honours robots.txt and TDM/AI opt-outs per
        // source itself.
        #[cfg(feature = "cloud")]
        if path == "/robots.txt" {
            respond_with_extra(
                stream,
                200,
                "text/plain; charset=utf-8",
                ROBOTS_TXT,
                "Cache-Control: public, max-age=3600\r\n",
            );
            return;
        }
        if path == "/assets/ui.css" {
            respond_with_extra(
                stream,
                200,
                "text/css; charset=utf-8",
                CSS,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/assets/ui.js" {
            respond_with_extra(
                stream,
                200,
                "text/javascript; charset=utf-8",
                JS,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/assets/boot.js" {
            respond_with_extra(
                stream,
                200,
                "text/javascript; charset=utf-8",
                &layout_script(),
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        // Home-screen web app (owner 2027-01-01): manifest and icons.
        if path == "/assets/manifest.webmanifest" {
            respond_with_extra(
                stream,
                200,
                "application/manifest+json; charset=utf-8",
                PWA_MANIFEST,
                "Cache-Control: public, max-age=3600\r\n",
            );
            return;
        }
        if path == "/assets/icon.svg" {
            respond_with_extra(
                stream,
                200,
                "image/svg+xml",
                PWA_ICON_SVG,
                "Cache-Control: public, max-age=86400, immutable\r\n",
            );
            return;
        }
        if path == "/assets/icon-192.png" {
            respond_bytes_extra(
                stream,
                200,
                "image/png",
                PWA_ICON_192,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/assets/icon-512.png" {
            respond_bytes_extra(
                stream,
                200,
                "image/png",
                PWA_ICON_512,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/assets/apple-touch-icon.png" {
            respond_bytes_extra(
                stream,
                200,
                "image/png",
                PWA_APPLE_ICON,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/healthz" {
            // C10: the cloud public health probe carries only the ok flag
            // and the build version - no DB, budget or path details (the
            // full readiness surface lives on the loopback admin port,
            // cloud-plan.md §3.5). The local probe stays the plain "ok".
            #[cfg(feature = "cloud")]
            {
                let body = json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}).to_string();
                respond(stream, 200, "application/json; charset=utf-8", &body);
            }
            #[cfg(not(feature = "cloud"))]
            respond(stream, 200, "text/plain", "ok");
            return;
        }
    }
    // LAN safety: only GET/HEAD read; mutations POST only. Host is
    // enforced above (I07): loopback or private LAN only, POST Origin
    // must match Host.
    // T04: one SQLite connection per request; WAL + busy_timeout lets
    // readers and short writes proceed while a model call is in flight.
    let conn = open_db();
    if method == "GET" || method == "HEAD" {
        if path == "/" || path == "/feed" {
            let params = query_params(&target);
            // C08: the sealed render cache (cloud build only). A hit
            // serves the window's exact bytes and skips per-request work
            // entirely; a miss falls through to the handler below, which
            // renders at the window clock and stores the bytes under this
            // request's key. ?refresh=/?anchor= are never cached (they
            // mutate or redirect the visit).
            #[cfg(feature = "cloud")]
            let sealed = crate::sealed_cache::plan_feed(&conn, &target, path.as_str(), &params);
            #[cfg(feature = "cloud")]
            if let Some(plan) = &sealed
                && let Some((body, etag)) =
                    crate::sealed_cache::cache().get(&plan.key, plan.window.index)
            {
                crate::serve_sealed_html(
                    stream,
                    &body,
                    &etag,
                    plan.window.secs,
                    "hit",
                    headers.get("if-none-match").map(String::as_str),
                );
                return;
            }
            // Relative times render from the window clock under the
            // cache, so every visitor in a window gets identical bytes;
            // uncacheable targets (and the local build) keep the request
            // clock.
            #[cfg(feature = "cloud")]
            let render_now = sealed.as_ref().map_or_else(now, |p| p.window.clock);
            #[cfg(not(feature = "cloud"))]
            let render_now = now();
            // Topic browse view (improvements task): ?topic=<t> lists one
            // topic in the learned feed order; a browse list, not sealed.
            if let Some(topic) = params.get("topic").filter(|t| !t.is_empty()) {
                let pg = params
                    .get("page")
                    .and_then(|p| p.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                let html = page(
                    &format!("Feed · {topic}"),
                    &topic_feed_html(&conn, topic, pg, render_now),
                );
                #[cfg(feature = "cloud")]
                sealed_render_response(stream, &html, sealed.as_ref(), &headers);
                #[cfg(not(feature = "cloud"))]
                respond(stream, 200, "text/html; charset=utf-8", &html);
                return;
            }
            let pg: usize = params
                .get("page")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1)
                .max(1);
            let entries = config_entries();
            let (_, _, refresh_secs) = scheduler_config(&entries);
            let refresh_secs = i64::try_from(refresh_secs).unwrap_or(600);
            // Resume: an anchor in the active visit jumps to its page. If the
            // story is no longer in the visit (read or merged), keep the
            // story anchor by opening its page; unknown ids fall through.
            if let Some(anchor) = params.get("anchor").and_then(|v| v.parse::<i64>().ok()) {
                if let Some((visit_ids, _)) = active_visit(&conn)
                    && let Some(page_no) = anchor_page(&visit_ids, anchor)
                {
                    respond_redirect(stream, &format!("/feed?page={page_no}"));
                    return;
                }
                if let Some(story) = get_story(&conn, anchor) {
                    respond_redirect(stream, &format!("/story/{}", story.id));
                    return;
                }
            }
            // Explicit refresh starts a new visit immediately (read-aware).
            // Reject cross-site browser fetches; this GET mutates the visit.
            if params.contains_key("refresh") && params.get("page").is_none_or(|p| p == "1") {
                if headers
                    .get("sec-fetch-site")
                    .is_some_and(|s| s.eq_ignore_ascii_case("cross-site"))
                {
                    respond(stream, 403, "text/plain", "forbidden cross-site refresh");
                    return;
                }
                let _ = ensure_visit(&conn, now(), 0, true);
                warm_head_jobs(&conn);
                respond_redirect(stream, "/feed");
                return;
            }
            // A clean visit to page 1 starts/recomposes the visit after the
            // refresh window when the unseen ordering changed. Later pages
            // always slice the same frozen visit ordering and never change.
            if pg == 1
                && !params.contains_key("anchor")
                && ensure_visit(&conn, now(), refresh_secs, false)
            {
                warm_head_jobs(&conn);
            } else if active_visit(&conn).is_none() {
                let _ = ensure_visit(&conn, now(), 0, true);
                warm_head_jobs(&conn);
            }
            let (visit_ids, _visit_created) = active_visit(&conn).unwrap_or_default();
            let ids = visit_page_ids(&visit_ids, pg);
            let stories = load_stories_by_ids(&conn, &ids);
            let cards = render_feed_cards(&conn, &stories, render_now);
            let db_stories: i64 = conn
                .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
                .unwrap_or(0);
            let state = exhaustion_state(usize::try_from(db_stories).unwrap_or(0), ids.len());
            let (empty, exhausted) = match state {
                "empty" => (
                    "<p class=\"empty\">No stories yet. Run <code>rainbow ingest</code> or add a source. The feed fills progressively.</p>".to_string(),
                    String::new(),
                ),
                "past-end" if pg == 1 && visit_ids.is_empty() => (
                    String::new(),
                    "<p class=\"note\">You are caught up. New stories will appear here as they arrive. <button class=\"ghost\" data-action=\"reset-reading\">Show all stories again</button></p>".to_string(),
                ),
                "past-end" => (
                    String::new(),
                    "<p class=\"note\">You have reached the end of the current feed. New stories appear on page 1.</p>".to_string(),
                ),
                _ => (String::new(), String::new()),
            };
            let has_next = ids.len() == PAGE_SIZE && pg.saturating_mul(PAGE_SIZE) < visit_ids.len();
            let next = pager_html(pg, has_next, "");
            // T91: page 1 prefetches the next page's HTML into the browser
            // cache so it is ready before the reader reaches the sentinel.
            // Gated by the flag, only when a next page actually exists, and
            // read-only: page 2+ slices the frozen visit and never mutates.
            let prefetch = if feature_enabled(&config_entries(), "prefetch") && pg == 1 && has_next
            {
                format!(r#"<link rel="prefetch" href="/feed?page={}">"#, pg + 1)
            } else {
                String::new()
            };
            // G26: first run (no real sources yet; serve seeds only the
            // synthetic fixture source) gets the welcome panel on page 1.
            // C02: the panel is a local-install surface (its form posts to
            // a local-only route), so the cloud feed never shows it.
            #[cfg(feature = "cloud")]
            let welcome = String::new();
            #[cfg(not(feature = "cloud"))]
            let welcome = {
                let real_sources: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM sources WHERE name <> 'Fixture Wire (synthetic)'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap_or(1);
                if pg == 1 && real_sources == 0 {
                    welcome_panel_html()
                } else {
                    String::new()
                }
            };
            let html = page_with_head(
                "Feed",
                &format!("{welcome}{empty}{exhausted}{cards}{next}"),
                &prefetch,
            );
            #[cfg(feature = "cloud")]
            sealed_render_response(stream, &html, sealed.as_ref(), &headers);
            #[cfg(not(feature = "cloud"))]
            respond(stream, 200, "text/html; charset=utf-8", &html);
            return;
        }
        // C01: local-only routes are compiled out of the cloud build
        // (`not(feature = "cloud")`); requests for them fall through to
        // the 404 below. C02 grows this into the full cloud route matrix.
        #[cfg(not(feature = "cloud"))]
        if let Some(rest) = path.strip_prefix("/api/research/")
            && let Ok(id) = rest.parse::<i64>()
        {
            if let Some(v) = research_result(&conn, id) {
                respond(stream, 200, "application/json", &v.to_string());
            } else {
                let queued: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM jobs WHERE kind='research' AND payload=?1 AND status IN ('queued','leased')",
                        [id.to_string()],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                respond(
                    stream,
                    200,
                    "application/json",
                    &json!({"status": if queued > 0 { "queued" } else { "none" }}).to_string(),
                );
            }
            return;
        }

        // C01: the cloud serves no images; /media/* is compiled out.
        #[cfg(not(feature = "cloud"))]
        if let Some(rest) = path.strip_prefix("/media/")
            && let Ok(id) = rest.parse::<i64>()
        {
            if !peer_local {
                let presented = headers
                    .get("authorization")
                    .and_then(|h| h.strip_prefix("Bearer "))
                    .map(str::to_string)
                    .or_else(|| {
                        headers.get("cookie").and_then(|c| {
                            c.split(';').find_map(|kv| {
                                kv.trim().strip_prefix("rainbow_pair=").map(str::to_string)
                            })
                        })
                    });
                if !presented.is_some_and(|c| pairing_valid(&conn, &c)) {
                    respond(stream, 403, "text/plain", "pairing required for assets");
                    return;
                }
            }
            let row: Option<(String, String)> = conn
                .query_row(
                    "SELECT path,kind FROM assets WHERE id=?1 AND licensed=1",
                    [id],
                    |r| Ok((r.get::<usize, String>(0)?, r.get::<usize, String>(1)?)),
                )
                .ok();
            if let Some((rel, kind)) = row
                && safe_asset_rel(&rel)
                && let Ok(mut file) = std::fs::File::open(data_dir().join("assets").join(&rel))
            {
                let len = file.metadata().map_or(0, |m| m.len());
                // G39: browsers seek video with Range. One byte range is
                // honoured with 206; an unsatisfiable one gets 416; anything
                // else (including multipart) serves the whole file.
                let range = parse_byte_range(headers.get("range"), len);
                let header = match range {
                    ByteRange::Unsatisfiable => format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\n{SECURITY_HEADERS}Content-Range: bytes */{len}\r\nConnection: close\r\n\r\n"
                    ),
                    ByteRange::Span(start, end) => format!(
                        "HTTP/1.1 206 Partial Content\r\n{SECURITY_HEADERS}Content-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{len}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        media_content_type(&kind),
                        end - start + 1
                    ),
                    ByteRange::Whole => format!(
                        "HTTP/1.1 200 OK\r\n{SECURITY_HEADERS}Content-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n",
                        media_content_type(&kind),
                    ),
                };
                let _ = stream.write_all(header.as_bytes());
                if !head_only() {
                    match range {
                        ByteRange::Span(start, end) => {
                            stream_bounded(stream, &mut file, start, end - start + 1);
                        }
                        ByteRange::Whole => stream_bounded(stream, &mut file, 0, len),
                        ByteRange::Unsatisfiable => {}
                    }
                }
                return;
            }
            respond_not_found(stream, &path);
            return;
        }
        // C02: the story JSON API carries the full body, why, research,
        // assets and timeline (local reader surfaces), and the cloud story
        // page is server-rendered; the cloud build compiles the route out,
        // so it 404s (cloud-plan.md §2: the cloud surface is the pages).
        #[cfg(not(feature = "cloud"))]
        if let Some(rest) = path.strip_prefix("/api/story/")
            && let Ok(id) = rest.parse::<i64>()
            && let Some(s) = get_story(&conn, id)
        {
            let full_body = display_body(&conn, &s);
            // T82: two-voices metadata, computed once for this request.
            let voices = feature_enabled(&config_entries(), "voices");
            // G6: one cached SAME set and one related-list scan for the
            // whole request instead of a full-body store reload per panel.
            let same = model_same_set(&conn);
            let rel = related_versions_same(&conn, &s, &same);
            // T93: with the flag on the sheet carries the structured
            // plain-sentence lines (joined); off, the T78 text as before.
            let moved = gravity_move_reason(&conn, s.id);
            let why_field = if feature_enabled(&config_entries(), "why_view") {
                why_structured(&conn, &s, &rel, moved.as_deref()).join(" ")
            } else {
                why_clustered(&s, &rel, moved.as_deref())
            };
            let quotes = quotes_for(&conn, &s);
            let full_text = has_full_article(&conn, s.id);
            let paras: Vec<String> = readable_body(&full_body, &s.title)
                .split("\n\n")
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(plain_text)
                .collect();
            let mut story_json = json!({
                    "id": s.id,
                    "title": s.title,
                    "source": s.source,
                    "topic": s.topic,
                    "revision": s.revision,
                    "corrected": s.corrected,
                    "summary": deck_summary(&s, &full_body),
                    "full_text": full_text,
                    "published": s.published,
                    "published_ago": relative_time(s.published, now()),
                    "paragraphs": paras,
                    "url": s.url,
                    "why": why_field,
                    "research": research_result(&conn, s.id),
                    "others": rel.iter()
                        .map(|o| json!({
                            "id": o.id, "title": o.title, "source": o.source,
                            "revision": o.revision, "corrected": o.corrected, "url": o.url
                        }))
                        .collect::<Vec<_>>(),
                    "figures": figures_html_for_story(&conn, &s),
                    "background_html": background_html(&conn, &s, &same),
                    "quotes_html": quotes_html_for(&quotes, &s.source),
                    "quotes": quotes
                        .iter()
                        .map(|q| json!({
                            "story_id": q.story_id, "revision": q.revision,
                            "start": q.start, "end": q.end, "excerpt": q.excerpt
                        }))
                        .collect::<Vec<_>>(),
                    "timeline": story_timeline(&conn, &s),
                    "notice": correction_notice(&conn, &s),
                    "assets": assets_html(&conn, s.id),
                    "gist": summary_for(&conn, s.id, s.revision),
                    "comparison": comparison_for(&conn, s.id, s.revision),
                    "gist_html": gist_html(&conn, &s, voices),
                    "comparison_html": comparison_html(&conn, &s, &rel)
            });
            // T82: two-voices metadata. With the flag on, add a structured
            // voices map and a top-level mixed voice so clients can tell
            // publisher text from generated text without a badge; with the
            // flag off the shape is unchanged (backward compatible).
            if voices {
                story_json["voice"] = json!("mixed");
                story_json["voices"] = json!({
                    "title": "source",
                    "paragraphs": "source",
                    "quotes": "source",
                    "summary": "system",
                    "gist": "system",
                    "comparison": "system",
                    "timeline": "system",
                    "figures": "system",
                    "why": "system",
                    "answer": "system"
                });
            }
            // T86: suggested Ask questions, built deterministically from
            // the stored text (no model call); absent when the flag is off.
            if feature_enabled(&config_entries(), "ask_questions") {
                story_json["suggested_questions"] = json!(suggested_questions_for(&conn, &s));
            }
            // T87: the reader sheet streams answers when the flag is on;
            // absent when the flag is off, so the shape is unchanged.
            if feature_enabled(&config_entries(), "ask_stream") {
                story_json["ask_stream"] = json!(true);
            }
            respond(stream, 200, "application/json", &story_json.to_string());
            return;
        }
        if let Some(rest) = path.strip_prefix("/story/")
            && let Ok(id) = rest.parse::<i64>()
            && let Some(s) = get_story(&conn, id)
        {
            // C02: the cloud story page is the minimal gist variant (title,
            // source, relative time, topic, gist, "Read at source"); the
            // full reader below is a local surface and is compiled out of
            // the cloud build (absent, not hidden).
            //
            // C08: sealed render cache. Only the post-discard state is
            // sealable (the current-revision gist stored, the body
            // cleared - see sealed_cache::story_fingerprint), so sealed
            // bytes never carry a pre-gist body snapshot; an unsealed
            // story renders fresh under the default no-cache. Relative
            // times render from the window clock, so every visitor in a
            // window gets the same bytes.
            #[cfg(feature = "cloud")]
            {
                let plan = crate::sealed_cache::plan_story(&conn, &s);
                if let Some(plan) = &plan
                    && let Some((body, etag)) =
                        crate::sealed_cache::cache().get(&plan.key, plan.window.index)
                {
                    crate::serve_sealed_html(
                        stream,
                        &body,
                        &etag,
                        plan.window.secs,
                        "hit",
                        headers.get("if-none-match").map(String::as_str),
                    );
                    return;
                }
                let html = cloud_story_html(
                    &conn,
                    &s,
                    plan.as_ref().map_or_else(now, |p| p.window.clock),
                );
                sealed_render_response(stream, &html, plan.as_ref(), &headers);
                return;
            }
            #[cfg(not(feature = "cloud"))]
            {
                let full_body = display_body(&conn, &s);
                // T82: two-voices metadata on the page. With the flag on, the
                // publisher's containers carry data-voice="source" and the
                // generated ones data-voice="system"; with the flag off every
                // hook is empty and the markup is unchanged.
                let voices = feature_enabled(&config_entries(), "voices");
                let dv = |v: &str| {
                    if voices {
                        format!(" data-voice=\"{v}\"")
                    } else {
                        String::new()
                    }
                };
                // G6: one cached SAME set and one related-list scan for the
                // whole request.
                let same = model_same_set(&conn);
                let rel = related_versions_same(&conn, &s, &same);
                let deck_src = deck_summary(&s, &full_body);
                let deck = if deck_src.is_empty() {
                    String::new()
                } else {
                    format!("<p class=\"deck\"{}>{}</p>", dv("system"), esc(&deck_src))
                };
                let when = relative_time(s.published, now());
                let when_html = if when.is_empty() {
                    String::new()
                } else {
                    let iso = iso_day(s.published);
                    if iso.is_empty() {
                        format!("<span>{}</span>", esc(&when))
                    } else {
                        // Semantic date: the visible text stays the friendly
                        // relative/short form, machines get the exact day.
                        format!("<time datetime=\"{iso}\">{}</time>", esc(&when))
                    }
                };
                let badge = if s.corrected {
                    "<span class=\"badge\">Corrected</span>"
                } else {
                    ""
                };
                let related = related_html(&rel);
                let background = background_html(&conn, &s, &same);
                let quotes = quotes_for(&conn, &s);
                let quotes_html = quotes_html_for(&quotes, &s.source);
                let changed = what_changed_html(&conn, &s);
                let read_next = read_next_html(&conn, &s);
                let read_time = reading_time(&full_body)
                    .map_or_else(String::new, |m| format!("<span>{m} min</span>"));
                let gist = gist_html(&conn, &s, voices);
                // Owner 2027-01-01: on-demand gist. Viewing a story whose text
                // is thick but has no current-revision summary enqueues one. The
                // head backlog only reaches visible stories, so search hits and
                // deep links used to stay gist-less forever. Queue-only, deduped
                // per story per day; the job worker picks it up in seconds and
                // the gist appears on the next load. The daily model budget still
                // gates actual model calls; thin stories are never enqueued.
                if summary_for(&conn, s.id, s.revision).is_none()
                    && full_body.chars().count() >= 160
                    && !job_active_or_failed_today(&conn, "summary", &s.id.to_string(), now())
                {
                    let _ = enqueue_job(&conn, "summary", &s.id.to_string());
                }
                let comparison = comparison_html(&conn, &s, &rel);
                let moved = gravity_move_reason(&conn, s.id);
                // T93: with the flag on, the reader-tools "Why this story?"
                // section becomes a disclosure of plain stored-reason lines;
                // off, the T78 paragraph stays exactly as before.
                let why_section = if feature_enabled(&config_entries(), "why_view") {
                    use std::fmt::Write as _;
                    let mut items = String::new();
                    for l in why_structured(&conn, &s, &rel, moved.as_deref()) {
                        let _ = write!(items, "<li>{}</li>", esc(&l));
                    }
                    format!(
                        "<details class=\"tool why-view\"{dv_why}><summary>Why this story?</summary><ul>{items}</ul><p class=\"note\">Plain reasons from what the feed stores: significance, topic learning, cluster status, and any ordering move. No scores, no model opinions.</p></details>",
                        dv_why = dv("system"),
                        items = items
                    )
                } else {
                    format!(
                        "<section class=\"tool\"><h2>Why this story?</h2><p class=\"why\"{dv_why}>{why}</p></section>",
                        dv_why = dv("system"),
                        why = why_clustered(&s, &rel, moved.as_deref())
                    )
                };
                // T86: quiet suggested-question buttons inside the ask form;
                // empty when the flag is off, so the markup is unchanged.
                let suggested = if feature_enabled(&config_entries(), "ask_questions") {
                    use std::fmt::Write as _;
                    let mut out = String::new();
                    for q in suggested_questions_for(&conn, &s) {
                        let _ = write!(
                            out,
                            "<button type=\"button\" class=\"ghost\" data-action=\"ask-suggested\" data-q=\"{}\">{}</button>",
                            esc(&q),
                            esc(&q)
                        );
                    }
                    out
                } else {
                    String::new()
                };
                // T87: mark the ask form when streaming is on, so the client
                // reads /api/ask/stream instead of the one-shot endpoint.
                let ask_stream = if feature_enabled(&config_entries(), "ask_stream") {
                    " data-ask-stream=\"on\""
                } else {
                    ""
                };
                let html = page(
                    &s.title,
                    &format!(
                        "<article class=\"article\"><p class=\"kicker\"><a href=\"/feed\">← Feed</a><span class=\"sep\">·</span><a href=\"/feed?topic={topic_href}\">{topic}</a></p><h1{dv_h1}>{title}</h1>{deck}<div class=\"byline\"><span class=\"src\">{source}</span>{when_html}{read_time}<span>revision {rev}</span>{badge}</div>{notice}{assets}{gist}{comparison}{quotes_html}{timeline}{changed}<div class=\"prose\"{dv_prose}>{paras}</div>{figures}{related}{background}<div class=\"reader-actions\">{open_original}<button class=\"btn\" data-action=\"save\" data-id=\"{id}\">Save</button><button class=\"btn\" data-action=\"story-listen\" data-id=\"{id}\">Listen</button></div>{read_next}<details class=\"panel tools\" open><summary>Reader tools</summary><section class=\"tool\"><h2>Was this useful?</h2><div class=\"feedback-row\"><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"useful\">More like this</button><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"not-useful\">Less like this</button><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"too-many\">Too many like it</button></div><p class=\"note\">Show more or less of <strong>{topic}</strong>: <button class=\"ghost\" data-action=\"topic-weight\" data-topic=\"{topic_attr}\" data-delta=\"1\">More</button> <button class=\"ghost\" data-action=\"topic-weight\" data-topic=\"{topic_attr}\" data-delta=\"-1\">Less</button></p><div id=\"fb-ans\"></div></section>{why_section}<section class=\"tool\"><h2>Ask about this story</h2><form data-action=\"ask\"{ask_stream}><input id=\"q\" aria-label=\"Question about this story\" placeholder=\"What should I know?\" required>{suggested}<button>Ask</button></form><div id=\"ans\"{dv_ans}></div></section><section class=\"tool\"><h2>Go deeper</h2><p><button class=\"btn\" data-action=\"research\">Gather related evidence</button></p><div id=\"res\">{research_initial}</div></section></details></article>",
                        title = esc(&s.title),
                        dv_h1 = dv("source"),
                        dv_prose = dv("source"),
                        dv_ans = dv("system"),
                        suggested = suggested,
                        ask_stream = ask_stream,
                        source = esc(&s.source),
                        topic = esc(&s.topic),
                        topic_href = url_encode(&s.topic),
                        rev = s.revision,
                        when_html = when_html,
                        read_time = read_time,
                        badge = badge,
                        deck = deck,
                        open_original = open_original_button(&s.url),
                        paras = paragraphs(&readable_body(&full_body, &s.title)),
                        notice = correction_notice(&conn, &s),
                        assets = assets_html(&conn, s.id),
                        timeline = story_timeline(&conn, &s),
                        changed = changed,
                        why_section = why_section,
                        figures = figures_html_for_story(&conn, &s),
                        related = related,
                        comparison = comparison,
                        gist = gist,
                        research_initial = research_result(&conn, s.id).map_or_default(|r| esc(r
                            .get("answer")
                            .and_then(Value::as_str)
                            .unwrap_or(""))),
                        topic_attr = esc(&s.topic),
                        id = s.id,
                    ),
                );
                respond(stream, 200, "text/html; charset=utf-8", &html);
                return;
            }
        }
        // Owner 2027-01-01: aggregate operational stats for judging live
        // experiments. Route labels collapse story ids to `{id}`; no
        // reader data, query strings or story ids appear here. C01:
        // local-only; the cloud build has no public stats (C10 adds the
        // loopback admin port instead).
        #[cfg(not(feature = "cloud"))]
        if path == "/stats" {
            let (uptime, routes) = stats::snapshot();
            let entries = config_entries();
            let mut features = serde_json::Map::new();
            for f in KNOWN_FEATURES {
                features.insert(f.to_string(), json!(feature_enabled(&entries, f)));
            }
            let day = now().div_euclid(86_400);
            let mut budgets: Vec<serde_json::Value> = Vec::new();
            if let Ok(mut st) =
                conn.prepare("SELECT task, used FROM budget_claims WHERE day=?1 ORDER BY task")
            {
                let rows: Vec<(String, i64)> = st
                    .query_map(params![day], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_or_default(|it| it.filter_map(Result::ok).collect());
                for (task, used) in rows {
                    budgets.push(json!({
                        "task": task, "used": used,
                        "limit": task_daily_limit(&entries, &task),
                    }));
                }
            }
            let mut queued: Vec<(String, i64)> = Vec::new();
            if let Ok(mut st) = conn.prepare(
                "SELECT kind, COUNT(*) FROM jobs WHERE status='queued' GROUP BY kind ORDER BY kind",
            ) {
                queued = st
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_or_default(|it| it.filter_map(Result::ok).collect());
            }
            let assets: i64 = conn
                .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
                .unwrap_or(0);
            let body = json!({
                "uptime_secs": uptime,
                "features": features,
                "budgets_today": budgets,
                "jobs_queued": queued,
                "assets": assets,
                "routes": routes.iter().map(|(r, a)| json!({
                    "route": r,
                    "requests": a.count,
                    "avg_ms": a.sum_ms.checked_div(a.count).unwrap_or(0),
                    "max_ms": a.max_ms,
                })).collect::<Vec<_>>(),
            });
            respond(
                stream,
                200,
                "application/json; charset=utf-8",
                &body.to_string(),
            );
            return;
        }
        if path == "/topics" {
            // C03: the cloud topics page is the client-side topic picker
            // (cloud-plan.md §3.4); the local page keeps its tiles below,
            // byte-identical.
            //
            // C08: sealed like the feed - rendered once per window at the
            // window clock and served byte-identical to every visitor.
            #[cfg(feature = "cloud")]
            {
                let plan = crate::sealed_cache::plan_topics(&conn);
                if let Some((body, etag)) =
                    crate::sealed_cache::cache().get(&plan.key, plan.window.index)
                {
                    crate::serve_sealed_html(
                        stream,
                        &body,
                        &etag,
                        plan.window.secs,
                        "hit",
                        headers.get("if-none-match").map(String::as_str),
                    );
                    return;
                }
                let html = cloud_topics_html(&conn, plan.window.clock);
                sealed_render_response(stream, &html, Some(&plan), &headers);
                return;
            }
            #[cfg(not(feature = "cloud"))]
            {
                let tiles = topic_tiles(&conn);
                let mut cards = String::new();
                for (t, n, latest_id, latest) in &tiles {
                    use std::fmt::Write as _;
                    let _ = write!(
                        cards,
                        "<div class=\"topic-tile\"><a class=\"t-name\" href=\"/feed?topic={}\">{}</a><span class=\"t-count\">{} {}</span>{}",
                        url_encode(t),
                        esc(t),
                        n,
                        if *n == 1 { "story" } else { "stories" },
                        if *latest_id > 0 && !latest.is_empty() {
                            format!(
                                "<a class=\"t-latest\" href=\"/story/{latest_id}\">{}</a>",
                                esc(latest)
                            )
                        } else {
                            String::new()
                        }
                    );
                    cards.push_str("</div>");
                }
                let body = if cards.is_empty() {
                    "<p class=\"empty\">No topics yet. Add sources, then ingest.</p>".to_string()
                } else {
                    format!(
                        "<div class=\"page-head\"><h1 class=\"page-title\">Topics</h1><p>browse the feed by topic; counts are live stories</p></div><div class=\"topic-grid\">{cards}</div>"
                    )
                };
                respond(
                    stream,
                    200,
                    "text/html; charset=utf-8",
                    &page("Topics", &body),
                );
                return;
            }
        }
        if path == "/search" {
            // C02: cloud search matches and serves title + gist + source
            // only (cloud-plan.md §2); no article text is read or served.
            // The local full-text search below is compiled out with it.
            #[cfg(feature = "cloud")]
            {
                // C09: the tighter token bucket on the one uncached
                // dynamic route (in memory, no IP logging).
                if !crate::cloud_rate::allow_search(client_ip) {
                    crate::respond_rate_limited(stream);
                    return;
                }
                let params = query_params(&target);
                let q = params.get("q").cloned().unwrap_or_default();
                let page_num = params
                    .get("page")
                    .and_then(|p| p.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                respond(
                    stream,
                    200,
                    "text/html; charset=utf-8",
                    &cloud_search_html(&conn, &q, page_num),
                );
                return;
            }
            #[cfg(not(feature = "cloud"))]
            {
                let params = query_params(&target);
                let q = params.get("q").cloned().unwrap_or_default();
                let terms = keywords(&q);
                // G14: 1-based page number; saturating math keeps a huge
                // page= value from overflowing.
                let page_num = params
                    .get("page")
                    .and_then(|p| p.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                // Rank the whole match set (capped), then paginate the id
                // list so only one page of rows is ever loaded.
                let ranked: Vec<i64> = if q.trim().is_empty() {
                    vec![]
                } else {
                    let mut fts = search_fts(&conn, &q, SEARCH_RANK_CAP);
                    // T48/F4: fetched article text is searchable too, because
                    // the story page already displays it. Feed-text hits stay
                    // first; article-only hits follow, deduplicated, each
                    // list keeping its bm25 order.
                    for id in search_article_fts(&conn, &q, SEARCH_RANK_CAP) {
                        if !fts.contains(&id) {
                            fts.push(id);
                        }
                    }
                    if fts.is_empty() {
                        let emb: Vec<i64> =
                            search_ranked(&conn, &q, EMBEDDING_MODEL, SEARCH_RANK_CAP)
                                .into_iter()
                                .filter(|id| {
                                    // Hashed embeddings can share a random bucket with
                                    // an unrelated query and return junk "matches" when
                                    // FTS found nothing. Keep an embedding fallback hit
                                    // only when the story actually contains a query term.
                                    get_story(&conn, *id).is_some_and(|s| {
                                        let hay = format!("{} {} {}", s.title, s.summary, s.body)
                                            .to_lowercase();
                                        terms.iter().any(|t| hay.contains(t))
                                    })
                                })
                                .collect();
                        if emb.is_empty() {
                            // T48/F4: the lexical fallback ranks the FULL store,
                            // so significance-0 hits survive (feed_order would
                            // drop them once substantive stories exist).
                            load_stories_sorted(&conn)
                                .into_iter()
                                .filter(|s| {
                                    let hay = format!("{} {} {}", s.title, s.summary, s.body)
                                        .to_lowercase();
                                    terms.iter().any(|t| hay.contains(t))
                                })
                                .map(|s| s.id)
                                .collect()
                        } else {
                            emb
                        }
                    } else {
                        fts
                    }
                };
                let total = ranked.len();
                let total_pages = total.div_ceil(SEARCH_PAGE_SIZE);
                let start = (page_num - 1).saturating_mul(SEARCH_PAGE_SIZE);
                let page_ids: &[i64] = if start < total {
                    &ranked[start.min(total)..total.min(start.saturating_add(SEARCH_PAGE_SIZE))]
                } else {
                    &[]
                };
                let results = stories_for_ranked_ids(&conn, page_ids);
                let now_ts = now();
                let result_ids: Vec<i64> = results.iter().map(|s| s.id).collect();
                let gists = gists_for(&conn, &result_ids);
                let reads = read_map(&conn);
                let mut cards = String::new();
                for s in &results {
                    // T48: snippets come from the body the story page itself
                    // displays (the full article text when one is stored).
                    let snip = safe_snippet(&display_body(&conn, s), &terms, 60);
                    cards.push_str(
                        &card_inner(
                            s,
                            now_ts,
                            false,
                            false,
                            gists.get(&s.id).map(String::as_str),
                            changed_since_read(&reads, s),
                            // T79: forms are a feed feature; search results
                            // keep the plain card.
                            None,
                            // Owner 2027-01-01: lead images stay a feed
                            // feature; search keeps the plain card.
                            None,
                        )
                        .replace(
                            "</article>",
                            &format!("<p class=\"snippet\">{snip}</p></article>"),
                        ),
                    );
                }
                // G14: honest count line (total matches, not just this page)
                // and a page indicator when there is more than one page.
                let summary_line = if q.trim().is_empty() {
                    "Search titles, summaries and full text.".to_string()
                } else {
                    let base = if total >= SEARCH_RANK_CAP {
                        format!("{SEARCH_RANK_CAP}+ result(s)")
                    } else {
                        format!("{total} result(s)")
                    };
                    if total_pages > 1 {
                        format!("{base}, page {page_num} of {total_pages}")
                    } else {
                        base
                    }
                };
                // G14: Next/Previous controls, only when they go somewhere.
                let mut pager = String::new();
                if total_pages > 1 {
                    if page_num > 1 {
                        let _ = std::fmt::Write::write_fmt(
                            &mut pager,
                            format_args!(
                                "<a class=\"btn\" href=\"/search?q={}&page={}\">Previous</a> ",
                                url_encode(&q),
                                page_num - 1
                            ),
                        );
                    }
                    if page_num < total_pages {
                        let _ = std::fmt::Write::write_fmt(
                            &mut pager,
                            format_args!(
                                "<a class=\"btn\" href=\"/search?q={}&page={}\">Next</a>",
                                url_encode(&q),
                                page_num + 1
                            ),
                        );
                    }
                }
                let pager_html = if pager.is_empty() {
                    String::new()
                } else {
                    format!("<div class=\"pager\">{pager}</div>")
                };
                let html = page(
                    "Search",
                    &format!(
                        "<div class=\"page-head\"><h1 class=\"page-title\">Search</h1><p>{summary_line}</p></div><form class=\"search-form\" method=\"get\"><input name=\"q\" value=\"{q}\" placeholder=\"Search stored stories\" aria-label=\"Search\"><button>Search</button></form>{cards}{pager_html}",
                        q = esc(&q),
                    ),
                );
                respond(stream, 200, "text/html; charset=utf-8", &html);
                return;
            }
        }
        // C02/C12: /about is the one new cloud nav item (cloud-plan.md
        // §2); C12 fills it (what the site is, philosophy, how gists are
        // made, privacy promise, attribution, opt-out contact, local
        // download link) and adds /privacy beside it (cloud-plan.md §4),
        // linked from the footer of every cloud page. The site links
        // (base/contact/download URLs) come from the [cloud] config knobs;
        // unset values render placeholder text, never a dead link.
        //
        // C08: sealed like the rest of the public surface (the plan's CDN
        // rules cache /about). The pages are static - no time content - so
        // they key on the window alone.
        #[cfg(feature = "cloud")]
        if path == "/about" || path == "/privacy" {
            let plan = crate::sealed_cache::plan_static(&path);
            if let Some((body, etag)) =
                crate::sealed_cache::cache().get(&plan.key, plan.window.index)
            {
                crate::serve_sealed_html(
                    stream,
                    &body,
                    &etag,
                    plan.window.secs,
                    "hit",
                    headers.get("if-none-match").map(String::as_str),
                );
                return;
            }
            let links = cloud_site_links(&config_entries());
            let html = if path == "/about" {
                about_html(&links)
            } else {
                privacy_html(&links)
            };
            sealed_render_response(stream, &html, Some(&plan), &headers);
            return;
        }
        // C01: saved items are per-user server state; the cloud has none.
        #[cfg(not(feature = "cloud"))]
        if path == "/saved" {
            let ids = saved_ids(&conn);
            // Saved stories are kept regardless of feed filler filtering
            // (significance 0 stories can be saved from search) and stay in
            // saved order (newest saved first).
            let saved_stories: Vec<Story> = load_stories_by_ids(&conn, &ids);
            let cards = if saved_stories.is_empty() {
                "<p class=\"empty\">Nothing saved yet. Open a story and press Save, or press <kbd>s</kbd> on a card.</p>".to_string()
            } else {
                let now_ts = now();
                let saved_gists = gists_for(
                    &conn,
                    &saved_stories.iter().map(|s| s.id).collect::<Vec<i64>>(),
                );
                let reads = read_map(&conn);
                let mut out = String::new();
                for (i, s) in saved_stories.iter().enumerate() {
                    out.push_str(&card_inner(
                        s,
                        now_ts,
                        i == 0,
                        true,
                        saved_gists.get(&s.id).map(String::as_str),
                        changed_since_read(&reads, s),
                        // T79: forms are a feed feature; the saved list
                        // keeps the plain card.
                        None,
                        // Owner 2027-01-01: lead images stay a feed
                        // feature; saved keeps the plain card.
                        None,
                    ));
                }
                out
            };
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page(
                    "Saved",
                    &format!(
                        "<div class=\"page-head\"><h1 class=\"page-title\">Saved</h1><p><span id=\"saved-count\">{}</span> saved</p></div>{cards}",
                        saved_stories.len()
                    ),
                ),
            );
            return;
        }
        // C01: what-changed (diary) is a local per-user surface.
        #[cfg(not(feature = "cloud"))]
        if path == "/what-changed" {
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("What changed", &diary_html(&conn)),
            );
            return;
        }
        // C01: pairing is a local LAN/media surface; the cloud has no
        // pairing and never sets cookies.
        #[cfg(not(feature = "cloud"))]
        if path == "/pair" {
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Pair", &pair_page_html()),
            );
            return;
        }
        // C01: source management is admin-CLI only in the cloud.
        #[cfg(not(feature = "cloud"))]
        if path == "/sources" {
            let body = sources_html(&conn);
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Sources", &body),
            );
            return;
        }
        #[cfg(not(feature = "cloud"))]
        if path == "/sources/export" {
            let xml = opml_export(&conn);
            respond(stream, 200, "text/x-opml; charset=utf-8", &xml);
            return;
        }
        // C01: preferences are replaced by the client-side topic filter.
        #[cfg(not(feature = "cloud"))]
        if path == "/preferences" {
            let body = preferences_html(&conn);
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Preferences", &body),
            );
            return;
        }
        // C01: settings are local; the cloud keeps layout/theme as
        // client-side header controls only (C02).
        #[cfg(not(feature = "cloud"))]
        if path == "/settings" {
            let body = settings_html();
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Settings", &body),
            );
            return;
        }
        // C01: the sources/preferences/saved APIs belong to the removed
        // local surfaces (admin-CLI only in the cloud; no per-user state).
        #[cfg(not(feature = "cloud"))]
        if path == "/api/sources" {
            let list: Vec<Value> = match conn
                .prepare("SELECT id,name,url,topic,enabled,last_status,last_checked FROM sources ORDER BY name")
            {
                Ok(mut st) => st
                    .query_map([], |r| {
                        Ok(json!({
                            "id": r.get::<_, i64>(0)?,
                            "name": r.get::<_, String>(1)?,
                            "url": r.get::<_, String>(2)?,
                            "topic": r.get::<_, String>(3)?,
                            "enabled": r.get::<_, i64>(4)? != 0,
                            "last_status": r.get::<_, String>(5).unwrap_or_default(),
                            "last_checked": r.get::<_, i64>(6).unwrap_or(0)
                        }))
                    })
                    .map_or_default(|it| it.filter_map(Result::ok).collect()),
                Err(_) => Vec::new(),
            };
            respond(
                stream,
                200,
                "application/json",
                &json!({"sources": list}).to_string(),
            );
            return;
        }
        #[cfg(not(feature = "cloud"))]
        if path == "/api/preferences" {
            let list: Vec<Value> =
                match conn.prepare("SELECT topic,weight FROM preferences ORDER BY topic") {
                    Ok(mut st) => st
                        .query_map([], |r| {
                            Ok(json!({
                                "topic": r.get::<_, String>(0)?,
                                "weight": r.get::<_, i64>(1)?
                            }))
                        })
                        .map_or_default(|it| it.filter_map(Result::ok).collect()),
                    Err(_) => Vec::new(),
                };
            respond(
                stream,
                200,
                "application/json",
                &json!({"preferences": list}).to_string(),
            );
            return;
        }
        #[cfg(not(feature = "cloud"))]
        if path == "/api/saved" {
            let ids = saved_ids(&conn);
            respond(
                stream,
                200,
                "application/json",
                &json!({"ids": ids}).to_string(),
            );
            return;
        }
        // C02: /api/trends is not part of the public cloud surface (the
        // registered routes are the pages, cloud-plan.md §2); the cloud
        // build compiles it out, so it 404s. Local keeps it.
        #[cfg(not(feature = "cloud"))]
        if path == "/api/trends" {
            // detect_trends reads only topic and source; never load bodies.
            let stories = load_stories_lite(&conn);
            let trends: Vec<Value> = detect_trends(&stories)
                .iter()
                .map(|(t, n, srcs)| json!({"topic": t, "stories": n, "sources": srcs}))
                .collect();
            respond(
                stream,
                200,
                "application/json",
                &json!({"trends": trends}).to_string(),
            );
            return;
        }
        respond_not_found(stream, &path);
        return;
    }
    // C01: the cloud build registers no mutation routes at all. The local
    // handlers below are compiled out (`not(feature = "cloud")`), so in
    // the cloud build every POST falls through to the 404 below (C02/C09
    // tighten the public surface further).
    if method == "POST" {
        #[cfg(not(feature = "cloud"))]
        let Ok(v) = serde_json::from_str::<Value>(&body) else {
            respond(
                stream,
                400,
                "application/json",
                "{\"error\":\"invalid json\"}",
            );
            return;
        };
        // C01: read-aloud is a local feature; the cloud serves no audio.
        #[cfg(not(feature = "cloud"))]
        if let Some(rest) = path.strip_prefix("/api/listen/")
            && let Ok(id) = rest.parse::<i64>()
        {
            let Some(s) = get_story(&conn, id) else {
                respond_not_found(stream, &path);
                return;
            };
            let _ = conn.execute_batch("CREATE TABLE IF NOT EXISTS listen_cache(key TEXT PRIMARY KEY, segments TEXT NOT NULL);");
            // Cache partitioned by story, revision, voice and rate.
            let key = listen_cache_key(s.id, s.revision, "default", 1.0);
            let cached: Option<String> = conn
                .query_row(
                    "SELECT segments FROM listen_cache WHERE key=?1",
                    params![key],
                    |r| r.get(0),
                )
                .ok();
            let segments = if let Some(v) = cached {
                v
            } else {
                let segs = listen_segments(&format!("{} {}", s.title, s.body));
                let v = serde_json::to_string(&segs).unwrap_or_else(|_| "[]".into());
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO listen_cache(key,segments) VALUES(?1,?2)",
                    params![key, v],
                );
                v
            };
            respond(
                stream,
                200,
                "application/json",
                &format!(
                    "{{\"story_id\":{},\"revision\":{},\"segments\":{}}}",
                    s.id, s.revision, segments
                ),
            );
            return;
        }
        match path.as_str() {
            #[cfg(not(feature = "cloud"))]
            "/api/sources/add" => {
                let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                let url = v.get("url").and_then(Value::as_str).unwrap_or("");
                let topic = v.get("topic").and_then(Value::as_str).unwrap_or("world");
                match add_source_row(&conn, name, url, topic) {
                    Ok(added) => respond(
                        stream,
                        200,
                        "application/json",
                        &json!({"ok": true, "added": added}).to_string(),
                    ),
                    Err(e) => respond(
                        stream,
                        400,
                        "application/json",
                        &json!({"error": e}).to_string(),
                    ),
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/sources/toggle" => {
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                let enabled = v.get("enabled").and_then(Value::as_bool);
                if toggle_source(&conn, id, enabled) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"source not found\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/sources/retry" => {
                // G24: clear the backoff so the next tick retries now.
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                if reset_source_backoff(&conn, id) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"source not found\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/sources/discover" => {
                // G25: suggest feed URLs from a site page; never subscribes.
                // Rate limit before the outbound fetch: each request can
                // cost a full page download (plus the robots check).
                let allowed = DISCOVER_RATE
                    .lock()
                    .is_ok_and(|mut g| g.allow(peer_ip, now(), DISCOVER_RATE_LIMIT));
                if !allowed {
                    respond(
                        stream,
                        429,
                        "application/json",
                        "{\"error\":\"too many lookups; wait a minute\"}",
                    );
                    return;
                }
                let url = v.get("url").and_then(Value::as_str).unwrap_or("");
                match discover_source_feeds(url) {
                    Ok(feeds) => {
                        let items: Vec<Value> = feeds
                            .into_iter()
                            .map(|(u, t, ty)| json!({"url": u, "title": t, "type": ty}))
                            .collect();
                        respond(
                            stream,
                            200,
                            "application/json",
                            &json!({"ok": true, "feeds": items}).to_string(),
                        );
                    }
                    Err(e) => respond(
                        stream,
                        400,
                        "application/json",
                        &json!({"error": e}).to_string(),
                    ),
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/sources/pack" => {
                // G26: add selected starter topic packs; duplicates ignored.
                let packs: Vec<String> =
                    v.get("packs")
                        .and_then(Value::as_array)
                        .map_or_default(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        });
                match add_source_packs(&conn, &packs) {
                    Ok(added) => respond(
                        stream,
                        200,
                        "application/json",
                        &json!({"ok": true, "added": added}).to_string(),
                    ),
                    Err(e) => respond(
                        stream,
                        400,
                        "application/json",
                        &json!({"error": e}).to_string(),
                    ),
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/sources/delete" => {
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                if delete_source(&conn, id) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"source not found\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/sources/import" => {
                let xml = v.get("opml").and_then(Value::as_str).unwrap_or("");
                if xml.trim().is_empty() {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"opml required\"}",
                    );
                } else {
                    let res = install_opml(&conn, xml);
                    respond(
                        stream,
                        200,
                        "application/json",
                        &json!({
                            "ok": true,
                            "added": res.inserted,
                            "rejected": res.rejected,
                            "capped": res.capped
                        })
                        .to_string(),
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/preference/remove" => {
                if let Some(topic) = v.get("topic").and_then(Value::as_str) {
                    let topic = topic.trim();
                    if preference_topic_ok(topic) {
                        remove_preference(&conn, topic);
                        respond(stream, 200, "application/json", "{\"ok\":true}");
                    } else {
                        respond(stream, 400, "application/json", &preference_topic_error());
                    }
                } else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"topic required\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/read" => {
                let Some(id) = v.get("story_id").and_then(Value::as_i64) else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"story_id required\"}",
                    );
                    return;
                };
                if let Some(s) = get_story(&conn, id) {
                    mark_read(&conn, id, s.revision, now());
                    respond(
                        stream,
                        200,
                        "application/json",
                        &json!({"ok": true, "revision": s.revision}).to_string(),
                    );
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/save" => {
                let Some(id) = v.get("story_id").and_then(Value::as_i64) else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"story_id required\"}",
                    );
                    return;
                };
                let already: bool = conn
                    .query_row("SELECT COUNT(*) FROM saved WHERE story_id=?1", [id], |r| {
                        r.get::<_, i64>(0)
                    })
                    .is_ok_and(|n| n > 0);
                if save_story(&conn, id) {
                    if !already {
                        let _ = record_feedback(&conn, id, "useful");
                    }
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/unsave" => {
                if let Some(id) = v.get("story_id").and_then(Value::as_i64) {
                    unsave_story(&conn, id);
                }
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            #[cfg(not(feature = "cloud"))]
            "/api/feedback" => {
                let kind = v.get("kind").and_then(Value::as_str).unwrap_or("");
                if ![
                    "useful",
                    "not-useful",
                    "too-many",
                    "error",
                    "worth-it",
                    "not-worth-it",
                ]
                .contains(&kind)
                {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"invalid kind\"}",
                    );
                    return;
                }
                let sid = match v.get("story_id").and_then(Value::as_i64) {
                    Some(id) if id > 0 => id,
                    // T64: a missing or non-positive story_id is not a valid
                    // target; refuse before writing any feedback or diary row.
                    _ => {
                        respond(
                            stream,
                            400,
                            "application/json",
                            "{\"error\":\"story_id required\"}",
                        );
                        return;
                    }
                };
                // T64: the story must exist, so a positive-but-absent id is a
                // 404 and never writes a diary row for a story that is not there.
                let exists: bool = conn
                    .query_row("SELECT COUNT(*) FROM stories WHERE id=?1", [sid], |r| {
                        r.get::<_, i64>(0)
                    })
                    .is_ok_and(|n| n > 0);
                if !exists {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                    return;
                }
                let _ = record_feedback(&conn, sid, kind);
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            #[cfg(not(feature = "cloud"))]
            "/api/topic/adjust" => {
                if let (Some(topic), Some(delta)) = (
                    v.get("topic").and_then(Value::as_str),
                    v.get("delta").and_then(Value::as_i64),
                ) {
                    let topic = topic.trim();
                    if preference_topic_ok(topic) {
                        let cur: i64 = conn
                            .query_row(
                                "SELECT weight FROM preferences WHERE topic=?1",
                                [topic],
                                |r| r.get(0),
                            )
                            .unwrap_or(0);
                        set_preference(&conn, topic, cur.saturating_add(delta).clamp(-5, 5));
                        respond(stream, 200, "application/json", "{\"ok\":true}");
                    } else {
                        respond(stream, 400, "application/json", &preference_topic_error());
                    }
                } else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"topic and delta required\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/diary/undo" => {
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                if undo_diary(&conn, id) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"nothing to undo\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/learning/reset" => {
                reset_learned_state(&conn);
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            #[cfg(not(feature = "cloud"))]
            "/api/reading/reset" => {
                let _ = conn.execute("DELETE FROM reads", []);
                let _ = conn.execute("DELETE FROM seen", []);
                let _ = conn.execute("DELETE FROM feed_visit", []);
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            #[cfg(not(feature = "cloud"))]
            "/api/seen" => {
                let mut marked = 0;
                // One transaction per batch (owner 2027-01-01): marking up
                // to 200 stories as individual autocommit writes cost one
                // fsync each (~800 ms avg, 5 s worst observed). A single
                // transaction commits the whole batch once.
                if let Ok(tx) = conn.unchecked_transaction() {
                    if let Some(ids) = v.get("ids").and_then(Value::as_array) {
                        for id in ids.iter().filter_map(Value::as_i64).take(200) {
                            if let Some(s) = get_story(&tx, id) {
                                mark_seen(&tx, id, s.revision, now());
                                marked += 1;
                            }
                        }
                    } else if let Some(id) = v.get("story_id").and_then(Value::as_i64)
                        && let Some(s) = get_story(&tx, id)
                    {
                        mark_seen(&tx, id, s.revision, now());
                        marked = 1;
                    }
                    let _ = tx.commit();
                }
                respond(
                    stream,
                    200,
                    "application/json",
                    &json!({"ok": true, "marked": marked}).to_string(),
                );
            }
            #[cfg(not(feature = "cloud"))]
            "/api/prefer" => {
                if let (Some(topic), Some(weight)) = (
                    v.get("topic").and_then(Value::as_str),
                    v.get("weight").and_then(Value::as_i64),
                ) {
                    let topic = topic.trim();
                    if preference_topic_ok(topic) {
                        set_preference(&conn, topic, weight);
                        respond(stream, 200, "application/json", "{\"ok\":true}");
                    } else {
                        respond(stream, 400, "application/json", &preference_topic_error());
                    }
                    return;
                }
                respond(
                    stream,
                    400,
                    "application/json",
                    "{\"error\":\"topic and weight required\"}",
                );
            }
            #[cfg(not(feature = "cloud"))]
            "/api/pair" => {
                let allowed = PAIR_RATE
                    .lock()
                    .is_ok_and(|mut g| g.allow(peer_ip, now(), 10));
                if !allowed {
                    respond(
                        stream,
                        429,
                        "application/json",
                        "{\"error\":\"too many pairing attempts; wait a minute\"}",
                    );
                    return;
                }
                let code = v.get("code").and_then(Value::as_str).unwrap_or("");
                if consume_pairing(&conn, code) {
                    // G10: fail closed — if the random source is unavailable,
                    // refuse instead of minting a guessable session cookie.
                    match issue_session(&conn) {
                        Some(token) => {
                            let cookie = format!(
                                "Set-Cookie: rainbow_pair={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000\r\n"
                            );
                            respond_with_extra(
                                stream,
                                200,
                                "application/json",
                                "{\"ok\":true}",
                                &cookie,
                            );
                        }
                        None => respond(
                            stream,
                            503,
                            "application/json",
                            "{\"error\":\"random source unavailable\"}",
                        ),
                    }
                } else {
                    respond(
                        stream,
                        403,
                        "application/json",
                        "{\"error\":\"pairing code expired or revoked\"}",
                    );
                }
            }
            #[cfg(not(feature = "cloud"))]
            "/api/ask" => {
                let q = v.get("question").and_then(Value::as_str).unwrap_or("");
                // Input validation, not a ranking threshold: the 1 MB body
                // cap allows ~140k words and the extractive term scan burns
                // ~6 s of CPU per such request; refuse overlong questions.
                if q.chars().count() > MAX_QUESTION_CHARS {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"question too long\"}",
                    );
                    return;
                }
                // Rate limit before the expensive corpus scan (and any model
                // call): the live bind can be 0.0.0.0, so an unthrottled ask
                // is a CPU and daily-budget hammering vector.
                let allowed = ASK_RATE
                    .lock()
                    .is_ok_and(|mut g| g.allow(peer_ip, now(), ASK_RATE_LIMIT));
                if !allowed {
                    respond(
                        stream,
                        429,
                        "application/json",
                        "{\"error\":\"too many questions; wait a minute\"}",
                    );
                    return;
                }
                let mut ans = ask(&conn, q);
                let entries = config_entries();
                let (strategy, mut fallback) = resolve_strategy(&entries, &conn, "ask", now());
                if strategy == "model" {
                    // Grounded only: the model sees validated excerpts and
                    // citations stay the extractive ones. Any failure falls
                    // back to the extractive answer, never to invention.
                    if let (Some(pr), Some((_, sys))) =
                        (provider_for(&entries, "ask"), prompt_for("ask"))
                    {
                        let evidence: Vec<String> = ans
                            .get("citations")
                            .and_then(Value::as_array)
                            .map_or_default(|cs| {
                                cs.iter()
                                    .filter_map(|c| c.get("excerpt").and_then(Value::as_str))
                                    .map(str::to_string)
                                    .collect()
                            });
                        if evidence.is_empty() {
                            fallback = Some("no validated evidence to ground model answer");
                        } else if let Some(reply) = chat_completion(
                            &pr.endpoint,
                            &pr.model,
                            sys,
                            &format!("Question: {q}\nEvidence:\n{}", evidence.join("\n")),
                        ) {
                            if let Some(obj) = ans.as_object_mut() {
                                obj.insert("answer".into(), Value::String(reply));
                            }
                        } else {
                            fallback = Some("model call failed");
                        }
                    }
                }
                if let Some(obj) = ans.as_object_mut() {
                    obj.insert(
                        "strategy".into(),
                        Value::String(
                            if fallback.is_some() && strategy == "model" {
                                "extractive"
                            } else {
                                strategy
                            }
                            .into(),
                        ),
                    );
                    if let Some(reason) = fallback {
                        obj.insert("fallback".into(), Value::String(reason.into()));
                    }
                }
                respond(stream, 200, "application/json", &ans.to_string());
            }
            #[cfg(not(feature = "cloud"))]
            "/api/ask/stream" => {
                // T87: grounded streaming Ask. Validation and rate limiting
                // are identical to /api/ask; the extractive answer and its
                // citations are computed first and never invented. The model
                // only ever sees the validated excerpts, and any failure (no
                // model, no budget, empty evidence, dead stream) emits the
                // extractive answer as the streamed text.
                let q = v.get("question").and_then(Value::as_str).unwrap_or("");
                if q.chars().count() > MAX_QUESTION_CHARS {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"question too long\"}",
                    );
                    return;
                }
                let allowed = ASK_RATE
                    .lock()
                    .is_ok_and(|mut g| g.allow(peer_ip, now(), ASK_RATE_LIMIT));
                if !allowed {
                    respond(
                        stream,
                        429,
                        "application/json",
                        "{\"error\":\"too many questions; wait a minute\"}",
                    );
                    return;
                }
                let ans = ask(&conn, q);
                let entries = config_entries();
                let citations = ans
                    .get("citations")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                sse_open(stream);
                let evidence: Vec<String> = citations
                    .iter()
                    .filter_map(|c| c.get("excerpt").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect();
                let mut streamed = false;
                if feature_enabled(&entries, "ask_stream") {
                    let (strategy, _fallback) = resolve_strategy(&entries, &conn, "ask", now());
                    if strategy == "model"
                        && !evidence.is_empty()
                        && let (Some(pr), Some((_, sys))) =
                            (provider_for(&entries, "ask"), prompt_for("ask"))
                    {
                        streamed = chat_completion_stream(
                            &pr.endpoint,
                            &pr.model,
                            sys,
                            &format!("Question: {q}\nEvidence:\n{}", evidence.join("\n")),
                            |delta| sse_event(stream, &json!({"delta": delta}).to_string()),
                        )
                        .is_some();
                    }
                }
                if !streamed {
                    let answer = ans.get("answer").and_then(Value::as_str).unwrap_or("");
                    if !answer.is_empty() {
                        sse_event(stream, &json!({"delta": answer}).to_string());
                    }
                }
                // Final event: the exact extractive citations, then done.
                sse_event(
                    stream,
                    &json!({"citations": citations, "done": true}).to_string(),
                );
            }
            #[cfg(not(feature = "cloud"))]
            "/api/research" => {
                // Rate limit before any work: each accepted enqueue becomes
                // a model job, so unbounded posting would bloat the queue
                // and the budget accounting.
                let allowed = RESEARCH_RATE
                    .lock()
                    .is_ok_and(|mut g| g.allow(peer_ip, now(), RESEARCH_RATE_LIMIT));
                if !allowed {
                    respond(
                        stream,
                        429,
                        "application/json",
                        "{\"error\":\"too many research requests; wait a minute\"}",
                    );
                    return;
                }
                let id = v.get("story_id").and_then(Value::as_i64).unwrap_or(0);
                if get_story(&conn, id).is_none() {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                    return;
                }
                let job = enqueue_research(&conn, id);
                respond(
                    stream,
                    200,
                    "application/json",
                    &json!({"queued": true, "story_id": id, "job": job, "status": "queued"})
                        .to_string(),
                );
            }
            _ => respond(stream, 404, "application/json", "{\"error\":\"not found\"}"),
        }
        return;
    }
    respond(stream, 405, "text/plain", "method not allowed");
}
