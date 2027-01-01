//! T35: HTTP integration tests over a real socket. Spawns the release/debug
//! binary on an ephemeral port with a temp home and speaks raw HTTP, so
//! status lines, headers, sealed-page pinning and pairing are exercised
//! exactly as a browser sees them.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    base: String,
    home: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// Kills a spawned test process on drop, even when the test panics. A
/// `Child` that is merely dropped keeps running, so an x01 socat proxy left
/// alive by a failed assertion would leak a listening process (reparented to
/// the user init) instead of dying with the test.
struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn run(home: &PathBuf, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(args)
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run rainbow");
    assert!(
        out.status.success(),
        "args {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn start() -> Server {
    let home = std::env::temp_dir().join(format!(
        "rainbow-http-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["serve", &format!("127.0.0.1:{port}")])
        .env("RAINBOW_HOME", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve");
    let base = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if req(&base, "GET", "/healthz", &[], None).is_ok() {
            break;
        }
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    Server { child, base, home }
}

/// Raw GET with a Range header; the body stays exact bytes (binary media
/// would not survive the lossy UTF-8 conversion in `req`). Returns
/// (status, lowercased headers, body bytes).
fn raw_range_req(base: &str, path: &str, range: &str) -> (u16, String, Vec<u8>) {
    let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let head = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: {range}\r\nConnection: close\r\n\r\n"
    );
    s.write_all(head.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let headers = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status: u16 = headers
        .split_whitespace()
        .nth(1)
        .and_then(|t| t.parse().ok())
        .unwrap_or(0);
    (status, headers, raw[split + 4..].to_vec())
}

struct Resp {
    status: u16,
    headers: String,
    body: String,
}

fn req(
    base: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> std::io::Result<Resp> {
    let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut head =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        let _ = write!(head, "{k}: {v}\r\n");
    }
    if let Some(b) = body {
        let _ = write!(
            head,
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        );
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes())?;
    if let Some(b) = body {
        s.write_all(b.as_bytes())?;
    }
    let mut raw = Vec::new();
    s.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (h, b) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status: u16 = h
        .split_whitespace()
        .nth(1)
        .unwrap_or("0")
        .parse()
        .unwrap_or(0);
    Ok(Resp {
        status,
        headers: h.to_ascii_lowercase(),
        body: b.to_string(),
    })
}

/// Sends raw request bytes and parses the response. For request shapes the
/// `req` helper cannot produce — e.g. a single non-loopback Host header,
/// which would otherwise need a second Host line (T59 rejects duplicates).
fn raw_req(port: u16, raw: &str) -> std::io::Result<Resp> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.write_all(raw.as_bytes())?;
    let mut wire = Vec::new();
    s.read_to_end(&mut wire)?;
    let text = String::from_utf8_lossy(&wire).into_owned();
    let (h, b) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status: u16 = h
        .split_whitespace()
        .nth(1)
        .unwrap_or("0")
        .parse()
        .unwrap_or(0);
    Ok(Resp {
        status,
        headers: h.to_ascii_lowercase(),
        body: b.to_string(),
    })
}

fn first_story_id(feed: &str) -> i64 {
    feed.split_once("/story/")
        .expect("feed has a story link")
        .1
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

/// The headline text of the card linking to `id`, HTML-escaped exactly as
/// the feed renders it, so it can be matched against the story view's <h1>.
fn title_for(feed: &str, id: i64) -> String {
    let marker = format!("href=\"/story/{id}\"");
    let (_, rest) = feed
        .split_once(&marker)
        .unwrap_or_else(|| panic!("feed has a link for story {id}"));
    let (_, after) = rest.split_once('>').expect("story link tag closes");
    after
        .split_once("</a>")
        .map(|(t, _)| t.to_string())
        .expect("story link has text")
}

#[test]
fn http_route_table_statuses_and_csp() {
    let srv = start();
    for path in [
        "/",
        "/feed",
        "/search",
        "/saved",
        "/sources",
        "/preferences",
        "/settings",
        "/what-changed",
        "/pair",
        "/healthz",
        "/assets/ui.css",
        "/assets/ui.js",
        "/assets/boot.js",
    ] {
        let r = req(&srv.base, "GET", path, &[], None).unwrap();
        assert_eq!(
            r.status,
            200,
            "{path}: {}",
            r.headers.lines().next().unwrap_or("")
        );
        assert!(
            r.headers.contains("content-security-policy"),
            "{path} missing CSP"
        );
        assert!(
            !r.headers.contains("unsafe-inline"),
            "{path} CSP still allows unsafe-inline"
        );
        assert!(
            r.headers.contains("x-content-type-options: nosniff"),
            "{path} missing nosniff"
        );
        assert!(
            r.headers.contains("referrer-policy: no-referrer"),
            "{path} missing referrer policy"
        );
        assert!(
            r.headers.contains("permissions-policy:"),
            "{path} missing permissions policy"
        );
    }
    assert_eq!(
        req(&srv.base, "GET", "/no-such-page", &[], None)
            .unwrap()
            .status,
        404
    );
    let api = req(&srv.base, "GET", "/api/sources", &[], None).unwrap();
    assert_eq!(api.status, 200);
    assert!(
        api.body.contains("\"sources\"") || api.body.contains("sources"),
        "api/sources body: {}",
        api.body
    );
}

#[test]
fn http_duplicate_host_is_rejected_with_400() {
    // T59/F27: the req helper always sends one Host header, so passing a
    // second one makes a request-smuggling attempt. It must be a 400, not
    // silently overwritten or honoured.
    let srv = start();
    let r = req(&srv.base, "GET", "/", &[("Host", "evil.example")], None).unwrap();
    assert_eq!(
        r.status, 400,
        "duplicate Host must be a 400, got {} ({})",
        r.status, r.body
    );
}

#[test]
fn health_and_assets_do_not_require_migration() {
    // T55/F23: /healthz and the static assets are answered on the fast path
    // before the database opens, so warm requests neither open nor migrate the
    // DB. Prove it by making the database file unopenable: the fast-path routes
    // must still answer 200, while the per-request `open_db` the old code ran
    // would err_exit and kill the server (so this fails without the fast path).
    use std::os::unix::fs::PermissionsExt;
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    assert!(db.exists(), "init should have created the database");
    // Mode 000 denies every open, even to the owner, so a fresh
    // `Connection::open` fails with EACCES. The fast path never opens it.
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o000)).unwrap();
    let health = req(&srv.base, "GET", "/healthz", &[], None);
    let css = req(&srv.base, "GET", "/assets/ui.css", &[], None);
    // Restore first so the temp-home cleanup can remove the file.
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o600)).unwrap();
    let health = health.unwrap();
    assert_eq!(health.status, 200, "healthz must not need the DB");
    assert_eq!(health.body, "ok");
    let css = css.unwrap();
    assert_eq!(css.status, 200, "assets must not need the DB");
    assert!(
        css.headers.contains("content-security-policy"),
        "fast-path assets keep the security headers"
    );
}

#[test]
fn http_cross_site_post_rejected_and_save_works() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    let bad = req(
        &srv.base,
        "POST",
        "/api/save",
        &[("Origin", "http://evil.example")],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(bad.status, 403, "cross-site POST must be rejected");
    let ok = req(
        &srv.base,
        "POST",
        "/api/save",
        &[("Origin", &srv.base)],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    let saved = req(&srv.base, "GET", "/saved", &[], None).unwrap();
    assert_eq!(saved.status, 200);
    assert!(
        saved.body.contains(&format!("data-id=\"{id}\"")),
        "saved page lists story {id}"
    );
}

#[test]
fn http_pairing_flow_issues_cookie() {
    let srv = start();
    let out = run(&srv.home, &["pair", "phone"]);
    let code = out
        .split_whitespace()
        .nth(3)
        .expect("pair output has code: {out}");
    let bad = req(
        &srv.base,
        "POST",
        "/api/pair",
        &[],
        Some(r#"{"code":"0000000000000000"}"#),
    )
    .unwrap();
    assert_eq!(bad.status, 403);
    let ok = req(
        &srv.base,
        "POST",
        "/api/pair",
        &[],
        Some(&format!(r#"{{"code":"{code}"}}"#)),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(
        ok.headers.contains("set-cookie: rainbow_pair="),
        "pairing must set session cookie"
    );
    assert!(
        ok.headers.contains("httponly"),
        "session cookie must be HttpOnly"
    );
    assert!(
        ok.headers.contains("samesite=strict"),
        "session cookie is SameSite=Strict"
    );
    let reuse = req(
        &srv.base,
        "POST",
        "/api/pair",
        &[],
        Some(&format!(r#"{{"code":"{code}"}}"#)),
    )
    .unwrap();
    assert_eq!(reuse.status, 403, "pairing codes are one-time");
}

#[test]
fn http_pair_rate_limit_hits_429_for_one_client() {
    // T70: the pairing endpoint still rate-limits a single client end to end.
    // Ten requests fit the 10/min window (an invalid code yields 403, i.e.
    // allowed); the eleventh is refused with 429. Per-peer independence (two
    // clients not sharing a quota) is proven at the RateLimiter level in
    // tests/misc.rs, since a loopback client cannot present a second source
    // address without socket-level binding.
    let srv = start();
    let body = Some(r#"{"code":"0000000000000000"}"#);
    for i in 0..10 {
        let r = req(&srv.base, "POST", "/api/pair", &[], body).unwrap();
        assert_ne!(
            r.status, 429,
            "request {i} should be allowed, got {}",
            r.status
        );
    }
    let r = req(&srv.base, "POST", "/api/pair", &[], body).unwrap();
    assert_eq!(r.status, 429, "the 11th request is rate-limited");
}

#[test]
fn http_sealed_page_byte_identical_on_repeat() {
    let srv = start();
    let first = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    let second = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    assert_eq!(first.status, 200);
    assert_eq!(
        first.body, second.body,
        "sealed page 1 must be byte-identical"
    );
    // G11: the sealed HTML page must not be cached, so a phone back/reload
    // never shows a stale visit (assets keep their own immutable/short cache).
    assert!(
        first.headers.contains("cache-control: no-cache"),
        "sealed page must send Cache-Control: no-cache, got: {}",
        first.headers
    );
    // Beyond-the-end pages are not sealed and return 200 with no story links.
    let beyond = req(&srv.base, "GET", "/feed?page=99", &[], None).unwrap();
    assert_eq!(beyond.status, 200);
    assert!(
        !beyond.body.contains("/story/"),
        "beyond-end page must not invent stories"
    );
}

#[test]
fn http_story_view_renders_and_missing_404s() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    let title = title_for(&feed, id);
    let story = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(story.status, 200, "story view must render");
    assert!(
        story.body.contains(&title),
        "story view must show the headline"
    );
    assert!(
        story.body.contains("class=\"article\""),
        "story view is an article"
    );
    assert!(
        story.body.contains("Why this story?"),
        "story view carries the Why panel"
    );
    assert!(
        story.body.contains("data-action=\"feedback\""),
        "story view offers feedback"
    );
    assert!(
        story.body.contains("Open original"),
        "story view links the original"
    );
    let missing = req(&srv.base, "GET", "/story/99999999", &[], None).unwrap();
    assert_eq!(missing.status, 404, "unknown story id must 404");
}

#[test]
fn http_dates_carry_semantic_time_elements() {
    // The byline and card dates read as friendly text, but machines get
    // an exact day: every rendered date sits in a <time datetime>.
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    assert!(
        feed.contains("<time datetime=\""),
        "feed card dates are semantic"
    );
    let id = first_story_id(&feed);
    let story = req(&srv.base, "GET", &format!("/story/{id}"), &[], None)
        .unwrap()
        .body;
    assert!(
        story.contains("<time datetime=\""),
        "story byline date is semantic"
    );
    // The datetime value is a real ISO day, YYYY-MM-DD.
    let at = story.find("<time datetime=\"").expect("time element");
    let day: String = story[at + 16..].chars().take(10).collect();
    let ok = day.chars().enumerate().all(|(i, c)| match i {
        4 | 7 => c == '-',
        _ => c.is_ascii_digit(),
    });
    assert!(ok, "datetime is YYYY-MM-DD: {day:?}");
}

#[test]
fn http_search_returns_matches_and_zero_state() {
    let srv = start();
    let hit = req(&srv.base, "GET", "/search?q=lunar", &[], None).unwrap();
    assert_eq!(hit.status, 200);
    assert!(hit.body.contains("result(s)"), "search reports a count");
    assert!(hit.body.contains("lunar"), "search echoes the matched term");
    assert!(hit.body.contains("/story/"), "search results link stories");
    let miss = req(&srv.base, "GET", "/search?q=xyzzynotfoundxyz", &[], None).unwrap();
    assert_eq!(miss.status, 200);
    assert!(
        miss.body.contains("0 result(s)"),
        "no-match search reports zero, body: {}",
        &miss.body[..miss.body.len().min(200)]
    );
}

#[test]
fn http_search_highlights_case_folding_unicode_without_panicking() {
    let srv = start();
    // A story whose body carries case-changing Unicode: ẞ (U+1E9E) lowercases
    // to ß (U+00DF), a 3->2 byte change, so a highlight offset taken from the
    // lowercased text can land mid-character in the original. That used to
    // panic the request thread on /search; it must now render a clean 200 with
    // the span highlighted. Query is the browser form of "ẞX" (percent-encoded).
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,source,body,topic,published,significance,independent)
         VALUES('https://casefold.example/sharp-s','Casefold probe','A probe.','Casefold Wire',
                'grüße ẞẞx straße','world',1,10,1)",
        [],
    )
    .unwrap();
    drop(conn);
    let hit = req(&srv.base, "GET", "/search?q=%E1%BA%9EX", &[], None).unwrap();
    assert_eq!(
        hit.status, 200,
        "case-folded search must not crash the request"
    );
    assert!(
        hit.body.contains("Casefold probe"),
        "the probe story is a search result"
    );
    assert!(
        hit.body.contains("<mark>"),
        "the matched span is highlighted, body: {}",
        &hit.body[..hit.body.len().min(300)]
    );
}

/// `data-topic` attributes carry owner-supplied topic strings (source
/// topics and preference topics are length-validated only, so quotes,
/// angle brackets and ampersands reach the page). They sit in
/// double-quoted HTML attributes, so the escape must be the attribute
/// one (`& < > "`), not a JS-string escape: a raw `"` would break out
/// of the attribute. Read back via getAttribute, the JS must receive the
/// exact original topic.
#[test]
fn http_data_topic_attributes_use_html_attribute_escaping() {
    let srv = start();
    let escaped = "q&quot;a&lt;b&gt;c&amp;d";
    let db = srv.home.join("rainbow.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,source,body,topic,published,significance,independent)
         VALUES('https://hostile.example/topic','Hostile topic probe','A probe.','Hostile Wire',
                'Body text for the probe story, long enough to render.','q\"a<b>c&d',1,10,1)",
        [],
    )
    .unwrap();
    let id: i64 = conn
        .query_row("SELECT last_insert_rowid()", [], |r| r.get(0))
        .unwrap();
    conn.execute(
        "INSERT INTO preferences(topic,weight,updated) VALUES('q\"a<b>c&d',2,0)",
        [],
    )
    .unwrap();
    drop(conn);

    // The value of the first data-topic="..." attribute on the page.
    let first_data_topic = |body: &str| -> Option<String> {
        let (_, rest) = body.split_once("data-topic=\"")?;
        let (value, _) = rest.split_once('"')?;
        Some(value.to_string())
    };

    // Story page: the topic-weight buttons carry data-topic.
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert_eq!(
        first_data_topic(&page.body).as_deref(),
        Some(escaped),
        "story page data-topic is attribute-escaped"
    );
    assert!(
        !page.body.contains("data-topic=\"q\"a"),
        "no raw-quote breakout on the story page"
    );

    // Preferences page: the remove button carries the same attribute.
    let prefs = req(&srv.base, "GET", "/preferences", &[], None).unwrap();
    assert_eq!(prefs.status, 200);
    assert_eq!(
        first_data_topic(&prefs.body).as_deref(),
        Some(escaped),
        "preferences page data-topic is attribute-escaped"
    );
    assert!(
        !prefs.body.contains("data-topic=\"q\"a"),
        "no raw-quote breakout on the preferences page"
    );
}

/// A feed item's URL is publisher-supplied and could carry any scheme.
/// Only http(s) may become a clickable link; a `javascript:` (or other
/// non-http) URL must not render an "Open original" anchor at all. The
/// stored URL is untouched (it is the identity key), so the page simply
/// has no external link for that story.
#[test]
fn http_story_page_omits_link_for_non_http_url() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,source,body,topic,published,significance,independent)
         VALUES('javascript:alert(1)','Hostile link probe','A probe.','Hostile Wire',
                'Body text for the probe story, long enough to render.','world',1,10,1)",
        [],
    )
    .unwrap();
    let id: i64 = conn
        .query_row("SELECT last_insert_rowid()", [], |r| r.get(0))
        .unwrap();
    drop(conn);
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        !page.body.contains("Open original"),
        "a javascript: URL must not render an Open original link"
    );
    assert!(
        !page.body.contains("javascript:"),
        "no javascript: href anywhere on the page"
    );
}

/// The gist panel's citation list links each excerpt to the story URL.
/// For a non-http story URL the excerpt must still render (the grounding
/// signal stays) but as an unlinked quote, never as a javascript: href.
#[test]
fn http_gist_citation_unlinked_for_non_http_url() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('javascript:alert(1)','Hostile cite probe','Body text long enough for the summary path to have real grounded text to work with.','TestWire','world','en',1,40,1,1,0,1)",
        [],
    )
    .unwrap();
    let id: i64 = conn
        .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
        .unwrap();
    conn.execute(
        "INSERT INTO story_summaries(story_id,revision,body,model,citations,created)
         VALUES(?1,1,'A grounded gist.','strata-qwen4','[{\"revision\":1,\"start\":0,\"end\":10,\"excerpt\":\"a grounded quote from the article\",\"checked\":true}]',1)",
        rusqlite::params![id],
    )
    .unwrap();
    drop(conn);
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains("a grounded quote from the article"),
        "the citation excerpt still renders"
    );
    assert!(
        !page.body.contains("href=\"javascript:"),
        "a non-http URL must not become a citation link"
    );
}

#[test]
fn http_search_zero_state_survives_embedding_fallback_collisions() {
    let srv = start();
    run(&srv.home, &["reindex"]);
    let hit = req(&srv.base, "GET", "/search?q=lunar", &[], None).unwrap();
    assert_eq!(hit.status, 200);
    assert!(
        hit.body.contains("/story/"),
        "real term still finds stories"
    );
    let miss = req(&srv.base, "GET", "/search?q=zzzxxynomatch", &[], None).unwrap();
    assert_eq!(miss.status, 200);
    assert!(
        miss.body.contains("0 result(s)") && !miss.body.contains("class=\"card\""),
        "unrelated query must not surface hashed-embedding collision matches"
    );
}

#[test]
fn http_host_header_enforced() {
    let srv = start();
    let port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    // A non-local Host is rejected before any routing (I07). Sent as a
    // single Host header: a duplicate Host line is a separate smuggling
    // rejection (T59/F27), covered by http_duplicate_host_is_rejected_with_400.
    let bad = raw_req(
        port,
        "GET /feed HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n",
    )
    .unwrap();
    assert_eq!(bad.status, 403, "non-local Host must be forbidden");
    // Prefix look-alikes are not local hosts either.
    let prefix = raw_req(
        port,
        "GET /feed HTTP/1.1\r\nHost: 127.attacker.example\r\nConnection: close\r\n\r\n",
    )
    .unwrap();
    assert_eq!(
        prefix.status, 403,
        "prefix host look-alike must be forbidden"
    );
    // The loopback Host the harness sends by default is accepted.
    let ok = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(ok.status, 200);
    // A POST from another local port is a different origin.
    let id = first_story_id(&ok.body);
    let cross_port = req(
        &srv.base,
        "POST",
        "/api/save",
        &[("Origin", "http://127.0.0.1:9")],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(cross_port.status, 403, "cross-port Origin is rejected");
}

#[test]
fn http_feedback_api_records_and_validates_kind() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    let ok = req(
        &srv.base,
        "POST",
        "/api/feedback",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"story_id":{id},"kind":"useful"}}"#)),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(ok.body.contains("\"ok\":true"), "feedback is accepted");
    let bad = req(
        &srv.base,
        "POST",
        "/api/feedback",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"story_id":{id},"kind":"bogus"}}"#)),
    )
    .unwrap();
    assert_eq!(bad.status, 400, "unknown feedback kind must be rejected");
    // T64: a non-positive or missing story_id is refused, and a positive
    // but absent one is a 404 — none of them write a diary row.
    let neg = req(
        &srv.base,
        "POST",
        "/api/feedback",
        &[("Origin", &srv.base)],
        Some(r#"{"story_id":-1,"kind":"useful"}"#),
    )
    .unwrap();
    assert_eq!(
        neg.status, 400,
        "negative story_id must be rejected: {}",
        neg.body
    );
    let absent = req(
        &srv.base,
        "POST",
        "/api/feedback",
        &[("Origin", &srv.base)],
        Some(r#"{"story_id":999999,"kind":"useful"}"#),
    )
    .unwrap();
    assert_eq!(
        absent.status, 404,
        "absent story must be a 404: {}",
        absent.body
    );
    assert!(
        absent.body.contains("story not found"),
        "404 names the reason: {}",
        absent.body
    );
    let missing = req(
        &srv.base,
        "POST",
        "/api/feedback",
        &[("Origin", &srv.base)],
        Some(r#"{"kind":"useful"}"#),
    )
    .unwrap();
    assert_eq!(
        missing.status, 400,
        "missing story_id must be rejected: {}",
        missing.body
    );
}

#[test]
fn http_topic_weight_adjust_round_trips() {
    let srv = start();
    let ok = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science","delta":1}"#),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    assert_eq!(prefs.status, 200);
    assert!(
        prefs.body.contains("\"topic\":\"science\"") && prefs.body.contains("\"weight\":1"),
        "preference reflects the adjustment: {}",
        prefs.body
    );
    let bad = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science"}"#),
    )
    .unwrap();
    assert_eq!(bad.status, 400, "missing delta must be rejected");

    // An out-of-range delta must not overflow the i64 add: it saturates and
    // clamps to the preference bound instead of panicking (debug builds) or
    // wrapping to a nonsensical value (release builds). Seed the weight at the
    // upper bound first, then add i64::MAX so the sum genuinely overflows.
    let seed = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"overflowtopic","delta":5}"#),
    )
    .unwrap();
    assert_eq!(seed.status, 200, "{}", seed.body);
    let huge = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"overflowtopic","delta":9223372036854775807}"#),
    )
    .unwrap();
    assert_eq!(huge.status, 200, "{}", huge.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    assert!(
        prefs.body.contains("\"topic\":\"overflowtopic\"") && prefs.body.contains("\"weight\":5"),
        "a huge delta clamps to the bound, not an overflow: {}",
        prefs.body
    );
}

#[test]
fn http_preference_topics_are_bounded_and_trimmed() {
    let srv = start();
    // Preference topics are learned labels, not free text. The request
    // body cap is ~1 MB and repeatable, so the API bounds the topic itself:
    // overlong and empty topics are refused on every preference endpoint
    // instead of being stored in preferences/diary.
    let long = "x".repeat(201);
    let prefer = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"topic":"{long}","weight":1}}"#)),
    )
    .unwrap();
    assert_eq!(
        prefer.status, 400,
        "overlong topic refused: {}",
        prefer.body
    );
    let adjust = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"topic":"{long}","delta":1}}"#)),
    )
    .unwrap();
    assert_eq!(
        adjust.status, 400,
        "overlong topic refused: {}",
        adjust.body
    );
    let remove = req(
        &srv.base,
        "POST",
        "/api/preference/remove",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"topic":"{long}"}}"#)),
    )
    .unwrap();
    assert_eq!(
        remove.status, 400,
        "overlong topic refused: {}",
        remove.body
    );

    // Empty names nothing and is refused too.
    let empty = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"","weight":1}"#),
    )
    .unwrap();
    assert_eq!(empty.status, 400, "empty topic refused: {}", empty.body);

    // The bound itself (200 chars) is accepted, and surrounding whitespace
    // is trimmed so "  padded  " learns as "padded".
    let ok_topic = "y".repeat(200);
    let ok = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"topic":"{ok_topic}","weight":2}}"#)),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    let padded = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"  padded  ","delta":1}"#),
    )
    .unwrap();
    assert_eq!(padded.status, 200, "{}", padded.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&prefs.body).unwrap();
    assert_eq!(
        pref_weight(&d, &ok_topic),
        Some(2),
        "the bound-length topic is learned: {}",
        prefs.body
    );
    assert_eq!(
        pref_weight(&d, "padded"),
        Some(1),
        "whitespace is trimmed: {}",
        prefs.body
    );
    assert!(
        !prefs.body.contains(&long),
        "the overlong topic is never stored: {}",
        prefs.body
    );

    // The preferences form enforces the same bound client-side.
    let page = req(&srv.base, "GET", "/preferences", &[], None).unwrap();
    assert!(
        page.body.contains(r#"id="pref-topic""#) && page.body.contains(r#"maxlength="200""#),
        "the topic input carries the API bound as maxlength"
    );
}

#[test]
fn http_sources_add_guard_rejects_private_and_empty() {
    let srv = start();
    // Empty name is rejected before any network/DNS work.
    let empty = req(
        &srv.base,
        "POST",
        "/api/sources/add",
        &[("Origin", &srv.base)],
        Some(r#"{"name":"","url":"https://example.com/feed.xml"}"#),
    )
    .unwrap();
    assert_eq!(empty.status, 400, "empty name must be rejected");
    // Private/loopback IP literals are blocked by the SSRF guard without DNS.
    for url in ["http://192.168.1.1/feed.xml", "http://127.0.0.1/feed.xml"] {
        let r = req(
            &srv.base,
            "POST",
            "/api/sources/add",
            &[("Origin", &srv.base)],
            Some(&format!(r#"{{"name":"Evil","url":"{url}"}}"#)),
        )
        .unwrap();
        assert_eq!(r.status, 400, "private source {url} must be rejected");
        assert!(
            r.body.to_lowercase().contains("private"),
            "the refusal names the actual guard: {}",
            r.body
        );
    }
    let page = req(&srv.base, "GET", "/sources", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(page.body.contains("data-action=\"add-source\""));
    assert!(page.body.contains("Export OPML") && page.body.contains("Import OPML"));
    assert!(page.body.contains("class=\"health"));
    // The CLI path shares the same URL guard: a private URL must be refused.
    let cli = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["add-source", "Evil", "http://192.168.1.9/feed.xml", "world"])
        .env("RAINBOW_HOME", &srv.home)
        .output()
        .unwrap();
    assert!(
        !cli.status.success(),
        "CLI add-source must refuse a private URL: {}",
        String::from_utf8_lossy(&cli.stderr)
    );
    assert!(
        String::from_utf8_lossy(&cli.stderr)
            .to_string()
            .to_lowercase()
            .contains("private"),
        "CLI names the guard: {}",
        String::from_utf8_lossy(&cli.stderr)
    );
}

/// The id of the source listed under `url`, or 0 when it is not listed.
/// Source ids start at 1, so 0 unambiguously means "absent".
fn listed_source_id(base: &str, url: &str) -> i64 {
    let list = req(base, "GET", "/api/sources", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&list.body).unwrap();
    d["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["url"].as_str() == Some(url))
        .and_then(|s| s["id"].as_i64())
        .unwrap_or(0)
}

fn listed_source_enabled(base: &str, id: i64) -> bool {
    let list = req(base, "GET", "/api/sources", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&list.body).unwrap();
    d["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["id"].as_i64() == Some(id))
        .and_then(|s| s["enabled"].as_bool())
        .unwrap_or(false)
}

fn pref_weight(d: &serde_json::Value, topic: &str) -> Option<i64> {
    d["preferences"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["topic"].as_str() == Some(topic))
        .and_then(|p| p["weight"].as_i64())
}

/// A public IP literal passes the SSRF guard without DNS, so these tests stay
/// hermetic: the endpoints only manage the subscription row, never fetch.
const PROBE_FEED: &str = "https://93.184.216.34/feed.xml";

#[test]
fn http_sources_toggle_and_delete_round_trip() {
    let srv = start();
    let add = req(
        &srv.base,
        "POST",
        "/api/sources/add",
        &[("Origin", &srv.base)],
        Some(&format!(
            r#"{{"name":"Toggle Probe","url":"{PROBE_FEED}","topic":"world"}}"#
        )),
    )
    .unwrap();
    assert_eq!(add.status, 200, "{}", add.body);
    let id = listed_source_id(&srv.base, PROBE_FEED);
    assert!(id > 0, "the added source appears in /api/sources");

    // Explicit disable, then a bare toggle (no `enabled`) flips it back on.
    let off = req(
        &srv.base,
        "POST",
        "/api/sources/toggle",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{id},"enabled":false}}"#)),
    )
    .unwrap();
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(
        !listed_source_enabled(&srv.base, id),
        "toggle enabled:false disables the source"
    );
    let flip = req(
        &srv.base,
        "POST",
        "/api/sources/toggle",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(flip.status, 200, "{}", flip.body);
    assert!(
        listed_source_enabled(&srv.base, id),
        "a bare toggle flips the source back on"
    );

    // An unknown id is a 404, and a cross-site toggle is rejected.
    let missing = req(
        &srv.base,
        "POST",
        "/api/sources/toggle",
        &[("Origin", &srv.base)],
        Some(r#"{"id":999999,"enabled":true}"#),
    )
    .unwrap();
    assert_eq!(missing.status, 404, "toggling an unknown source must 404");
    let bad = req(
        &srv.base,
        "POST",
        "/api/sources/toggle",
        &[("Origin", "http://evil.example")],
        Some(&format!(r#"{{"id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(bad.status, 403, "cross-site toggle must be rejected");

    // Delete removes the row; it no longer appears in the list.
    let del = req(
        &srv.base,
        "POST",
        "/api/sources/delete",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(del.status, 200, "{}", del.body);
    assert_eq!(
        listed_source_id(&srv.base, PROBE_FEED),
        0,
        "the deleted source is gone from /api/sources"
    );
    let del_missing = req(
        &srv.base,
        "POST",
        "/api/sources/delete",
        &[("Origin", &srv.base)],
        Some(r#"{"id":999999}"#),
    )
    .unwrap();
    assert_eq!(
        del_missing.status, 404,
        "deleting an unknown source must 404"
    );
}

#[test]
fn http_sources_import_validates_and_counts() {
    let srv = start();
    // A whitespace-only document is rejected before any parsing.
    let empty = req(
        &srv.base,
        "POST",
        "/api/sources/import",
        &[("Origin", &srv.base)],
        Some(r#"{"opml":"   "}"#),
    )
    .unwrap();
    assert_eq!(empty.status, 400, "an empty OPML must be rejected");
    assert!(
        empty.body.contains("opml required"),
        "the error names the missing field: {}",
        empty.body
    );

    let good = format!(
        r#"<opml version="2.0"><body><outline text="Import Probe" xmlUrl="{PROBE_FEED}" topic="world"/></body></opml>"#
    );
    let import = |body: String| {
        req(
            &srv.base,
            "POST",
            "/api/sources/import",
            &[("Origin", &srv.base)],
            Some(&body),
        )
        .unwrap()
    };
    let ok = import(format!(
        r#"{{"opml":{}}}"#,
        serde_json::to_string(&good).unwrap()
    ));
    assert_eq!(ok.status, 200, "{}", ok.body);
    let d: serde_json::Value = serde_json::from_str(&ok.body).unwrap();
    assert_eq!(
        d["added"].as_i64(),
        Some(1),
        "the valid outline imports one source: {}",
        ok.body
    );
    assert_eq!(
        d["rejected"].as_array().map(Vec::len),
        Some(0),
        "nothing is rejected: {}",
        ok.body
    );
    assert!(
        listed_source_id(&srv.base, PROBE_FEED) > 0,
        "the source is listed"
    );

    // Re-importing the same URL is ignored (INSERT OR IGNORE), not duplicated.
    let again = import(format!(
        r#"{{"opml":{}}}"#,
        serde_json::to_string(&good).unwrap()
    ));
    let d2: serde_json::Value = serde_json::from_str(&again.body).unwrap();
    assert_eq!(
        d2["added"].as_i64(),
        Some(0),
        "a duplicate import adds nothing: {}",
        again.body
    );

    // A private URL is rejected by the guard without DNS and not imported.
    let evil = r#"<opml version="2.0"><body><outline text="Evil" xmlUrl="http://127.0.0.1/feed.xml" topic="world"/></body></opml>"#;
    let bad = import(format!(
        r#"{{"opml":{}}}"#,
        serde_json::to_string(evil).unwrap()
    ));
    assert_eq!(bad.status, 200, "{}", bad.body);
    let db: serde_json::Value = serde_json::from_str(&bad.body).unwrap();
    assert_eq!(
        db["added"].as_i64(),
        Some(0),
        "a private URL is not imported: {}",
        bad.body
    );
    assert_eq!(
        db["rejected"].as_array().map(Vec::len),
        Some(1),
        "the guard refusal is counted, not silent: {}",
        bad.body
    );

    // A cross-site import is rejected.
    let cross = req(
        &srv.base,
        "POST",
        "/api/sources/import",
        &[("Origin", "http://evil.example")],
        Some(&format!(
            r#"{{"opml":{}}}"#,
            serde_json::to_string(&good).unwrap()
        )),
    )
    .unwrap();
    assert_eq!(cross.status, 403, "cross-site import must be rejected");
}

#[test]
fn http_sources_export_round_trips_back_through_import() {
    // The source list is the owner's most valuable data and
    // /sources/export is its portability path. The CLI round-trip covers
    // export/import through the binary; this covers the HTTP route
    // itself (previously untested): it serves OPML 2.0 under the OPML
    // content type, and the very document it serves can be fed back into
    // /api/sources/import to restore the subscription set after a delete
    // — a backup/restore cycle over the wire.
    let srv = start();
    // Hermetic like the rest of the source tests: public IP literals pass
    // the URL guard without DNS. Drop the synthetic fixture source first
    // so the export carries only these two and the import never has to
    // resolve a hostname.
    let fixture = listed_source_id(&srv.base, "https://fixture.rainbow.local/feed.xml");
    if fixture > 0 {
        let del = req(
            &srv.base,
            "POST",
            "/api/sources/delete",
            &[("Origin", &srv.base)],
            Some(&format!(r#"{{"id":{fixture}}}"#)),
        )
        .unwrap();
        assert_eq!(del.status, 200, "{}", del.body);
    }
    let second = "https://8.8.8.8/feed.xml";
    for (name, url) in [("Export Probe", PROBE_FEED), ("Export Probe 2", second)] {
        let add = req(
            &srv.base,
            "POST",
            "/api/sources/add",
            &[("Origin", &srv.base)],
            Some(&format!(
                r#"{{"name":"{name}","url":"{url}","topic":"world"}}"#
            )),
        )
        .unwrap();
        assert_eq!(add.status, 200, "{}", add.body);
    }

    // The route serves OPML 2.0 under the OPML content type, carrying
    // both sources.
    let export = req(&srv.base, "GET", "/sources/export", &[], None).unwrap();
    assert_eq!(export.status, 200, "{}", export.body);
    assert!(
        export.headers.to_lowercase().contains("text/x-opml"),
        "export is served as OPML: {}",
        export.headers
    );
    assert!(
        export.body.contains("<opml version=\"2.0\">"),
        "export is OPML 2.0: {}",
        export.body
    );
    for url in [PROBE_FEED, second] {
        assert!(
            export.body.contains(url),
            "export carries {url}: {}",
            export.body
        );
    }

    // Delete both, confirm they are gone, then restore from exactly the
    // document the route served.
    for url in [PROBE_FEED, second] {
        let id = listed_source_id(&srv.base, url);
        assert!(id > 0, "{url} is listed before delete");
        let del = req(
            &srv.base,
            "POST",
            "/api/sources/delete",
            &[("Origin", &srv.base)],
            Some(&format!(r#"{{"id":{id}}}"#)),
        )
        .unwrap();
        assert_eq!(del.status, 200, "{}", del.body);
        assert_eq!(listed_source_id(&srv.base, url), 0, "{url} is gone");
    }

    let import = req(
        &srv.base,
        "POST",
        "/api/sources/import",
        &[("Origin", &srv.base)],
        Some(&format!(
            r#"{{"opml":{}}}"#,
            serde_json::to_string(&export.body).unwrap()
        )),
    )
    .unwrap();
    assert_eq!(import.status, 200, "{}", import.body);
    let d: serde_json::Value = serde_json::from_str(&import.body).unwrap();
    assert_eq!(
        d["added"].as_i64(),
        Some(2),
        "both sources restore from the served document: {}",
        import.body
    );
    assert_eq!(
        d["rejected"].as_array().map(Vec::len),
        Some(0),
        "nothing is rejected: {}",
        import.body
    );
    for url in [PROBE_FEED, second] {
        assert!(
            listed_source_id(&srv.base, url) > 0,
            "{url} is back after the round-trip"
        );
    }
}

#[test]
fn http_preference_remove_round_trip() {
    let srv = start();
    // Raise a topic, confirm it is learned, then remove it.
    let adj = req(
        &srv.base,
        "POST",
        "/api/topic/adjust",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science","delta":1}"#),
    )
    .unwrap();
    assert_eq!(adj.status, 200, "{}", adj.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&prefs.body).unwrap();
    assert_eq!(
        pref_weight(&d, "science"),
        Some(1),
        "the science preference is learned: {}",
        prefs.body
    );

    let rm = req(
        &srv.base,
        "POST",
        "/api/preference/remove",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science"}"#),
    )
    .unwrap();
    assert_eq!(rm.status, 200, "{}", rm.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&prefs.body).unwrap();
    assert_eq!(
        pref_weight(&d, "science"),
        None,
        "the science preference is removed: {}",
        prefs.body
    );

    // A missing topic is a 400; removing an unknown topic is an idempotent 200.
    let missing = req(
        &srv.base,
        "POST",
        "/api/preference/remove",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(missing.status, 400, "a missing topic must be rejected");
    let unknown = req(
        &srv.base,
        "POST",
        "/api/preference/remove",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"never-learned"}"#),
    )
    .unwrap();
    assert_eq!(
        unknown.status, 200,
        "removing an unknown topic is idempotent"
    );

    // A cross-site removal is rejected.
    let bad = req(
        &srv.base,
        "POST",
        "/api/preference/remove",
        &[("Origin", "http://evil.example")],
        Some(r#"{"topic":"science"}"#),
    )
    .unwrap();
    assert_eq!(
        bad.status, 403,
        "cross-site preference removal must be rejected"
    );
}

#[test]
fn http_prefer_and_diary_undo_round_trip() {
    let srv = start();
    // /api/prefer sets a weight and journals the change in the diary.
    let set = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science","weight":2}"#),
    )
    .unwrap();
    assert_eq!(set.status, 200, "{}", set.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&prefs.body).unwrap();
    assert_eq!(pref_weight(&d, "science"), Some(2), "{}", prefs.body);

    // Change it again: the newest diary row must remember prev=2.
    let set2 = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science","weight":5}"#),
    )
    .unwrap();
    assert_eq!(set2.status, 200, "{}", set2.body);

    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    // The serve process writes on each POST; wait out any lock instead of
    // failing the test with SQLITE_BUSY.
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let id: i64 = conn
        .query_row(
            "SELECT id FROM diary WHERE kind='preference' AND topic='science' \
             AND undone=0 ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();

    // Undo restores the previous weight (2), not the newest (5).
    let undo = req(
        &srv.base,
        "POST",
        "/api/diary/undo",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(undo.status, 200, "{}", undo.body);
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&prefs.body).unwrap();
    assert_eq!(
        pref_weight(&d, "science"),
        Some(2),
        "undo restores the previous weight: {}",
        prefs.body
    );
}

#[test]
fn http_diary_undo_rejects_bad_ids_and_kinds() {
    let srv = start();
    // One journal row to undo, so the double-undo check has a target.
    req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science","weight":2}"#),
    )
    .unwrap();
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let id: i64 = conn
        .query_row(
            "SELECT id FROM diary WHERE kind='preference' ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();

    let undo = req(
        &srv.base,
        "POST",
        "/api/diary/undo",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(undo.status, 200, "{}", undo.body);

    // Undoing the same row again is a 404.
    let again = req(
        &srv.base,
        "POST",
        "/api/diary/undo",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(again.status, 404, "an undone row cannot be undone twice");
    // An unknown id is a 404.
    let unknown = req(
        &srv.base,
        "POST",
        "/api/diary/undo",
        &[("Origin", &srv.base)],
        Some(r#"{"id":999999}"#),
    )
    .unwrap();
    assert_eq!(unknown.status, 404, "an unknown diary id is a 404");
    // A missing id is a 404 too.
    let missing = req(
        &srv.base,
        "POST",
        "/api/diary/undo",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(missing.status, 404, "a missing id is a 404");

    // Diary rows that are not preferences (e.g. feedback kind) never undo.
    conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) \
         VALUES(9001,'feedback','','','', 'noise', 1)",
        [],
    )
    .unwrap();
    let noise: i64 = conn
        .query_row("SELECT MAX(id) FROM diary WHERE kind='feedback'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let wrong_kind = req(
        &srv.base,
        "POST",
        "/api/diary/undo",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"id":{noise}}}"#)),
    )
    .unwrap();
    assert_eq!(
        wrong_kind.status, 404,
        "only preference diary rows are undoable"
    );

    // /api/prefer without topic+weight is a 400.
    let no_fields = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(no_fields.status, 400, "topic and weight are required");

    // A cross-site mutation is rejected.
    let bad = req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", "http://evil.example")],
        Some(r#"{"topic":"science","weight":1}"#),
    )
    .unwrap();
    assert_eq!(bad.status, 403, "cross-site preference must be rejected");
}

#[test]
fn http_learning_reset_keeps_explicit_preferences() {
    let srv = start();
    // An explicit preference plus learned noise: feedback rows and a
    // feedback-kind diary entry.
    req(
        &srv.base,
        "POST",
        "/api/prefer",
        &[("Origin", &srv.base)],
        Some(r#"{"topic":"science","weight":2}"#),
    )
    .unwrap();
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    conn.execute(
        "INSERT INTO feedback(story_id,kind,created) VALUES(0,'more',1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) \
         VALUES(9001,'feedback','','','', 'noise', 1)",
        [],
    )
    .unwrap();

    let reset = req(
        &srv.base,
        "POST",
        "/api/learning/reset",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(reset.status, 200, "{}", reset.body);
    let fb_left: i64 = conn
        .query_row("SELECT COUNT(*) FROM feedback", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fb_left, 0, "feedback is cleared by learning reset");
    let noise_left: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM diary WHERE kind!='preference'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(noise_left, 0, "non-preference diary is cleared");
    // Explicit preferences and their diary survive.
    let prefs = req(&srv.base, "GET", "/api/preferences", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&prefs.body).unwrap();
    assert_eq!(
        pref_weight(&d, "science"),
        Some(2),
        "explicit preferences survive learning reset: {}",
        prefs.body
    );
    let diary_left: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM diary WHERE kind='preference'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(diary_left, 1, "preference diary survives learning reset");
}

#[test]
fn http_saved_and_trends_api() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    let trends = req(&srv.base, "GET", "/api/trends", &[], None).unwrap();
    assert_eq!(trends.status, 200);
    assert!(
        trends.body.contains("\"trends\""),
        "trends endpoint returns its key"
    );
    // Before saving, the id is absent from /api/saved.
    let before = req(&srv.base, "GET", "/api/saved", &[], None).unwrap();
    assert_eq!(before.status, 200);
    assert!(
        !before.body.contains(&format!("\"ids\":[{id}]")),
        "saved list starts empty for this id"
    );
    let save = req(
        &srv.base,
        "POST",
        "/api/save",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"story_id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(save.status, 200);
    let after = req(&srv.base, "GET", "/api/saved", &[], None).unwrap();
    assert_eq!(after.status, 200);
    assert!(
        after.body.contains(&id.to_string()),
        "saved list contains the id after saving: {}",
        after.body
    );
    let saved_page = req(&srv.base, "GET", "/saved", &[], None).unwrap();
    assert!(
        saved_page.body.contains("id=\"saved-count\">1<"),
        "saved page exposes a live count for client-side removal"
    );
}

#[test]
fn http_feed_whole_card_opens_and_assets_cached() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(feed.status, 200);
    // The "Newer stories" button is gone; a plain reload refreshes the head.
    assert!(
        !feed.body.contains("Newer stories"),
        "no Newer stories button on the feed"
    );
    // Every card is a whole-card tap target that opens the read sheet.
    let first_article = feed
        .body
        .split_once("<article ")
        .expect("feed has an article")
        .1
        .split_once('>')
        .expect("article tag closes")
        .0;
    assert!(
        first_article.contains("data-action=\"open-sheet\""),
        "article tag is a tap target: <article {first_article}>"
    );
    // Favicon is inlined (no extra request, no 404).
    assert!(
        feed.body
            .contains("<link rel=\"icon\" href=\"data:image/svg+xml,"),
        "favicon inlined as a data URI"
    );
    // Static assets are immutably cached; the boot script is now
    // content-versioned (?v=) so it is immutable too (T58/F26).
    let css = req(&srv.base, "GET", "/assets/ui.css", &[], None).unwrap();
    assert!(
        css.headers
            .contains("cache-control: public, max-age=31536000, immutable"),
        "css is immutably cached: {}",
        css.headers
    );
    let boot = req(&srv.base, "GET", "/assets/boot.js", &[], None).unwrap();
    assert!(
        boot.headers
            .contains("cache-control: public, max-age=31536000, immutable"),
        "boot.js is content-versioned and immutably cached: {}",
        boot.headers
    );
}

#[test]
fn http_ask_answers_from_stored_evidence_and_abstains_when_unsupported() {
    let srv = start();
    // A question whose terms appear in the fixture corpus gets an extractive
    // answer grounded in stored text, with citations validated at offsets.
    let ok = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(r#"{"question":"What did researchers learn about archived lunar material?"}"#),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(
        ok.body.contains("From the stored evidence"),
        "answer is grounded in stored text: {}",
        ok.body
    );
    assert!(
        ok.body.contains("\"strategy\":\"extractive\""),
        "no model configured, so the extractive strategy is reported: {}",
        ok.body
    );
    assert!(
        ok.body.contains("\"checked\":true"),
        "citations are validated at their exact offsets: {}",
        ok.body
    );
    // A question with only weak matches must abstain, not guess (E02).
    let abstain = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(r#"{"question":"zzqqxx nonword about nothing stored"}"#),
    )
    .unwrap();
    assert_eq!(abstain.status, 200, "{}", abstain.body);
    assert!(
        abstain.body.contains("could not find"),
        "unsupported question abstains: {}",
        abstain.body
    );
    assert!(
        abstain.body.contains("\"citations\":[]"),
        "abstaining carries no citations: {}",
        abstain.body
    );
}

#[test]
fn http_ask_refuses_overlong_questions() {
    let srv = start();
    // MAX_QUESTION_CHARS (2000, main.rs) bounds the extractive term scan:
    // the 1 MB body cap allows ~140k words and such a question burns ~6 s
    // of CPU per request (measured 2026-12-31). Overlong questions are
    // refused; the boundary itself is accepted. Input validation, not a
    // ranking threshold.
    let over = serde_json::to_string(&serde_json::json!({"question": "a".repeat(2001)})).unwrap();
    let bad = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(&over),
    )
    .unwrap();
    assert_eq!(bad.status, 400, "overlong question refused: {}", bad.body);
    assert!(bad.body.contains("too long"), "{}", bad.body);

    let at_cap = serde_json::to_string(&serde_json::json!({"question": "a".repeat(2000)})).unwrap();
    let ok = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(&at_cap),
    )
    .unwrap();
    assert_eq!(
        ok.status, 200,
        "a 2000-char question is accepted: {}",
        ok.body
    );

    // The cap counts characters, not bytes. Rainbow serves cross-language
    // content, so a legitimate 2000-character question built from multibyte
    // characters (here 3-byte CJK, 6000 bytes total) must be accepted; a
    // byte-based count (q.len()) would wrongly refuse it. This pins the
    // q.chars().count() semantics, not just the ASCII boundary.
    let over_mb =
        serde_json::to_string(&serde_json::json!({"question": "\u{6f22}".repeat(2001)})).unwrap();
    let bad_mb = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(&over_mb),
    )
    .unwrap();
    assert_eq!(
        bad_mb.status, 400,
        "2001 three-byte characters refused: {}",
        bad_mb.body
    );

    let at_cap_mb =
        serde_json::to_string(&serde_json::json!({"question": "\u{6f22}".repeat(2000)})).unwrap();
    let ok_mb = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(&at_cap_mb),
    )
    .unwrap();
    assert_eq!(
        ok_mb.status, 200,
        "a 2000-character multibyte (6000-byte) question is accepted: {}",
        ok_mb.body
    );
}

#[test]
fn http_research_job_runs_and_unknown_story_404s() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    // Unknown stories are rejected before any job is queued.
    let missing = req(
        &srv.base,
        "POST",
        "/api/research",
        &[("Origin", &srv.base)],
        Some(r#"{"story_id":999999}"#),
    )
    .unwrap();
    assert_eq!(
        missing.status, 404,
        "unknown story must 404: {}",
        missing.body
    );
    let queued = req(
        &srv.base,
        "POST",
        "/api/research",
        &[("Origin", &srv.base)],
        Some(&format!(r#"{{"story_id":{id}}}"#)),
    )
    .unwrap();
    assert_eq!(queued.status, 200, "{}", queued.body);
    assert!(
        queued.body.contains("\"queued\":true"),
        "job is queued: {}",
        queued.body
    );
    // The job worker drains queued jobs on its own; poll for the result.
    let deadline = Instant::now() + Duration::from_secs(15);
    let result;
    loop {
        let got = req(&srv.base, "GET", &format!("/api/research/{id}"), &[], None).unwrap();
        assert_eq!(got.status, 200);
        if got.body.contains("\"answer\"") {
            result = got.body;
            break;
        }
        assert!(
            Instant::now() < deadline,
            "research job never completed, last body: {}",
            got.body
        );
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(
        result.contains("Evidence for revision"),
        "extractive evidence answer: {result}"
    );
    assert!(
        result.contains(&format!("\"story_id\":{id}")),
        "citation names the researched story: {result}"
    );
    // A story that was never queued reports "none".
    let none = req(&srv.base, "GET", "/api/research/888888", &[], None).unwrap();
    assert!(
        none.body.contains("\"status\":\"none\""),
        "never-queued story reports none: {}",
        none.body
    );
}

#[test]
fn http_anchor_resume_redirects_to_its_sealed_page() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    // Resuming at a story from the sealed head redirects to that page.
    let resume = req(&srv.base, "GET", &format!("/feed?anchor={id}"), &[], None).unwrap();
    assert_eq!(resume.status, 302, "anchor resume is a redirect");
    assert!(
        resume.headers.contains("location: /feed?page=1"),
        "redirects to the sealed page: {}",
        resume.headers
    );
    let page = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains(&format!("href=\"/story/{id}\"")),
        "the resumed page still holds the anchored story"
    );
    // An anchor that matches nothing falls through to the normal feed.
    let unknown = req(&srv.base, "GET", "/feed?anchor=999999", &[], None).unwrap();
    assert_eq!(unknown.status, 200, "unknown anchor serves the feed");
    assert!(
        !unknown.headers.contains("location:"),
        "no redirect for an unknown anchor: {}",
        unknown.headers
    );
}

#[test]
fn http_thin_fixtures_get_no_gist_panel() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    // Queue a summary job for a fixture story and drain it through the CLI
    // worker (the served worker may claim it first; either way the outcome
    // is the same: fixture bodies are thin on purpose, so no gist).
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["enqueue", "summary", &id.to_string()])
        .env("RAINBOW_HOME", &srv.home)
        .output()
        .unwrap();
    assert!(out.status.success(), "enqueue accepted");
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["worker", "run", "e2e", "5"])
        .env("RAINBOW_HOME", &srv.home)
        .output()
        .unwrap();
    assert!(out.status.success(), "worker ran");
    // Thin sources get no gist: the page renders honestly without it.
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        !page.body.contains("The gist"),
        "thin source gets no gist panel"
    );
    let api = req(&srv.base, "GET", &format!("/api/story/{id}"), &[], None).unwrap();
    assert!(
        api.body.contains("\"gist\":null"),
        "API reports no gist: {}",
        api.body
    );
    let d: serde_json::Value = serde_json::from_str(&api.body).unwrap();
    assert_eq!(
        d["gist_html"].as_str(),
        Some(""),
        "thin source renders no gist panel in the sheet"
    );
}

#[test]
fn http_story_kicker_has_no_source_and_feedback_note_is_plain() {
    // J3 audit 2026-12-30: the source was shown twice (kicker and byline);
    // the kicker now keeps Feed · topic and the byline keeps the source.
    // The topic-weight note explained nothing ("Topic X: Weight up /
    // Weight down"); it now says what the buttons do in plain words.
    let srv = start();
    let page = req(&srv.base, "GET", "/story/1", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body
            .contains("<p class=\"kicker\"><a href=\"/feed\">← Feed</a><span class=\"sep\">·</span><a href=\"/feed?topic="),
        "kicker is Feed · topic with no source span"
    );
    assert!(
        page.body.contains("Show more or less of <strong>"),
        "feedback note explains the buttons"
    );
    assert!(
        !page.body.contains("Weight up") && !page.body.contains("Weight down"),
        "cryptic weight wording is gone"
    );
    // The byline still carries the source exactly where it belongs.
    assert!(
        page.body
            .contains("<div class=\"byline\"><span class=\"src\">"),
        "byline keeps the source"
    );
}

#[test]
fn http_corrected_story_requeues_and_rerenders_fresh_gist() {
    // G3 end to end: after a publisher correction the old pinned gist must
    // never render, the enqueue path must pick the story up again, and the
    // worker must produce a fresh gist pinned to the new revision.
    let srv = start();
    let old_gist = "Old gist about the first budget.";
    let id = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/g3-e2e','Marfa facility budget','The original body runs well past the thin floor so the summary path has real grounded text to work with, and the Marfa facility budget stayed flat through the quarter.','TestWire','world','en',1,40,1,1,0,1)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,citations,created)
             VALUES(?1,1,?2,'extractive','[]',1)",
            rusqlite::params![id, old_gist],
        )
        .unwrap();
        id
    };
    // Sanity: the current-revision gist renders before the correction.
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert!(
        page.body.contains(old_gist),
        "the pinned gist renders before the correction"
    );
    // Publisher correction: new body, revision bump, snapshot preserved.
    {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "UPDATE stories SET body='The corrected body runs well past the thin floor so the summary path has real grounded text to work with, and the Marfa facility budget was revised upward after the quarterly audit closed.', revision=2, corrected=1 WHERE id=?1",
            rusqlite::params![id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at)
             VALUES(?1,1,'https://example.com/g3-e2e','Marfa facility budget','','The original body, superseded.','TestWire',1)",
            rusqlite::params![id],
        )
        .unwrap();
    }
    // The stale gist must not render for the new revision.
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        !page.body.contains(old_gist),
        "the stale gist never renders after the correction"
    );
    // Enqueue through the CLI and drain with the worker: the fresh gist is
    // generated from the corrected text (extractive fallback, no provider).
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["enqueue", "summary", &id.to_string()])
        .env("RAINBOW_HOME", &srv.home)
        .output()
        .unwrap();
    assert!(out.status.success(), "enqueue accepted");
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["worker", "run", "g3", "5"])
        .env("RAINBOW_HOME", &srv.home)
        .output()
        .unwrap();
    assert!(out.status.success(), "worker ran");
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert!(
        page.body.contains("The gist"),
        "a fresh gist panel renders after the worker"
    );
    assert!(
        !page.body.contains(old_gist),
        "the old gist is replaced, not kept beside it"
    );
    let gist_body = page
        .body
        .split_once("<p class=\"gist-body\">")
        .and_then(|(_, rest)| rest.split_once("</p>"))
        .map_or_default(|(body, _)| body.to_string());
    assert!(
        gist_body.contains("Marfa facility budget"),
        "the fresh gist is grounded in the corrected text: {gist_body}"
    );
}

#[test]
fn http_single_source_comparison_says_so_and_unrelated_gets_no_panel() {
    let srv = start();
    // Fixture story 1 has a related version (story 2) but it is a wire
    // copy with independence not recorded: the panel says so and stops.
    let page = req(&srv.base, "GET", "/story/1", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains("How coverage differs"),
        "single-source panel present"
    );
    assert!(
        page.body.contains("one origin"),
        "says so, no manufactured balance"
    );
    // Fixture story 3 has no related versions: no comparison panel at all.
    let page3 = req(&srv.base, "GET", "/story/3", &[], None).unwrap();
    assert_eq!(page3.status, 200);
    assert!(
        !page3.body.contains("How coverage differs"),
        "no panel without related versions"
    );
    // The API carries the comparison field (null until one is generated).
    let api = req(&srv.base, "GET", "/api/story/1", &[], None).unwrap();
    assert!(
        api.body.contains("\"comparison\":null"),
        "API reports no stored comparison: {}",
        api.body
    );
}

#[test]
fn http_comparison_panel_renders_with_linked_citations() {
    let srv = start();
    // Seed a two-source cluster, both bodies rich enough to be compared.
    let id = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute_batch(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://alpha.example/bridge','Bridge opens after long crossing debate','Alpha Daily','The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region. The debate covered cost and safety for many months before the final decision was made.','world',1,10,1); INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://beta.example/bridge','Bridge opens after long crossing debate','Beta Times','The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the whole region. Critics noted that the cost grew during the long debate period.','world',1,9,1);",
        )
        .unwrap();
        let id: i64 = conn
            .query_row(
                "SELECT MIN(id) FROM stories WHERE url='https://alpha.example/bridge'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        id
    };
    // The real worker generates the extractive comparison (no provider here).
    let _ = run(&srv.home, &["enqueue", "comparison", &id.to_string()]);
    let _ = run(&srv.home, &["worker", "run", "e2e", "3"]);
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(page.body.contains("How coverage differs"), "panel present");
    assert!(
        page.body.contains("Alpha Daily:") && page.body.contains("Beta Times:"),
        "one grounded line per source"
    );
    assert!(
        page.body.contains("<blockquote><a href=\"/story/"),
        "citations link to the cluster members' story pages"
    );
    let api = req(&srv.base, "GET", &format!("/api/story/{id}"), &[], None).unwrap();
    assert!(
        api.body.contains("\"model\":\"extractive\""),
        "API reports the extractive model: {}",
        api.body
    );
    // The story sheet uses the same comparison panel as the full page, so
    // multi-source framing is not hidden behind the "Full page" link.
    let d: serde_json::Value = serde_json::from_str(&api.body).unwrap();
    let sheet_panel = d["comparison_html"].as_str().unwrap_or("");
    assert!(
        sheet_panel.contains("How coverage differs")
            && sheet_panel.contains("<blockquote><a href=\"/story/"),
        "API carries the rendered comparison panel: {sheet_panel}"
    );
}

#[test]
fn http_article_job_fetch_is_guarded_and_records_failure() {
    let srv = start();
    // A thin visible story whose URL points at loopback: the SSRF guard
    // refuses it, so the backlog-drain fetch attempt fails without any
    // network access. This exercises the real job worker's article path.
    let id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES('http://127.0.0.1/guarded','Guarded fetch target','TestWire','far too short to be an article','world',1,30)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let _ = run(&srv.home, &["enqueue", "article", &id.to_string()]);
    let _ = run(&srv.home, &["worker", "run", "e2e", "5"]);
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    // The guarded attempt recorded a failure row (empty body, reason set).
    let (body, err): (String, String) = conn
        .query_row(
            "SELECT body, error FROM article_texts WHERE story_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|_| (String::new(), String::new()));
    assert_eq!(body, "", "a guarded refusal stores no body");
    assert!(!err.is_empty(), "the failure reason is recorded: {err}");
    // The attempt ran, so the job commits (the failure row also excludes the
    // story from future drains).
    let status: String = conn
        .query_row("SELECT status FROM jobs WHERE kind='article'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(status, "done", "the guarded attempt committed the job");
}

#[test]
fn http_story_view_enqueues_ondemand_gist_when_text_exists() {
    let srv = start();
    // Owner 2027-01-01: the head backlog only reaches visible stories, so
    // an invisible (sig=0) story with thick text stayed gist-less forever.
    // Viewing its page must enqueue a summary job. The worker may pick it
    // up within seconds, so the assertion is on job existence, not status.
    let id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES('https://example.com/ondemand-gist','On-demand gist target','TestWire','This story carries plenty of stored text, comfortably past the thin threshold, so a grounded gist is worth queueing when the page is viewed for the first time and the head backlog will never reach it because the story is invisible to the feed.','world',1,0)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND payload=?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "viewing the page enqueued one summary job");
    // A thin story is never enqueued: no text to ground a gist on.
    let thin: i64 = {
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES('https://example.com/ondemand-thin','Thin on-demand target','TestWire','too short','world',1,0)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let page = req(&srv.base, "GET", &format!("/story/{thin}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    let n2: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND payload=?1",
            [thin.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n2, 0, "thin stories are never enqueued");
}

#[test]
fn http_stats_endpoint_and_pwa_assets_serve() {
    let srv = start();
    // PWA: manifest, icons and the head hooks ship with every page.
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(feed.status, 200);
    assert!(
        feed.body.contains("/assets/manifest.webmanifest"),
        "manifest linked from the head"
    );
    assert!(
        feed.body.contains("apple-touch-icon"),
        "apple touch icon linked"
    );
    let m = req(&srv.base, "GET", "/assets/manifest.webmanifest", &[], None).unwrap();
    assert_eq!(m.status, 200);
    assert!(m.body.contains("\"display\": \"standalone\"") || m.body.contains("\"standalone\""));
    for icon in ["icon-192.png", "icon-512.png", "apple-touch-icon.png"] {
        let r = req(&srv.base, "GET", &format!("/assets/{icon}"), &[], None).unwrap();
        assert_eq!(r.status, 200, "{icon} serves");
        assert!(r.body.len() > 100, "{icon} has bytes");
    }
    // /stats: aggregate operational JSON. Hit a few routes first so the
    // snapshot has something to report.
    let _ = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    let _ = req(&srv.base, "GET", "/topics", &[], None).unwrap();
    let s = req(&srv.base, "GET", "/stats", &[], None).unwrap();
    assert_eq!(s.status, 200);
    let v: serde_json::Value = serde_json::from_str(&s.body).expect("stats JSON");
    assert!(v["uptime_secs"].as_u64().is_some());
    assert!(v["features"].is_object());
    assert_eq!(v["features"]["gravity"], false, "test config has no flags");
    assert!(v["routes"].as_array().is_some_and(|a| !a.is_empty()));
    let feed_route = v["routes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["route"] == "/feed");
    assert!(feed_route.is_some(), "feed route recorded");
    assert!(feed_route.unwrap()["requests"].as_u64().unwrap() >= 1);
    // No story ids leak: every route label is `{id}`-collapsed or static.
    for r in v["routes"].as_array().unwrap() {
        let route = r["route"].as_str().unwrap();
        assert!(!route.contains("/story/1"), "no raw story ids: {route}");
    }
}

#[test]
fn http_model_judged_duplicate_merges_in_feed_and_lists_related() {
    // S05: a cached model "same" verdict merges the near-duplicate out of
    // the feed and lists it as another version on the story page. The pair
    // sits below the token rule (3 shared tokens, ratio < 0.6), so only the
    // judgment can merge it.
    let srv = start();
    let (id_a, id_b) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute_batch(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://alpha.example/crane','Harbor crane collapse halts shipping lane','Alpha Daily','A crane collapsed at the harbor and halted the shipping lane. Officials closed the berth while engineers assess the damage and the delay to freight traffic.','world',1,10,1); INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://beta.example/crane','Crane collapse at harbor delays ferry service','Beta Post','A crane fell at the harbor and ferry service was delayed. The operator rerouted boats while crews inspect the damaged berth and estimate how long the repairs will take.','world',1,9,1); INSERT INTO cluster_judgments(key,verdict,model,created) VALUES('https://alpha.example/crane|https://beta.example/crane',1,'test-model',1);",
        )
        .unwrap();
        let id_a: i64 = conn
            .query_row(
                "SELECT id FROM stories WHERE url='https://alpha.example/crane'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let id_b: i64 = conn
            .query_row(
                "SELECT id FROM stories WHERE url='https://beta.example/crane'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        (id_a, id_b)
    };
    // First feed delivery seals page 1 with dedupe already applied.
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(feed.status, 200);
    assert!(
        feed.body.contains("Harbor crane collapse"),
        "kept version shows"
    );
    assert!(
        !feed.body.contains("Crane collapse at harbor"),
        "judged duplicate is merged out of the feed"
    );
    // The story page lists the merged version as another source.
    let page = req(&srv.base, "GET", &format!("/story/{id_a}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains("Beta Post"),
        "related panel lists the judged version"
    );
    assert!(
        page.body.contains(&format!("/story/{id_b}")),
        "related panel links to it"
    );
}

#[test]
fn x01_https_local_test_through_a_trusted_local_proxy() {
    // Architecture §7: authenticated LAN use requires HTTPS through a
    // configured trusted local proxy or direct TLS, and the release check
    // uses disposable local test infrastructure. Here: a self-signed cert
    // from the openssl CLI and a socat OPENSSL-LISTEN proxy in front of the
    // server. No host networking changes. Skips cleanly when a tool is absent.
    let tool = |name: &str| -> Option<PathBuf> {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|d| d.join(name))
                .find(|p| p.is_file())
        })
    };
    let (Some(openssl), Some(socat)) = (tool("openssl"), tool("socat")) else {
        eprintln!("skip: openssl/socat not on PATH");
        return;
    };
    let srv = start();
    let cert = srv.home.join("test-cert.pem");
    let key = srv.home.join("test-key.pem");
    let cert_gen = Command::new(&openssl)
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-keyout",
            key.to_str().unwrap(),
            "-out",
            cert.to_str().unwrap(),
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost,IP:127.0.0.1",
            "-addext",
            "basicConstraints=critical,CA:true",
        ])
        .output()
        .expect("openssl req");
    assert!(cert_gen.status.success(), "cert generation failed");
    let port = free_port();
    let target_port = srv.base.rsplit(':').next().unwrap().to_string();
    let _proxy = ChildGuard(
        Command::new(&socat)
            .args([
                &format!(
                    "OPENSSL-LISTEN:{port},cert={},key={},verify=0,fork,reuseaddr",
                    cert.to_str().unwrap(),
                    key.to_str().unwrap()
                ),
                &format!("TCP:127.0.0.1:{target_port}"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn socat"),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        assert!(Instant::now() < deadline, "proxy did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let curl = Command::new("curl")
        .args([
            "-sS",
            "--cacert",
            cert.to_str().unwrap(),
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            &format!("https://localhost:{port}/feed"),
        ])
        .output()
        .expect("curl");
    let code = String::from_utf8_lossy(&curl.stdout).into_owned();
    assert_eq!(
        code.trim(),
        "200",
        "HTTPS through the trusted proxy serves the feed: {code} {}",
        String::from_utf8_lossy(&curl.stderr)
    );
    // `_proxy` (the ChildGuard) drops here — or during a panic unwind — and
    // kills the socat listener, so a failed assertion cannot leak it.
}

#[test]
fn x02_local_media_fixtures_import_reencode_and_serve() {
    // The media pipeline gate: licensed local fixtures import, re-encode to
    // fixed dimensions, and serve from our own copy (no hotlinking) with
    // accessible controls and credit, and no autoplay. Skips when ffmpeg is
    // absent.
    let has_ffmpeg = std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("ffmpeg"))
            .any(|p| p.is_file())
    });
    if !has_ffmpeg {
        eprintln!("skip: ffmpeg not on PATH");
        return;
    }
    let srv = start();
    let fixture = |name: &str| -> String {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/media")
            .join(name)
            .to_str()
            .unwrap()
            .to_string()
    };
    // Seed one story for the media to attach to.
    let id = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://fixture.example/media','Fixture story with media','Fixture Wire','A fixture story long enough for the pipeline to attach its own project-owned media and prove the re-encode and serve path.','world',1,5,1)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        id
    };
    let still_out = run(
        &srv.home,
        &[
            "media",
            "import",
            &id.to_string(),
            &fixture("still.png"),
            "Fixture still, project-owned",
            "Project-owned lunar sample fixture",
        ],
    );
    assert!(
        still_out.contains("800x450"),
        "still re-encoded to 800x450: {still_out}"
    );
    let clip_out = run(
        &srv.home,
        &[
            "media",
            "import",
            &id.to_string(),
            &fixture("clip.mp4"),
            "Fixture clip, project-owned",
        ],
    );
    assert!(
        clip_out.contains("960x540"),
        "clip re-encoded to 960x540: {clip_out}"
    );
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains(
            "<img src=\"/media/1\" width=\"800\" height=\"450\" alt=\"Project-owned lunar sample fixture\""
        ),
        "still figure with fixed dimensions and supplied alt: {}",
        page.body
    );
    assert!(
        page.body
            .contains("<video controls preload=\"metadata\" width=\"960\" height=\"540\""),
        "video figure with accessible controls, no autoplay: {}",
        page.body
    );
    assert!(!page.body.contains("autoplay"), "never autoplays");
    assert!(page.body.contains("project-owned"), "credit shown");
    let media = req(&srv.base, "GET", "/media/2", &[], None).unwrap();
    assert_eq!(media.status, 200, "clip serves from our own copy");
    assert!(
        media
            .headers
            .to_lowercase()
            .contains("content-type: video/mp4"),
        "content type: {}",
        media.headers
    );
    // HEAD on media keeps the status, content type and length but carries
    // no body (the stream skip is per-connection, not per-route).
    let head = req(&srv.base, "HEAD", "/media/2", &[], None).unwrap();
    assert_eq!(head.status, 200, "HEAD media: {}", head.body);
    assert!(head.body.is_empty(), "HEAD media carries no body");
    assert!(
        head.headers.to_lowercase().contains("content-length:"),
        "HEAD media keeps Content-Length: {}",
        head.headers
    );
    // G39: byte ranges, exact bytes.
    assert_media_ranges(&srv.base, "/media/2");
}

/// G39: a single byte range comes back as 206 with exactly those bytes;
/// unsatisfiable gets 416 with no body; malformed is ignored (whole file).
/// Bodies stay exact bytes (binary media).
fn assert_media_ranges(base: &str, path: &str) {
    let (_, _, full) = raw_range_req(base, path, "bytes=0-");
    let total = full.len();
    assert!(total > 200, "fixture clip has content: {total}");
    let (st, hd, body) = raw_range_req(base, path, "bytes=0-99");
    assert_eq!(st, 206, "range served");
    assert!(
        hd.contains(&format!("content-range: bytes 0-99/{total}")),
        "{hd}"
    );
    assert_eq!(body, &full[..100], "first 100 bytes exact");
    let (st, _, body) = raw_range_req(base, path, "bytes=-50");
    assert_eq!(st, 206);
    assert_eq!(body, &full[total - 50..], "last 50 bytes exact");
    let (st, _, body) = raw_range_req(base, path, &format!("bytes={}-", total - 10));
    assert_eq!(st, 206);
    assert_eq!(body, &full[total - 10..], "open-ended tail exact");
    let (st, hd, body) = raw_range_req(base, path, &format!("bytes={}-", total + 100));
    assert_eq!(st, 416, "unsatisfiable refused");
    assert!(
        hd.contains(&format!("content-range: bytes */{total}")),
        "{hd}"
    );
    assert!(body.is_empty(), "416 carries no body");
    let (st, _, body) = raw_range_req(base, path, "bytes=abc");
    assert_eq!(st, 200, "malformed range ignored");
    assert_eq!(body.len(), total, "whole file served");
}

#[test]
fn topics_index_and_topic_feed_browse() {
    let srv = start();
    // Pick a topic that actually exists in the fixture corpus.
    let (topic, title) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.query_row(
            "SELECT topic, title FROM stories ORDER BY topic, id LIMIT 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .unwrap()
    };
    let topics = req(&srv.base, "GET", "/topics", &[], None).unwrap();
    assert_eq!(topics.status, 200);
    assert!(
        topics
            .body
            .contains(&format!("href=\"/feed?topic={topic}\"")),
        "topic links present"
    );
    assert!(topics.body.contains("Topics"));
    let feed = req(&srv.base, "GET", &format!("/feed?topic={topic}"), &[], None).unwrap();
    assert_eq!(feed.status, 200);
    assert!(feed.body.contains(&title), "the topic's stories list");
    assert!(
        feed.body.contains("href=\"/topics\""),
        "nav carries Topics on every page"
    );
    let none = req(&srv.base, "GET", "/feed?topic=not-a-topic", &[], None).unwrap();
    assert_eq!(none.status, 200);
    assert!(none.body.contains("No stories tagged not-a-topic"));
}

/// Paginating a topic-filtered feed must stay in that topic. The pager
/// links used to be bare `/feed?page={n}`, so page 2 of a topic dropped
/// the filter and showed the full feed.
#[test]
fn http_topic_feed_pagination_keeps_the_topic() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    for i in 0..25 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent)
             VALUES(?1,?2,'a summary','Topic pagination probe body text.','Probe Wire','paginatopic','en',0,10,1)",
            rusqlite::params![
                format!("https://8.8.8.8/topicpg/{i}"),
                format!("Topic pagination probe {i:03}")
            ],
        )
        .unwrap();
    }
    drop(conn);

    // 25 substantive stories in one topic -> 2 pages; page 1's Next link
    // must carry the topic, not jump to the unfiltered feed. (sig>0 so
    // feed_order_with's filler drop keeps them.)
    let p1 = req(&srv.base, "GET", "/feed?topic=paginatopic", &[], None).unwrap();
    assert_eq!(p1.status, 200);
    assert!(
        p1.body.contains("href=\"/feed?topic=paginatopic&page=2\""),
        "the Next link keeps the topic"
    );
    // Page 2 is still the topic feed: its Previous link also carries the
    // topic (the unfiltered feed's pager has no topic parameter at all).
    let p2 = req(
        &srv.base,
        "GET",
        "/feed?topic=paginatopic&page=2",
        &[],
        None,
    )
    .unwrap();
    assert_eq!(p2.status, 200);
    assert!(
        p2.body.contains("href=\"/feed?topic=paginatopic&page=1\""),
        "the Previous link keeps the topic"
    );
}

/// A page value that parses as usize but whose offset math overflows must
/// serve an honest empty page, not panic the request thread (debug builds)
/// or wrap into a bogus pager (release builds). 1e18 parses, but
/// (pg-1)*`PAGE_SIZE` exceeds `usize::MAX`.
#[test]
fn http_huge_page_values_serve_empty_pages_without_overflow() {
    let srv = start();
    let huge = "1000000000000000000";
    let feed = req(&srv.base, "GET", &format!("/feed?page={huge}"), &[], None).unwrap();
    assert_eq!(feed.status, 200, "huge page on /feed");
    // The topic feed multiplies twice (slice offset and has_next).
    let topic = req(
        &srv.base,
        "GET",
        &format!("/feed?topic=world&page={huge}"),
        &[],
        None,
    )
    .unwrap();
    assert_eq!(topic.status, 200, "huge page on the topic feed");
    // Search's slice end also adds the page size.
    let search = req(
        &srv.base,
        "GET",
        &format!("/search?q=the&page={huge}"),
        &[],
        None,
    )
    .unwrap();
    assert_eq!(search.status, 200, "huge page on /search");
    // Normal pages still serve on the same instance.
    let ok = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    assert_eq!(ok.status, 200);
}

#[test]
fn cli_backup_restore_roundtrip_keeps_stories() {
    // Data-safety guard for the commands the scheduled backup script and
    // disaster recovery actually use (`rainbow backup` / `rainbow restore`),
    // as opposed to the scratch-to-scratch `rainbow drill` the unit tests
    // cover. Backup the seeded corpus, wipe the live stories, restore, and
    // confirm every story comes back.
    let home = std::env::temp_dir().join(format!(
        "rainbow-bkr-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let db = home.join("rainbow.sqlite3");
    let seeded: i64 = {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    assert!(seeded > 0, "init seeds the fixture corpus");
    // Back up to a file; the command only publishes a verified archive.
    let backup = home.join("e2e-backup.sqlite3");
    let backup_str = backup.to_string_lossy().into_owned();
    let _ = run(&home, &["backup", &backup_str]);
    assert!(backup.exists(), "backup file was published");
    // Wipe the live stories so the restore has something to prove.
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute("DELETE FROM stories", []).unwrap();
        let now: i64 = conn
            .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
            .unwrap();
        assert_eq!(now, 0, "live stories wiped before restore");
    }
    // Restore and confirm the corpus is back.
    let _ = run(&home, &["restore", &backup_str]);
    let restored: i64 = {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(restored, seeded, "restore brings every story back");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn cli_maintain_prune_removes_old_keeps_saved() {
    // End-to-end guard for the retention CLI: `rainbow maintain prune`
    // must drop unsaved stories older than the window, keep saved ones,
    // and leave recent stories alone. The unit tests cover the cascade
    // function; this drives the real command the scheduler and operators
    // use. Three cases: a saved old story (keep), an unsaved old story
    // (drop), and a fresh story (keep).
    let home = std::env::temp_dir().join(format!(
        "rainbow-prune-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let db = home.join("rainbow.sqlite3");
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .expect("clock within i64 range");
    let old = now - 40 * 86_400;
    let (saved_id, dropped_id, recent_id) = {
        let conn = rusqlite::Connection::open(&db).unwrap();
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM stories ORDER BY id LIMIT 2")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert!(ids.len() >= 2, "fixture corpus has stories");
        conn.execute(
            "UPDATE stories SET published=?1 WHERE id=?2",
            rusqlite::params![old, ids[0]],
        )
        .unwrap();
        conn.execute(
            "UPDATE stories SET published=?1 WHERE id=?2",
            rusqlite::params![old, ids[1]],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
            rusqlite::params![ids[0], now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES('https://fresh.example/now','Fresh story','Fresh Wire','a recent story that must survive the prune','world',?1,10)",
            rusqlite::params![now],
        )
        .unwrap();
        let recent_id: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        (ids[0], ids[1], recent_id)
    };
    let _ = run(&home, &["maintain", "prune", "30"]);
    let conn = rusqlite::Connection::open(&db).unwrap();
    let exists = |id: i64| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM stories WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    };
    assert_eq!(exists(saved_id), 1, "the saved old story survived");
    assert_eq!(exists(dropped_id), 0, "the unsaved old story was pruned");
    assert_eq!(exists(recent_id), 1, "the recent story survived");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn cli_sources_opml_export_import_roundtrip() {
    // Portability guard for the owner's most valuable data: the source
    // list. Export from one home, import into a fresh home, and assert
    // every source comes back with the same name, URL and topic.
    // Deterministic and offline (starter-pack install writes definitions
    // only; no fetching happens).
    let base = std::env::temp_dir().join(format!(
        "rainbow-opml-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let home_a = base.join("a");
    let home_b = base.join("b");
    std::fs::create_dir_all(&home_a).unwrap();
    std::fs::create_dir_all(&home_b).unwrap();
    run(&home_a, &["init"]);
    run(&home_a, &["sources", "install"]);
    let opml = run(&home_a, &["sources", "export"]);
    assert!(
        opml.contains("<opml version=\"2.0\">"),
        "export is OPML 2.0"
    );
    let outlined = opml.matches("<outline ").count();
    assert!(outlined > 0, "export carries the sources");
    let path = home_a.join("sources.opml");
    std::fs::write(&path, &opml).unwrap();
    run(&home_b, &["init"]);
    let imported = run(&home_b, &["sources", "import", &path.to_string_lossy()]);
    assert!(
        imported.contains("Imported"),
        "import reports what it added"
    );
    // Both homes must now hold exactly the same source set.
    let list_a = run(&home_a, &["sources", "list"]);
    let list_b = run(&home_b, &["sources", "list"]);
    assert_eq!(
        list_a, list_b,
        "export/import reproduces the source list exactly"
    );
    assert_eq!(
        list_a.lines().count(),
        outlined,
        "one list line per exported outline"
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn cli_fetch_article_refuses_guarded_idempotent_and_unknown() {
    // End-to-end guard for the `rainbow fetch-article` CLI (S04): the
    // guarded refusal path (loopback URL, no network), the idempotent
    // short-circuit when a full article is already stored, and the
    // unknown-story error. All offline and deterministic.
    let home = std::env::temp_dir().join(format!(
        "rainbow-fa-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let db = home.join("rainbow.sqlite3");
    // A story whose URL the SSRF guard refuses: the CLI must fail
    // honestly and record the reason, never store a body.
    let guarded: i64 = {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES('http://127.0.0.1/guarded-cli','Guarded CLI target','TestWire','short body','world',1,30)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["fetch-article", &guarded.to_string()])
        .env("RAINBOW_HOME", &home)
        .output()
        .expect("run rainbow");
    assert!(
        !out.status.success(),
        "a guarded URL must not publish article text"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("fetch failed"),
        "the refusal is reported: {stderr}"
    );
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        let (body, err): (String, String) = conn
            .query_row(
                "SELECT body, COALESCE(error,'') FROM article_texts WHERE story_id=?1",
                [guarded],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_default();
        assert_eq!(body, "", "a guarded refusal stores no body");
        assert!(!err.is_empty(), "the failure reason is recorded");
    }
    // A story that already has a full article: the CLI short-circuits
    // without fetching (idempotent, offline-safe).
    let stored: i64 = {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES('https://example.com/has-article','Stored story','TestWire','short body','world',1,30)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO article_texts(story_id,url,body,fetched) VALUES(?1,?2,?3,?4)",
            rusqlite::params![
                id,
                "https://example.com/has-article",
                "The stored full article text.",
                1
            ],
        )
        .unwrap();
        id
    };
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["fetch-article", &stored.to_string()])
        .env("RAINBOW_HOME", &home)
        .output()
        .expect("run rainbow");
    assert!(out.status.success(), "stored article short-circuits");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("already has a full article"),
        "idempotent message: {stdout}"
    );
    // Unknown story: honest error, non-zero exit.
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["fetch-article", "999999"])
        .env("RAINBOW_HOME", &home)
        .output()
        .expect("run rainbow");
    assert!(!out.status.success(), "unknown story fails");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no story"),
        "unknown story reported: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn http_head_refreshes_on_clean_visit_and_explicit_refresh() {
    // T03 owner flow end to end: a delivered head stays pinned while the
    // refresh window is open, then a plain reload picks up newer stories once
    // the window has passed; an explicit ?refresh=1 forces it immediately and
    // redirects to the clean URL. The recomposed head is sealed again.
    let srv = start();
    let first = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(first.status, 200);
    let before_ids: Vec<i64> = first
        .body
        .match_indices("/story/")
        .filter_map(|(i, _)| {
            first.body[i + 7..]
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|n| n.parse().ok())
        })
        .collect();
    assert!(!before_ids.is_empty(), "seeded head has stories");

    // A newer story arrives: with the default immediate fresh head, an
    // ordinary reload picks it up right away; a second reload is stable.
    let new_id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://example.com/fresh-head','Fresh head story','Fresh summary','A fresh story body long enough to be substantive for the feed.','TestWire','world',9999999999,100,0)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let refreshed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(refreshed.status, 200);
    assert_eq!(
        first_story_id(&refreshed.body),
        new_id,
        "newest significant story leads the reloaded head"
    );
    assert!(
        refreshed
            .body
            .contains(&format!("href=\"/story/{new_id}\"")),
        "new story appears on a clean reload"
    );
    let again = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(again.body, refreshed.body, "the fresh head is stable");

    // Explicit refresh forces a fresh visit and redirects to the clean URL.
    let second_id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://example.com/forced-head','Forced head story','Forced summary','Another fresh story body long enough to be substantive for the feed.','TestWire','world',9999999998,99,0)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let forced = req(&srv.base, "GET", "/feed?refresh=1", &[], None).unwrap();
    assert_eq!(forced.status, 302, "explicit refresh redirects");
    assert!(
        forced.headers.contains("location: /feed"),
        "redirects to the clean feed URL: {}",
        forced.headers
    );
    let forced_feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        forced_feed
            .body
            .contains(&format!("href=\"/story/{second_id}\"")),
        "forced refresh surfaces the newest story immediately"
    );
}

#[test]
fn http_read_memory_rotates_head_and_visit_pages_stay_frozen() {
    let srv = start();
    // Add enough significant stories for two full pages.
    {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        for i in 0..25 {
            conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','body long enough for a feed card','TestWire','world',?3,20,0)",
                rusqlite::params![
                    format!("https://example.com/extra/{i}"),
                    format!("Extra story {i}"),
                    2000 + i
                ],
            )
            .unwrap();
        }
    }
    let ids_of = |body: &str| -> Vec<i64> {
        let mut out = Vec::new();
        for (i, _) in body.match_indices("href=\"/story/") {
            let rest = &body[i + "href=\"/story/".len()..];
            if let Some(n) = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|s| s.parse::<i64>().ok())
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    };
    let first = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(first.status, 200);
    let page1 = ids_of(&first.body);
    assert_eq!(page1.len(), 20);
    let page2 = req(&srv.base, "GET", "/feed?page=2", &[], None).unwrap();
    let page2_ids = ids_of(&page2.body);
    assert_ne!(page2_ids.len(), 0, "second page has stories");
    assert!(page1.iter().all(|id| !page2_ids.contains(id)));

    // Opening a story records read memory but does not mutate the visit.
    let read_id = page1[0];
    let unknown = req(
        &srv.base,
        "POST",
        "/api/read",
        &[("Origin", &srv.base)],
        Some(r#"{"story_id":99999999}"#),
    )
    .unwrap();
    assert_eq!(unknown.status, 404);
    let marked = req(
        &srv.base,
        "POST",
        "/api/read",
        &[("Origin", &srv.base)],
        Some(&format!("{{\"story_id\":{read_id}}}")),
    )
    .unwrap();
    assert_eq!(marked.status, 200, "{}", marked.body);
    // A new story recorded without a fresh page-1 request leaves the frozen
    // page 2 untouched until the visit changes.
    let new_id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://example.com/breaking','Breaking fresh head','s','body long enough for a feed card','TestWire','world',9999999999,100,0)",
            [],
        )
        .unwrap();
        conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    let page2_again = req(&srv.base, "GET", "/feed?page=2", &[], None).unwrap();
    assert_eq!(page2_again.body, page2.body, "later pages stay frozen");

    // A clean reload recomposes: read story out, new story in, pages disjoint.
    let refreshed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(refreshed.status, 200);
    assert!(
        !refreshed
            .body
            .contains(&format!("href=\"/story/{read_id}\"")),
        "read story leaves the fresh head on reload"
    );
    assert!(
        refreshed
            .body
            .contains(&format!("href=\"/story/{new_id}\"")),
        "new story enters the fresh head on reload"
    );
    let new_page1 = ids_of(&refreshed.body);
    let new_page2 = req(&srv.base, "GET", "/feed?page=2", &[], None).unwrap();
    let new_page2_ids = ids_of(&new_page2.body);
    assert!(
        new_page1.iter().all(|id| !new_page2_ids.contains(id)),
        "generation pages never repeat a story"
    );
}

#[test]
fn cli_restore_pre_restore_copy_includes_wal_commits() {
    let home = std::env::temp_dir().join(format!(
        "rainbow-prerestore-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let backup = home.join("backup.sqlite3");
    run(&home, &["backup", backup.to_str().unwrap()]);
    let db = home.join("rainbow.sqlite3");
    // Commit a story while leaving it only in the WAL (no checkpoint).
    let live = rusqlite::Connection::open(&db).unwrap();
    live.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
        .unwrap();
    live.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,published,significance) VALUES('https://example.com/wal-only','WAL only story','s','body','TestWire','world',1,10)",
        [],
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["restore", backup.to_str().unwrap()])
        .env("RAINBOW_HOME", &home)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "restore failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    drop(live);
    let pre = rusqlite::Connection::open(home.join("rainbow.sqlite3.pre-restore")).unwrap();
    let n: i64 = pre
        .query_row(
            "SELECT COUNT(*) FROM stories WHERE url='https://example.com/wal-only'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "pre-restore safety copy keeps WAL-only commits");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn http_listen_cache_is_post_only_and_refresh_rejects_cross_site() {
    let srv = start();
    let post = req(
        &srv.base,
        "POST",
        "/api/listen/1",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(post.status, 200, "{}", post.body);
    assert!(post.body.contains("\"segments\""));
    let get = req(&srv.base, "GET", "/api/listen/1", &[], None).unwrap();
    assert_eq!(get.status, 404, "listen cache is POST-only now");
    let cross = req(
        &srv.base,
        "POST",
        "/api/listen/1",
        &[("Origin", "http://evil.example")],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(cross.status, 403, "cross-site listen cache write refused");
    let cross_refresh = req(
        &srv.base,
        "GET",
        "/feed?refresh=1",
        &[("Sec-Fetch-Site", "cross-site")],
        None,
    )
    .unwrap();
    assert_eq!(cross_refresh.status, 403);
    let refresh = req(&srv.base, "GET", "/feed?refresh=1", &[], None).unwrap();
    assert_eq!(refresh.status, 302);
}

#[test]
fn http_seen_downgrades_visible_story_until_reading_reset() {
    let srv = start();
    {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        for i in 0..25 {
            conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','body long enough for a feed card','TestWire','world',?3,20,0)",
                rusqlite::params![
                    format!("https://example.com/seen/{i}"),
                    format!("Seen test {i}"),
                    3000 + i
                ],
            )
            .unwrap();
        }
    }
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    let ids = |body: &str| -> Vec<i64> {
        let mut out = Vec::new();
        for (i, _) in body.match_indices("href=\"/story/") {
            let rest = &body[i + "href=\"/story/".len()..];
            if let Some(n) = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|s| s.parse::<i64>().ok())
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    };
    let top = ids(&feed.body)[0];
    let seen = req(
        &srv.base,
        "POST",
        "/api/seen",
        &[("Origin", &srv.base)],
        Some(&format!("{{\"ids\":[{top}]}}")),
    )
    .unwrap();
    assert_eq!(seen.status, 200, "{}", seen.body);
    assert!(seen.body.contains("\"marked\":1"));
    let reloaded = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        !ids(&reloaded.body).contains(&top),
        "seen story drops off the fresh head while unseen stories remain"
    );
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    let seen_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM seen WHERE story_id=?1", [top], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(seen_count, 1);
    drop(conn);
    let reset = req(
        &srv.base,
        "POST",
        "/api/reading/reset",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(reset.status, 200);
    let fresh = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        ids(&fresh.body).contains(&top),
        "resetting reading history also clears seen memory"
    );
}

#[test]
fn http_seen_api_validates_input_and_ignores_unknown_ids() {
    let srv = start();
    let story_id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://example.com/seen-api','Seen API story','s','body long enough for a feed card','TestWire','world',3100,20,0)",
            [],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let origin = [("Origin", srv.base.as_str())];
    let malformed = req(&srv.base, "POST", "/api/seen", &origin, Some("{not json")).unwrap();
    assert_eq!(malformed.status, 400, "{}", malformed.body);
    let unknown = req(
        &srv.base,
        "POST",
        "/api/seen",
        &origin,
        Some("{\"ids\":[999999]}"),
    )
    .unwrap();
    assert_eq!(unknown.status, 200, "{}", unknown.body);
    assert!(unknown.body.contains("\"marked\":0"), "{}", unknown.body);
    let mixed = req(
        &srv.base,
        "POST",
        "/api/seen",
        &origin,
        Some(&format!("{{\"ids\":[{story_id},999999]}}")),
    )
    .unwrap();
    assert_eq!(mixed.status, 200, "{}", mixed.body);
    assert!(mixed.body.contains("\"marked\":1"), "{}", mixed.body);
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    let seen: Vec<i64> = conn
        .prepare("SELECT story_id FROM seen ORDER BY story_id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(seen, vec![story_id], "only existing ids are stored");
}

#[test]
fn http_saved_page_keeps_low_significance_stories() {
    let srv = start();
    let id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://example.com/saved-filler','Quiet local notice','s','A low-significance notice saved from search should remain on /saved.','Local Wire','world',3200,0,0)",
            [],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let save = req(
        &srv.base,
        "POST",
        "/api/save",
        &[("Origin", &srv.base)],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(save.status, 200, "{}", save.body);
    let page = req(&srv.base, "GET", "/saved", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains(&format!("id=\"story-{id}\"")),
        "saved low-significance story is listed: {}",
        page.body
    );
    assert!(page.body.contains("<span id=\"saved-count\">1</span>"));
    let unsave = req(
        &srv.base,
        "POST",
        "/api/unsave",
        &[("Origin", &srv.base)],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(unsave.status, 200);
    let empty = req(&srv.base, "GET", "/saved", &[], None).unwrap();
    assert!(empty.body.contains("Nothing saved yet"));
}

#[test]
fn http_reading_reset_clears_memory_and_restarts_fresh_head() {
    let srv = start();
    let first = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    let id = first_story_id(&first.body);
    let marked = req(
        &srv.base,
        "POST",
        "/api/read",
        &[("Origin", &srv.base)],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(marked.status, 200);
    {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "UPDATE feed_visit SET created = created - 3600 WHERE singleton=1",
            [],
        )
        .unwrap();
    }
    let rotated = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        !rotated.body.contains(&format!("href=\"/story/{id}\"")),
        "read story leaves the fresh head"
    );
    let reset = req(
        &srv.base,
        "POST",
        "/api/reading/reset",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(reset.status, 200, "{}", reset.body);
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    let reads: i64 = conn
        .query_row("SELECT COUNT(*) FROM reads", [], |r| r.get(0))
        .unwrap();
    assert_eq!(reads, 0, "reading memory cleared");
    let again = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        again.body.contains(&format!("href=\"/story/{id}\"")),
        "cleared reading history brings the story back"
    );
    let settings = req(&srv.base, "GET", "/settings", &[], None).unwrap();
    assert!(settings.body.contains("data-action=\"reset-reading\""));
}

#[test]
fn cli_backup_restore_and_drill_include_referenced_assets() {
    let home = std::env::temp_dir().join(format!(
        "rainbow-backup-assets-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let home2 = home.with_file_name(format!(
        "{}-restore",
        home.file_name().unwrap().to_string_lossy()
    ));
    std::fs::create_dir_all(home.join("assets")).unwrap();
    std::fs::write(home.join("assets/1-still.jpg"), b"jpegdata").unwrap();
    run(&home, &["init"]);
    {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO assets(story_id,kind,path,width,height,credit,origin_url,licensed,created) VALUES(1,'still','1-still.jpg',800,450,'credit','',1,1)",
            [],
        )
        .unwrap();
    }
    let backup = home.join("backup.sqlite3");
    let out = run(&home, &["backup", backup.to_str().unwrap()]);
    assert!(out.contains("1 asset(s)"), "{out}");
    let side = backup.with_extension("assets");
    assert_eq!(
        std::fs::read(side.join("1-still.jpg")).unwrap(),
        b"jpegdata",
        "backup sidecar carries referenced asset bytes"
    );
    let drill = run(&home, &["drill", backup.to_str().unwrap()]);
    assert!(
        drill.contains("1 stories") || drill.contains("12 stories"),
        "{drill}"
    );
    assert!(drill.contains("1 assets"), "{drill}");
    // Missing sidecar fails closed before touching a live DB.
    let broken = home.join("broken.sqlite3");
    std::fs::copy(&backup, &broken).unwrap();
    let bad = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["restore", broken.to_str().unwrap()])
        .env("RAINBOW_HOME", &home2)
        .output()
        .unwrap();
    assert!(!bad.status.success(), "incomplete backup must be refused");
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.contains("missing asset"), "{stderr}");
    // Restore into a fresh home carries both DB and asset files.
    std::fs::create_dir_all(&home2).unwrap();
    run(&home2, &["init"]);
    let out = run(&home2, &["restore", backup.to_str().unwrap()]);
    assert!(out.contains("1 asset(s)"), "{out}");
    let restored = rusqlite::Connection::open(home2.join("rainbow.sqlite3")).unwrap();
    let n: i64 = restored
        .query_row(
            "SELECT COUNT(*) FROM assets WHERE path='1-still.jpg'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "restored DB keeps asset row");
    assert_eq!(
        std::fs::read(home2.join("assets/1-still.jpg")).unwrap(),
        b"jpegdata",
        "restored home has the asset file"
    );
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&home2);
}

#[test]
fn cli_backup_script_prunes_by_timestamp_and_runs_on_failure() {
    let home = std::env::temp_dir().join(format!(
        "rainbow-backupscript-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir = home.join("backups");
    std::fs::create_dir_all(&dir).unwrap();
    let make = |n: u32| {
        let p = dir.join(format!("rainbow-20260101-{n:06}.sqlite3"));
        std::fs::write(&p, b"dummy").unwrap();
        // Deliberately reverse mtime so `ls -1t` would keep the wrong files.
        p
    };
    for n in 0..16 {
        let p = make(n);
        let ts = format!("2026010110{:02}", 15 - (n % 10));
        let _ = Command::new("touch").args(["-t", &ts]).arg(&p).status();
    }
    std::fs::create_dir_all(dir.join("rainbow-20260101-000000.assets")).unwrap();
    std::fs::write(
        dir.join("rainbow-20260101-000000.assets/1-still.jpg"),
        b"old",
    )
    .unwrap();
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/rainbow-scheduled-backup.sh"
    );
    let out = Command::new(script)
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_BIN", "/bin/true")
        .output()
        .unwrap();
    assert!(out.status.success(), "stub backup script succeeds");
    let names = |dir: &std::path::Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    let kept = names(&dir);
    assert_eq!(kept.len(), 14, "keeps 14 backups: {kept:?}");
    assert!(
        kept.first().is_some_and(|n| n.contains("000002"))
            && kept.last().is_some_and(|n| n.contains("000015")),
        "keeps newest by timestamp filename, not mtime: {kept:?}"
    );
    assert!(
        !dir.join("rainbow-20260101-000000.assets").exists(),
        "pruned backup's asset sidecar goes with it"
    );
    // A failed step must still run retention before exiting nonzero.
    make(16);
    make(17);
    let failed = Command::new(script)
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_BIN", "/bin/false")
        .output()
        .unwrap();
    assert!(!failed.status.success(), "failed backup exits nonzero");
    let kept = names(&dir);
    assert_eq!(kept.len(), 14, "retention runs even on failure: {kept:?}");
    assert!(
        kept.first().is_some_and(|n| n.contains("000004"))
            && kept.last().is_some_and(|n| n.contains("000017")),
        "newest 14 kept after failed run: {kept:?}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn cli_backup_script_real_archive_keeps_sidecar_pairs_and_drills() {
    let home = std::env::temp_dir().join(format!(
        "rainbow-backup-drill-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(home.join("assets")).unwrap();
    std::fs::write(home.join("assets/1-still.jpg"), b"jpegdata").unwrap();
    run(&home, &["init"]);
    {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO assets(story_id,kind,path,width,height,credit,origin_url,licensed,created) VALUES(1,'still','1-still.jpg',800,450,'credit','',1,1)",
            [],
        )
        .unwrap();
    }
    let backups = home.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    for n in 1..=14 {
        let stem = format!("rainbow-20260101-{n:06}");
        std::fs::write(backups.join(format!("{stem}.sqlite3")), b"old").unwrap();
        let side = backups.join(format!("{stem}.assets"));
        std::fs::create_dir_all(&side).unwrap();
        std::fs::write(side.join("old.bin"), b"old").unwrap();
    }
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/rainbow-scheduled-backup.sh"
    );
    let out = Command::new(script)
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_BIN", env!("CARGO_BIN_EXE_rainbow"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "script failed: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("drill ok:"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let mut archives: Vec<PathBuf> = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".sqlite3"))
        })
        .collect();
    archives.sort();
    assert_eq!(
        archives.len(),
        14,
        "retention keeps 14 archives: {archives:?}"
    );
    let sidecars: Vec<PathBuf> = std::fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".assets"))
        })
        .collect();
    assert_eq!(sidecars.len(), 14, "retention keeps 14 matching sidecars");
    let newest = archives.last().unwrap();
    let newest_name = newest.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        !newest_name.starts_with("rainbow-20260101-"),
        "the real new archive is kept: {newest_name}"
    );
    assert!(
        newest.with_extension("assets").join("1-still.jpg").exists(),
        "new archive has its asset sidecar"
    );
    let drill = run(&home, &["drill", newest.to_str().unwrap()]);
    assert!(drill.contains("1 assets"), "{drill}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn http_corrected_story_shows_notice_and_preserved_prior_version() {
    // End-to-end guard for the correction/revision trust path: when a
    // story has been revised, the story page must show the "Correction:"
    // notice and preserve (and link) the earlier version, never present
    // the old text as current. The revision-creation logic is unit-tested;
    // this drives the real HTTP story page. Offline and deterministic: the
    // revised story and its prior revision are seeded directly.
    let srv = start();
    let (id, old_title): (i64, String) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/revised-story','Revised headline: budget final','Updated after correction.','The corrected article body, longer than the minimum, so the page renders prose paragraphs about the revised budget figure.','TestWire','us','en',1,40,1,2,1,1)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        let old_title = "Original headline: budget preliminary".to_string();
        // Preserve the pre-correction revision, as insert_story does.
        conn.execute(
            "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at)
             VALUES(?1,1,?2,?3,'Old summary.','The original, superseded article body.','TestWire',1)",
            rusqlite::params![id, "https://example.com/revised-story", old_title],
        )
        .unwrap();
        (id, old_title)
    };
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200, "the revised story renders");
    assert!(
        page.body.contains("<span class=\"badge\">Corrected</span>"),
        "the minimal Corrected badge is shown"
    );
    assert!(
        !page.body.contains("Correction:") && !page.body.contains("this story has been updated"),
        "the redundant correction explanation card is gone"
    );
    assert!(
        page.body.contains("revision 2"),
        "the byline carries the current revision"
    );
    assert!(
        page.body.contains("Previous version(s) preserved"),
        "the prior version is preserved, not discarded"
    );
    assert!(
        page.body.contains(&old_title),
        "the preserved prior revision lists its original headline"
    );
    // The current (corrected) headline is what renders as the page title.
    assert!(
        page.body.contains("Revised headline: budget final"),
        "the current headline is the story title"
    );
    // The story sheet must not hide the correction: its API payload carries
    // the same correction notice and asset slot as the full page.
    let api = req(&srv.base, "GET", &format!("/api/story/{id}"), &[], None).unwrap();
    assert_eq!(api.status, 200);
    let d: serde_json::Value = serde_json::from_str(&api.body).unwrap();
    let notice = d["notice"].as_str().unwrap_or("");
    assert!(
        !notice.contains("Correction:") && notice.contains("Previous version(s) preserved"),
        "API notice carries only the prior-version disclosure: {notice}"
    );
    assert_eq!(
        d["assets"].as_str(),
        Some(""),
        "API carries the sheet asset slot for parity"
    );
}

#[test]
fn h7_broken_pipe_exits_quietly() {
    // H7: a reader that closes the pipe early (`doctor | head -1`) must
    // end the process quietly (the out_line! helper exits 0 on a broken
    // pipe, or the run simply finishes if the race never bites) and never
    // with a Rust panic.
    let Ok(_) = Command::new("bash").arg("-c").arg("true").status() else {
        return; // bash unavailable; nothing to assert
    };
    let dir = std::env::temp_dir().join(format!("rb-h7-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bin = env!("CARGO_BIN_EXE_rainbow");
    assert!(
        Command::new(bin)
            .args(["init"])
            .env("RAINBOW_HOME", &dir)
            .status()
            .unwrap()
            .success()
    );
    let err = dir.join("err");
    let script = format!(
        "set -o pipefail; {} doctor 2>{} | head -1 >/dev/null",
        bin,
        err.display()
    );
    let mut saw_quiet_death = false;
    for _ in 0..5 {
        let status = Command::new("bash")
            .args(["-c", &script])
            .env("RAINBOW_HOME", &dir)
            .status()
            .unwrap();
        let stderr = std::fs::read_to_string(&err).unwrap_or_default();
        assert!(
            !stderr.contains("panicked") && !stderr.contains("Broken pipe"),
            "no panic noise on a closed pipe: {stderr}"
        );
        match status.code() {
            Some(0) => {}
            Some(141) => saw_quiet_death = true, // 128 + SIGPIPE
            other => panic!("unexpected exit status {other:?}, stderr: {stderr}"),
        }
    }
    let _ = saw_quiet_death; // the race may or may not bite; the invariant is no panic
    let _ = std::fs::remove_dir_all(&dir);
}

/// G9: send raw bytes and return the status line's code (0 if none read).
fn raw_status(port: u16, raw: &[u8], read_timeout: Duration) -> u16 {
    let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) else {
        return 0;
    };
    let _ = s.set_read_timeout(Some(read_timeout));
    let _ = s.write_all(raw); // server may close early; ignore write errors
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    text.split_whitespace()
        .nth(1)
        .and_then(|w| w.parse().ok())
        .unwrap_or(0)
}

#[test]
fn g9_request_caps_refuse_oversize_body_chunked_and_big_headers() {
    let srv = start();
    let port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    // A 1 MB+ body is refused on the Content-Length header, before it is read.
    let oversize = format!(
        "POST /api/save HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 1100000\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(
        raw_status(port, oversize.as_bytes(), Duration::from_secs(5)),
        400,
        "oversize body refused"
    );
    // Transfer-Encoding: chunked is refused explicitly (never parsed).
    let chunked = format!(
        "POST /api/save HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n"
    );
    assert_eq!(
        raw_status(port, chunked.as_bytes(), Duration::from_secs(5)),
        400,
        "chunked refused"
    );
    // A 9 KB header line exceeds MAX_LINE_BYTES (8192) and is refused.
    let big = "x".repeat(9216);
    let big_line = format!(
        "GET /feed HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Big: {big}\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(
        raw_status(port, big_line.as_bytes(), Duration::from_secs(5)),
        400,
        "9 KB header line refused"
    );
    // 101 headers exceed MAX_HEADERS (100) and are refused.
    let mut many = format!("GET /feed HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for i in 0..101 {
        let _ = write!(many, "X-H{i}: v\r\n");
    }
    many.push_str("Connection: close\r\n\r\n");
    assert_eq!(
        raw_status(port, many.as_bytes(), Duration::from_secs(5)),
        400,
        "101 headers refused"
    );
    // A normal request still succeeds (the caps did not break happy path).
    assert_eq!(
        req(&srv.base, "GET", "/healthz", &[], None).unwrap().status,
        200
    );
}

#[test]
fn g9_slow_partial_request_times_out_without_blocking_others() {
    let srv = start();
    let port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    // Connection A: a partial request (request line only), then stall. The
    // server's 5 s read timeout must drop it, not hold it forever.
    let mut a = TcpStream::connect(("127.0.0.1", port)).unwrap();
    a.set_read_timeout(Some(Duration::from_secs(9))).unwrap();
    a.set_nodelay(true).unwrap();
    a.write_all(b"GET /feed HTTP/1.1\r\n").unwrap();
    let start_a = Instant::now();
    // While A is stalled, a complete request on its own thread must be served
    // promptly (proves the stalled connection does not block others).
    let start_b = Instant::now();
    let resp_b = req(&srv.base, "GET", "/healthz", &[], None).unwrap();
    let elapsed_b = start_b.elapsed();
    assert_eq!(
        resp_b.status, 200,
        "healthy request served during the stall"
    );
    assert!(
        elapsed_b < Duration::from_secs(2),
        "stalled connection blocked a healthy request: {elapsed_b:?}"
    );
    // A must be dropped by the server's 5 s timeout: read completes well under
    // the client's 9 s timeout, proving the server closed it, not the client.
    let mut buf = Vec::new();
    let _ = a.read_to_end(&mut buf);
    let elapsed_a = start_a.elapsed();
    assert!(
        elapsed_a < Duration::from_secs(8),
        "slow request was not dropped by the server timeout: {elapsed_a:?}"
    );
    assert!(
        elapsed_a >= Duration::from_secs(4),
        "server timeout fired early (not the 5 s read timeout): {elapsed_a:?}"
    );
}

#[test]
fn g13_sigterm_requeues_own_leases_and_exits_cleanly() {
    let mut srv = start();
    let pid = srv.child.id();
    // Insert a lease owned by the server's own pid, with a far-future
    // expiry, so only a graceful shutdown can return it to the queue
    // (lease expiry would take 60 s, the drain must take milliseconds).
    let db = srv.home.join("rainbow.sqlite3");
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        conn.execute(
            "INSERT INTO jobs(kind,payload,status,lease_owner,lease_until,attempts,created) \
             VALUES('summary','g13-e2e','leased',?1,99999999999,1,0)",
            rusqlite::params![format!("job-worker:{pid}")],
        )
        .unwrap();
    }
    // SIGTERM the server. std's Child::kill is SIGKILL (it skips the
    // graceful path), so shell out to kill for a real SIGTERM.
    let kill = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .expect("kill available on Linux");
    assert!(kill.success(), "kill -TERM {pid} failed");
    // The server must exit promptly: no in-flight work, so the bounded
    // drain returns immediately and the process ends.
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut exited = false;
    while Instant::now() < deadline {
        if srv.child.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(exited, "server did not exit after SIGTERM within 8 s");
    // The lease is back in the queue with its owner cleared.
    let conn = rusqlite::Connection::open(&db).unwrap();
    let (status, owner): (String, Option<String>) = conn
        .query_row(
            "SELECT status, lease_owner FROM jobs WHERE payload='g13-e2e'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(status, "queued", "lease not requeued on graceful shutdown");
    assert_eq!(owner, None, "lease owner not cleared on requeue");
}

/// G14 fixture: 45 stories carrying a unique token, with FTS rows
/// maintained the same way `insert_story` does (external-content table).
fn seed_pagination_stories(db: &std::path::Path) {
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.busy_timeout(Duration::from_secs(5)).unwrap();
    for i in 0..45 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
             VALUES(?1,?2,'a summary','zephyrfish pagination probe','Probe Wire','world','en',0,0,1,1,0)",
            rusqlite::params![
                format!("https://8.8.8.8/g14/{i}"),
                format!("Pagination probe {i:03}")
            ],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO stories_fts(rowid,title,summary,body) \
         SELECT id,title,summary,body FROM stories WHERE url LIKE 'https://8.8.8.8/g14/%'",
        [],
    )
    .unwrap();
}

#[test]
fn http_search_pager_percent_encodes_the_query() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    let conn = rusqlite::Connection::open(&db).unwrap();
    for i in 0..25 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
             VALUES(?1,?2,'a summary','zzprobe pager probe body','Probe Wire','world','en',0,0,1,1,0)",
            rusqlite::params![
                format!("https://8.8.8.8/ampq/{i}"),
                format!("Amp pager probe {i:03}")
            ],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO stories_fts(rowid,title,summary,body) \
         SELECT id,title,summary,body FROM stories WHERE url LIKE 'https://8.8.8.8/ampq/%'",
        [],
    )
    .unwrap();
    drop(conn);

    // q decodes to "zzprobe & zzprobe" (25 matches -> 2 pages, pager shows).
    // The pager href must percent-encode the query: esc() would emit
    // &amp;, which the browser decodes back to a param separator, so page 2
    // would search a truncated query.
    let hit = req(
        &srv.base,
        "GET",
        "/search?q=zzprobe%20%26%20zzprobe",
        &[],
        None,
    )
    .unwrap();
    assert_eq!(hit.status, 200);
    assert!(
        hit.body.contains("25 result(s)"),
        "all 25 probes match the query"
    );
    assert!(
        hit.body.contains("q=zzprobe%20%26%20zzprobe&page=2"),
        "the Next link percent-encodes & and spaces, body: {}",
        &hit.body[..hit.body.len().min(200)]
    );
    assert!(
        !hit.body.contains("q=zzprobe &amp; zzprobe&page"),
        "a pager href must percent-encode, not HTML-escape, the query"
    );
}

#[test]
fn g14_search_paginates_with_honest_counts_and_pager() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    seed_pagination_stories(&db);
    // Story ids rendered on a page, in rank order.
    let story_ids = |body: &str| -> Vec<i64> {
        let mut out = Vec::new();
        let mut rest = body;
        while let Some(i) = rest.find("id=\"story-") {
            let tail = &rest[i + 10..];
            let num: String = tail.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(n) = num.parse() {
                out.push(n);
            }
            rest = tail;
        }
        out
    };
    let p1 = req(&srv.base, "GET", "/search?q=pagination", &[], None).unwrap();
    assert_eq!(p1.status, 200);
    assert_eq!(
        p1.body.matches("class=\"card").count(),
        20,
        "page 1 shows 20 cards"
    );
    assert!(
        p1.body.contains("45 result(s), page 1 of 3"),
        "count line is the honest total with the page indicator"
    );
    assert!(
        p1.body.contains("/search?q=pagination&page=2"),
        "Next control on page 1"
    );
    assert!(!p1.body.contains(">Previous<"), "no Previous on page 1");
    let p2 = req(&srv.base, "GET", "/search?q=pagination&page=2", &[], None).unwrap();
    assert_eq!(
        p2.body.matches("class=\"card").count(),
        20,
        "page 2 shows 20 cards"
    );
    assert!(p2.body.contains("45 result(s), page 2 of 3"));
    assert!(p2.body.contains(">Previous<"), "Previous control on page 2");
    assert!(p2.body.contains("/search?q=pagination&page=3"));
    let p3 = req(&srv.base, "GET", "/search?q=pagination&page=3", &[], None).unwrap();
    assert_eq!(
        p3.body.matches("class=\"card").count(),
        5,
        "last page shows the remainder"
    );
    assert!(p3.body.contains("45 result(s), page 3 of 3"));
    assert!(!p3.body.contains(">Next<"), "no Next on the last page");
    // Pages do not overlap and together cover every match.
    let mut seen: Vec<i64> = Vec::new();
    for body in [&p1.body, &p2.body, &p3.body] {
        for id in story_ids(body) {
            assert!(!seen.contains(&id), "story {id} rendered on two pages");
            seen.push(id);
        }
    }
    assert_eq!(seen.len(), 45, "the three pages cover all 45 matches");
    // Beyond the last page: an honest empty page, Previous only.
    let p4 = req(&srv.base, "GET", "/search?q=pagination&page=4", &[], None).unwrap();
    assert_eq!(
        p4.body.matches("class=\"card").count(),
        0,
        "beyond-end page has no cards"
    );
    assert!(p4.body.contains(">Previous<") && !p4.body.contains(">Next<"));
    // Garbage and zero page numbers fall back to page 1.
    for bad in ["page=0", "page=abc", "page="] {
        let r = req(
            &srv.base,
            "GET",
            &format!("/search?q=pagination&{bad}"),
            &[],
            None,
        )
        .unwrap();
        assert_eq!(
            r.body.matches("class=\"card").count(),
            20,
            "{bad} falls back to page 1"
        );
    }
    // No-match query: honest zero, no pager.
    let none = req(&srv.base, "GET", "/search?q=zzznope", &[], None).unwrap();
    assert_eq!(none.status, 200);
    assert!(
        none.body.contains("0 result(s)"),
        "no-match page says 0 results"
    );
    assert!(
        !none.body.contains("class=\"pager\""),
        "no pager for a single empty page"
    );
}

#[test]
fn g15_feed_has_day_markers_and_seals_identically() {
    let srv = start();
    let first = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    let second = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    assert_eq!(first.status, 200);
    assert_eq!(
        first.body, second.body,
        "day markers must not break sealed-page byte identity"
    );
    // The fixture corpus spans two days on a stable clock, so the feed
    // must carry at least the opening divider and a day change.
    assert!(
        first.body.contains("class=\"day-marker\""),
        "feed must show day dividers"
    );
    assert!(
        first.body.matches("class=\"day-marker\"").count() >= 2,
        "fixture corpus spans two days: got {} dividers",
        first.body.matches("class=\"day-marker\"").count()
    );
    // Every divider is a plain label: Today/Yesterday or a weekday date.
    for m in first.body.match_indices("class=\"day-marker\">") {
        let label: String = first.body[m.0 + 18..]
            .chars()
            .take_while(|c| *c != '<')
            .collect();
        assert!(
            label == "Today" || label == "Yesterday" || label.contains(", "),
            "unexpected day label {label:?}"
        );
    }
}

#[test]
fn g15_day_markers_stay_consistent_across_pages() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    // 25 substantive stories over two LOCAL days: 20 at local noon today
    // (page 1 exactly) and 5 at local noon yesterday (page 2 starts at a
    // day change). Topics cycle so the head keeps 3 topics and no
    // diversity swap disturbs the order. The local offset is read the
    // same way the server reads it (same host), so the day numbers match
    // even when UTC and local time fall on different dates.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let now = i64::try_from(now).unwrap_or(0);
    let z = Command::new("date")
        .arg("+%z")
        .output()
        .expect("date available on Linux");
    let z = String::from_utf8_lossy(&z.stdout);
    let sign = if z.contains('-') { -1 } else { 1 };
    let digits: String = z.chars().filter(char::is_ascii_digit).collect();
    let (hh, mm) = (
        digits
            .get(0..2)
            .and_then(|h| h.parse::<i64>().ok())
            .unwrap_or(0),
        digits
            .get(2..4)
            .and_then(|m| m.parse::<i64>().ok())
            .unwrap_or(0),
    );
    let offset = sign * (hh * 3600 + mm * 60);
    // UTC timestamp of local midnight today, then local noon of each day.
    let local_midnight = (now + offset).div_euclid(86_400) * 86_400 - offset;
    let today_noon = local_midnight + 12 * 3600;
    let yesterday_noon = local_midnight - 86_400 + 12 * 3600;
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        let topics = ["world", "science", "tech"];
        for i in 0..25 {
            let published = if i < 20 { today_noon } else { yesterday_noon };
            conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
                 VALUES(?1,?2,'a summary','a body','G15 Wire',?3,'en',?4,50,1,1,0)",
                rusqlite::params![
                    format!("https://8.8.8.8/g15/{i}"),
                    format!("G15 story {i:02}"),
                    topics[i % 3],
                    published
                ],
            )
            .unwrap();
        }
    }
    let p1 = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    let p1b = req(&srv.base, "GET", "/feed?page=1", &[], None).unwrap();
    assert_eq!(p1.body, p1b.body, "page 1 must stay byte-identical");
    // Page 1: one divider ("Today") above 20 same-day cards.
    assert_eq!(
        p1.body.matches("class=\"day-marker\"").count(),
        1,
        "page 1 is a single day: got {} dividers",
        p1.body.matches("class=\"day-marker\"").count()
    );
    assert!(p1.body.contains(">Today<"), "page 1 opens with Today");
    let p2 = req(&srv.base, "GET", "/feed?page=2", &[], None).unwrap();
    let p2b = req(&srv.base, "GET", "/feed?page=2", &[], None).unwrap();
    assert_eq!(p2.body, p2b.body, "page 2 must stay byte-identical");
    // Page 2 starts a new day: its first divider is "Yesterday", and it
    // sits above the first card (the previous page's last day was today,
    // so no divider is repeated for the same day).
    let first_marker = p2.body.find("class=\"day-marker\"").unwrap();
    assert!(p2.body[first_marker..].starts_with("class=\"day-marker\">Yesterday<"));
    let first_card = p2.body.find("class=\"card").unwrap();
    assert!(
        first_marker < first_card,
        "divider sits above its day's cards"
    );
    assert!(
        !p2.body.contains(">Today<"),
        "page 2 has no same-day divider to repeat"
    );
    // Older stories below keep their own dividers.
    assert!(
        p2.body.matches("class=\"day-marker\"").count() >= 2,
        "fixture days below get their own dividers"
    );
}

#[test]
fn http_sources_retry_api_clears_backoff() {
    // G24: POST /api/sources/retry clears next_retry and fail_count so the
    // next scheduler tick tries the source again; unknown ids 404.
    let srv = start();
    let id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let now = i64::try_from(now).unwrap_or(0);
        conn.execute(
            "INSERT INTO sources(name,url,enabled,last_status,fail_count,next_retry) VALUES('Broken','https://broken.example/f.xml',1,'error: connection refused',3,?1)",
            rusqlite::params![now + 600],
        )
        .unwrap();
        conn.query_row("SELECT id FROM sources", [], |r| r.get(0))
            .unwrap()
    };
    // The page shows the reason and offers Retry now.
    let page = req(&srv.base, "GET", "/sources", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(page.body.contains("connection refused"));
    assert!(page.body.contains("data-action=\"retry-source\""));
    // Retry clears the backoff.
    let body = format!("{{\"id\":{id}}}");
    let ok = req(
        &srv.base,
        "POST",
        "/api/sources/retry",
        &[("Content-Type", "application/json")],
        Some(&body),
    )
    .unwrap();
    assert_eq!(ok.status, 200);
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    let (fails, retry): (i64, i64) = conn
        .query_row(
            "SELECT fail_count, next_retry FROM sources WHERE id=?1",
            rusqlite::params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((fails, retry), (0, 0), "backoff cleared by the API");
    // Unknown id is a 404, not a silent success.
    let missing = req(
        &srv.base,
        "POST",
        "/api/sources/retry",
        &[("Content-Type", "application/json")],
        Some("{\"id\":99999}"),
    )
    .unwrap();
    assert_eq!(missing.status, 404);
}

#[test]
fn http_sources_discover_keeps_the_ssrf_guard() {
    // G25: discovery uses the same guarded fetch, so private targets are
    // refused exactly like ingest; no auto-subscribe happens either way.
    let srv = start();
    for url in [
        "http://127.0.0.1/feed",
        "http://localhost/feed",
        "http://10.0.0.5/feed",
    ] {
        let body = format!("{{\"url\":\"{url}\"}}");
        let r = req(
            &srv.base,
            "POST",
            "/api/sources/discover",
            &[("Content-Type", "application/json")],
            Some(&body),
        )
        .unwrap();
        assert_eq!(r.status, 400, "{url} must be refused");
        assert!(r.body.contains("error"), "{url}: {body}");
    }
}

#[test]
fn http_sources_discover_live_probe_skips_offline() {
    // G25: against a real public page the endpoint returns the feed list;
    // with no network the probe skips cleanly instead of failing.
    let reachable = std::net::TcpStream::connect_timeout(
        &"9.9.9.9:53".parse().unwrap(),
        std::time::Duration::from_secs(2),
    )
    .is_ok();
    if !reachable {
        eprintln!("skip: no network for the discovery live probe");
        return;
    }
    let srv = start();
    let r = req(
        &srv.base,
        "POST",
        "/api/sources/discover",
        &[("Content-Type", "application/json")],
        Some("{\"url\":\"https://example.com/\"}"),
    )
    .unwrap();
    assert_eq!(r.status, 200, "public page fetch: {}", r.body);
    assert!(r.body.contains("\"feeds\""), "{}", r.body);
}

#[test]
fn http_first_run_welcome_pack_add_and_disappear() {
    // G26: a store with zero sources shows the welcome panel on /feed;
    // one POST adds the selected packs (duplicates ignored, unknown pack
    // 400s); once sources exist the panel is gone.
    let home = std::env::temp_dir().join(format!(
        "rainbow-welcome-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["serve", &format!("127.0.0.1:{port}")])
        .env("RAINBOW_HOME", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve");
    let srv = Server {
        child,
        base: format!("http://127.0.0.1:{port}"),
        home: home.clone(),
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if req(&srv.base, "GET", "/healthz", &[], None).is_ok() {
            break;
        }
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }

    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(feed.status, 200);
    assert!(feed.body.contains("Welcome to Rainbow"), "welcome panel");
    assert!(feed.body.contains("value=\"news\""), "news pack checkbox");
    assert!(feed.body.contains("Add selected"), "single submit");

    let body = "{\"packs\":[\"news\"]}";
    let ok = req(
        &srv.base,
        "POST",
        "/api/sources/pack",
        &[("Content-Type", "application/json")],
        Some(body),
    )
    .unwrap();
    assert_eq!(ok.status, 200);
    assert!(
        ok.body.contains("\"added\":10"),
        "news pack adds 10 feeds: {}",
        ok.body
    );
    // Duplicates ignored, unknown pack refused.
    let again = req(
        &srv.base,
        "POST",
        "/api/sources/pack",
        &[("Content-Type", "application/json")],
        Some(body),
    )
    .unwrap();
    assert!(
        again.body.contains("\"added\":0"),
        "idempotent: {}",
        again.body
    );
    let bogus = req(
        &srv.base,
        "POST",
        "/api/sources/pack",
        &[("Content-Type", "application/json")],
        Some("{\"packs\":[\"bogus\"]}"),
    )
    .unwrap();
    assert_eq!(bogus.status, 400);

    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        !feed.body.contains("Welcome to Rainbow"),
        "panel gone once sources exist"
    );
}

#[test]
fn http_hide_marks_read_without_opening_and_leaves_fresh_head() {
    // G30: POST /api/read marks the current revision without opening the
    // sheet; the card carries a Read control; a recomposed fresh head then
    // excludes the story like an opened one.
    let srv = start();
    let id: i64 = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.query_row(
            "SELECT id FROM stories ORDER BY published DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    let page = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body
            .contains(&format!("data-action=\"hide\" data-id=\"{id}\"")),
        "card carries the Read control"
    );
    let ok = req(
        &srv.base,
        "POST",
        "/api/read",
        &[("Content-Type", "application/json")],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(ok.status, 200);
    // Recompose the fresh head, then the hidden story is gone from page 1.
    let _ = req(&srv.base, "GET", "/feed?refresh", &[], None);
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        !feed.body.contains(&format!("id=\"story-{id}\"")),
        "read-without-opening leaves the fresh head"
    );
}

#[test]
fn http_model_timeline_renders_in_gist_and_none_suppresses() {
    // F2 end to end: a model summary's grounded timeline renders inside
    // the gist panel (once, above the prose); a NONE verdict shows no
    // timeline anywhere; a corrected revision hides the stale timeline.
    let srv = start();
    let (id_event, id_essay) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f2-event','Council votes','On Dec 2, 2026 the council voted on the budget. On Dec 9, 2026 the budget passed after debate.','TestWire','world','en',1,40,1,1,0,1)",
            [],
        )
        .unwrap();
        let id_event: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,created)
             VALUES(?1,1,'The council acted on the budget.','strata-qwen4','[]','[\"Dec 2, 2026: The council voted\",\"Dec 9, 2026: The budget passed\"]',1)",
            rusqlite::params![id_event],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f2-essay','An essay','Some reflective prose about writing, without any dated events at all in the body text whatsoever.','TestWire','culture','en',2,10,1,1,0,1)",
            [],
        )
        .unwrap();
        let id_essay: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,created)
             VALUES(?1,1,'A reflective essay.','strata-qwen4','[]','[]',1)",
            rusqlite::params![id_essay],
        )
        .unwrap();
        (id_event, id_essay)
    };
    let page = req(&srv.base, "GET", &format!("/story/{id_event}"), &[], None).unwrap();
    assert!(
        page.body.contains("Dec 2, 2026: The council voted"),
        "the grounded model timeline renders"
    );
    assert_eq!(
        page.body.matches("<ul class=\"timeline\">").count(),
        1,
        "exactly one timeline: the extractive one is suppressed"
    );
    let gist_pos = page.body.find("class=\"panel gist\"").unwrap();
    let tl_pos = page.body.find("Dec 2, 2026: The council voted").unwrap();
    let prose_pos = page.body.find("class=\"prose\"").unwrap();
    assert!(
        gist_pos < tl_pos && tl_pos < prose_pos,
        "the timeline sits in the gist panel above the prose"
    );
    // NONE verdict: the essay gets no timeline anywhere.
    let essay = req(&srv.base, "GET", &format!("/story/{id_essay}"), &[], None).unwrap();
    assert!(
        !essay.body.contains("Timeline"),
        "a NONE verdict suppresses the timeline"
    );
    // Corrected revision: the pinned timeline is stale and must not render.
    {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "UPDATE stories SET revision=2 WHERE id=?1",
            rusqlite::params![id_event],
        )
        .unwrap();
    }
    let after = req(&srv.base, "GET", &format!("/story/{id_event}"), &[], None).unwrap();
    assert!(
        !after.body.contains("Dec 9, 2026: The budget passed"),
        "the stale model timeline is hidden after a correction"
    );
}

#[test]
fn http_story_page_and_api_carry_background_from_feed() {
    // F5 end to end: older, different-source stories on the same topic
    // with meaningful title overlap render as "Background from your
    // feed" on the page and travel in the API payload; a story without
    // background gets no section.
    let srv = start();
    let (id_now, id_lone) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        let ins = |url: &str, title: &str, source: &str, published: i64| {
            conn.execute(
                "INSERT INTO stories(url,title,summary,source,topic,lang,published,significance,independent,revision,corrected,created)
                 VALUES(?1,?2,'',?3,'world','en',?4,40,1,1,0,1)",
                rusqlite::params![url, title, source, published],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let now = ins(
            "https://example.com/f5-now",
            "City council votes on transit budget",
            "SrcA",
            100,
        );
        ins(
            "https://example.com/f5-b1",
            "Transit budget debate grows across the city",
            "SrcB",
            90,
        );
        ins(
            "https://example.com/f5-b2",
            "What the transit budget vote means for riders",
            "SrcC",
            80,
        );
        // A story with no older same-topic overlap: no section.
        let lone = ins(
            "https://example.com/f5-lone",
            "Unrelated poetry reading",
            "SrcA",
            50,
        );
        (now, lone)
    };
    let page = req(&srv.base, "GET", &format!("/story/{id_now}"), &[], None).unwrap();
    assert!(
        page.body.contains("Background from your feed"),
        "the background section renders: {}",
        &page.body[..page.body.len().min(200)]
    );
    assert!(
        page.body
            .contains("Transit budget debate grows across the city")
    );
    assert!(page.body.contains("SrcB"));
    let api = req(&srv.base, "GET", &format!("/api/story/{id_now}"), &[], None).unwrap();
    let v: serde_json::Value = serde_json::from_str(&api.body).unwrap();
    assert!(
        v["background_html"]
            .as_str()
            .is_some_and(|h| h.contains("Background from your feed")),
        "the API carries the section for the sheet"
    );
    let lone_page = req(&srv.base, "GET", &format!("/story/{id_lone}"), &[], None).unwrap();
    assert!(
        !lone_page.body.contains("Background from your feed"),
        "no background, no section"
    );
}

#[test]
fn http_story_quotes_render_verbatim_with_offsets() {
    // F6 end to end: a stored quote of sentence length renders in the
    // Quotes block with its source; the API carries the exact offsets so
    // a client can re-verify; a story without quotes gets no block.
    let srv = start();
    let (id_quoted, id_plain) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        let quote = "The council vote was clear and the budget will pass this week.";
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f6-q','Council votes',?1,?2,'TestWire','world','en',1,40,1,1,0,1)",
            rusqlite::params!["A short deck.", format!("The council met. \"{quote}\" They will vote again.")],
        )
        .unwrap();
        let id_q: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f6-p','Plain story','','No quotes anywhere in this body text at all, just prose.','TestWire','world','en',2,40,1,1,0,1)",
            [],
        )
        .unwrap();
        let id_p: i64 = conn.last_insert_rowid();
        (id_q, id_p)
    };
    let page = req(&srv.base, "GET", &format!("/story/{id_quoted}"), &[], None).unwrap();
    assert!(
        page.body.contains("Quotes"),
        "the quotes block renders: {}",
        &page.body[..page.body.len().min(200)]
    );
    assert!(
        page.body
            .contains("The council vote was clear and the budget will pass this week."),
        "the verbatim span shows"
    );
    let api = req(
        &srv.base,
        "GET",
        &format!("/api/story/{id_quoted}"),
        &[],
        None,
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&api.body).unwrap();
    let arr = v["quotes"].as_array().unwrap();
    assert_eq!(arr.len(), 1, "one quote: {arr:?}");
    assert!(arr[0]["start"].as_u64().is_some() && arr[0]["end"].as_u64().is_some());
    assert_eq!(
        arr[0]["excerpt"].as_str().unwrap().trim(),
        "The council vote was clear and the budget will pass this week."
    );
    let plain = req(&srv.base, "GET", &format!("/story/{id_plain}"), &[], None).unwrap();
    assert!(!plain.body.contains(">Quotes</h2>"), "no quotes, no block");
}

#[test]
fn http_story_order_and_reader_tools_tuck() {
    // F8: the page reads as a brief — gist, then timeline/figures, then
    // prose, then other sources/background, then actions, and the meta
    // controls (feedback/why/ask/go deeper) live in one tucked "Reader
    // tools" disclosure at the end.
    let srv = start();
    let id = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f8','Bridge opens after debate','A deck.','The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region.','TestWire','world','en',1,40,1,1,0,1)",
            [],
        )
        .unwrap();
        let id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f8-rel','Bridge opens after debate ends','A deck.','The crossing opened after the debate ended, closing a long argument.','OtherWire','world','en',2,40,1,1,0,1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,created)
             VALUES(?1,1,'The bridge opened after debate.','extractive','[]','[]',1)",
            rusqlite::params![id],
        )
        .unwrap();
        // T55: migration now runs once per process, so the derived
        // title-token index is not rebuilt per request the way it used to
        // be. Production keeps it in sync through `insert_story`; a raw
        // seed like this one has to do the same, or related-story discovery
        // (which reads `story_tokens`) would miss these stories.
        rainbow_store::backfill_story_tokens(&conn).unwrap();
        id
    };
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    let b = &page.body;
    assert!(b.contains("Reader tools"), "the tuck is present");
    assert!(
        b.contains("data-action=\"feedback\""),
        "feedback survives the tuck"
    );
    let gist = b.find("class=\"panel gist\"").expect("gist");
    let prose = b.find("class=\"prose\"").expect("prose");
    let others = b.find("Other sources").expect("other sources");
    let actions = b.find("reader-actions").expect("actions");
    let tools = b.find("Reader tools").expect("tools");
    assert!(gist < prose, "brief before prose");
    assert!(prose < others, "prose before other sources");
    assert!(others < actions, "sources before actions");
    assert!(actions < tools, "actions before the tucked tools");
}

/// F12 fixture: a story with a gist, a clustered comparison, a verbatim
/// quote span, dated sentences (timeline), two unclustered older stories
/// sharing title terms (background) and a description-only story.
/// Returns (main id, description-only id).
fn f12_seed_fixture(db: &std::path::Path) -> (i64, i64) {
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://example.com/f12-main','Bridge opens after long debate','The bridge opened after a long debate over the crossing.','The bridge opened after a long debate over the crossing. The plan was filed in January 2026 after years of negotiation. Officials said \"the new span will cut travel times in half for the whole region\" during the ceremony. The council approved the crossing in December 2026.','Alpha','world','en',100,10,1,1,0,1)",
        [],
    )
    .unwrap();
    let id: i64 = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,created)
         VALUES(?1,1,'The bridge opened after a long debate over the crossing.','extractive','[]','[]',1)",
        rusqlite::params![id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://example.com/f12-rel','Bridge opens after long debate ends','','The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the region. Critics noted that the cost grew during the debate.','Beta','world','en',99,9,1,1,0,1)",
        [],
    )
    .unwrap();
    // F10-valid citation: exact offsets into Beta's stored body.
    conn.execute(
        "INSERT INTO story_comparisons(story_id,revision,body,model,citations,created)
         SELECT m.id,1,
           'Alpha: The bridge opened after a long debate over the crossing.' || char(10) ||
           'Beta: The bridge finally opened, ending a debate that lasted many months.',
           'extractive',
           '[{\"story_id\":' || (SELECT id FROM stories WHERE url='https://example.com/f12-rel') ||
           ',\"revision\":1,\"start\":0,\"end\":66,\"excerpt\":\"The bridge finally opened, ending a debate that lasted many months\",\"checked\":true}]',
           1
         FROM stories m WHERE m.url='https://example.com/f12-main'",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://example.com/f12-bg1','City bridge inspection draws fresh critics','','An inspection of the bridge drew fresh critics this month.','Gamma','world','en',50,8,1,1,0,1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://example.com/f12-bg2','Debate over the bridge funding ends','','Funding for the bridge ended the debate over it.','Delta','world','en',40,7,1,1,0,1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://example.com/f12-desc','Quiet item with only a description','','A short publisher description of the item.','Epsilon','world','en',30,1,1,1,0,1)",
        [],
    )
    .unwrap();
    let desc_id: i64 = conn
        .query_row(
            "SELECT id FROM stories WHERE url='https://example.com/f12-desc'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    // T55: migration runs once per process now, so a raw seed has to keep the
    // derived title-token index in sync itself (production does this through
    // `insert_story`); related/background discovery reads `story_tokens`.
    rainbow_store::backfill_story_tokens(&conn).unwrap();
    (id, desc_id)
}

#[test]
fn http_story_page_regression_pack() {
    // F12: one fixture drives the whole story-page contract: the full
    // brief order (gist -> comparison -> quotes -> timeline -> prose ->
    // other sources -> background -> actions -> tools), and a
    // description-only story that must not grow a "publisher description
    // only" notice. The corrected-story contract (minimal badge + prior
    // version disclosure, no explanation card) is covered by
    // http_corrected_story_shows_notice_and_preserved_prior_version.
    let srv = start();
    let (id, desc_id) = f12_seed_fixture(&srv.home.join("rainbow.sqlite3"));
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200, "the story renders");
    let b = &page.body;
    let gist = b.find("class=\"panel gist\"").expect("gist panel");
    let cmp = b.find("How coverage differs").expect("comparison panel");
    let quotes = b.find("class=\"panel quotes\"").expect("quotes panel");
    let timeline = b.find("class=\"timeline\"").expect("timeline");
    let prose = b.find("class=\"prose\"").expect("prose");
    let others = b.find("Other sources").expect("other sources");
    let bg = b.find("Background from your feed").expect("background");
    let actions = b.find("reader-actions").expect("actions");
    let tools = b.find("Reader tools").expect("tools");
    assert!(gist < cmp, "brief before comparison");
    assert!(cmp < quotes, "comparison before quotes");
    assert!(quotes < timeline, "quotes before timeline");
    assert!(timeline < prose, "timeline before prose");
    assert!(prose < others, "prose before other sources");
    assert!(others < bg, "other sources before background");
    assert!(bg < actions, "background before actions");
    assert!(actions < tools, "actions before the tucked tools");
    assert!(
        b.contains("the new span will cut travel times in half for the whole region"),
        "the quote renders verbatim"
    );
    assert!(
        b.contains("January 2026") && b.contains("December 2026"),
        "the timeline entries render"
    );
    let desc_page = req(&srv.base, "GET", &format!("/story/{desc_id}"), &[], None).unwrap();
    assert_eq!(desc_page.status, 200);
    assert!(
        !desc_page.body.to_lowercase().contains("description only"),
        "no publisher-description-only notice"
    );
    assert!(
        desc_page
            .body
            .contains("A short publisher description of the item."),
        "the description is the story"
    );
}

#[test]
fn http_story_what_changed_section() {
    // F14: a reader who is behind a revised story sees the compact
    // "What changed" section above the prose; everyone else sees nothing.
    let srv = start();
    let (id, other) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        let prior = "The bridge opened after a long debate over the crossing.";
        let current = format!("{prior} The council approved the crossing in December 2026.");
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f14','Bridge opens after debate','s',?1,'Alpha','world','en',100,10,1,2,1,1)",
            rusqlite::params![current],
        )
        .unwrap();
        let id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at)
             VALUES(?1,1,'https://example.com/f14','Bridge opens after debate','s',?2,'Alpha',1)",
            rusqlite::params![id, prior],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO reads(story_id,revision,last_at) VALUES(?1,1,1)",
            [id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f14-unread','Unread bridge story','s',?1,'Beta','world','en',99,9,1,1,0,1)",
            rusqlite::params![current],
        )
        .unwrap();
        let other: i64 = conn.last_insert_rowid();
        (id, other)
    };
    let page = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(page.status, 200);
    let b = &page.body;
    let changed = b.find("What changed").expect("the section renders");
    let prose = b.find("class=\"prose\"").expect("prose");
    assert!(changed < prose, "the diff sits above the prose it explains");
    assert!(
        b.contains("The council approved the crossing in December 2026."),
        "the added sentence is listed verbatim"
    );
    assert!(
        b.contains("Since you read revision 1."),
        "the note names the revision the reader saw"
    );
    let other_page = req(&srv.base, "GET", &format!("/story/{other}"), &[], None).unwrap();
    assert!(
        !other_page.body.contains("What changed"),
        "an unread story shows no diff"
    );
}

#[test]
fn http_story_read_next_link() {
    // F15: the story page links the next unread story in the frozen
    // visit; the visit itself is never touched by opening a story.
    let srv = start();
    let ids = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        let mut ids = Vec::new();
        for (url, title) in [
            ("https://example.com/f15-a", "First"),
            ("https://example.com/f15-b", "Second"),
            ("https://example.com/f15-c", "Third"),
            ("https://example.com/f15-out", "Outside"),
        ] {
            conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
                 VALUES(?1,?2,'s','body','Src','world','en',100,10,1,1,0,1)",
                rusqlite::params![url, title],
            )
            .unwrap();
            ids.push(conn.last_insert_rowid());
        }
        // The visit holds the first three only.
        conn.execute(
            "INSERT INTO feed_visit(singleton,ids,created) VALUES(1,?1,1)",
            rusqlite::params![serde_json::to_string(&ids[..3]).unwrap()],
        )
        .unwrap();
        // The middle story is read at its current revision: skipped.
        conn.execute(
            "INSERT INTO reads(story_id,revision,last_at) VALUES(?1,1,1)",
            [ids[1]],
        )
        .unwrap();
        ids
    };
    let page = req(&srv.base, "GET", &format!("/story/{}", ids[0]), &[], None).unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains(&format!("/story/{}", ids[2])),
        "the link points at the next unread story"
    );
    assert!(page.body.contains("Read next:"), "the link is labelled");
    let last = req(&srv.base, "GET", &format!("/story/{}", ids[2]), &[], None).unwrap();
    assert!(
        !last.body.contains("Read next:"),
        "the last story in the visit has no next"
    );
    let outside = req(&srv.base, "GET", &format!("/story/{}", ids[3]), &[], None).unwrap();
    assert!(
        !outside.body.contains("Read next:"),
        "a story outside the visit gets no link"
    );
    // S06: opening stories never recomposes the frozen visit.
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    let after: String = conn
        .query_row("SELECT ids FROM feed_visit WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<i64>>(&after).unwrap(),
        ids[..3].to_vec()
    );
}

#[test]
fn http_story_byline_carries_reading_time() {
    // F16: the byline carries the honest estimate for real stories and
    // nothing for thin ones.
    let srv = start();
    let (long_id, short_id) = {
        let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
        let long = "word ".repeat(400);
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f16-long','Long read','s',?1,'Src','world','en',100,10,1,1,0,1)",
            rusqlite::params![long],
        )
        .unwrap();
        let long_id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES('https://example.com/f16-short','Short note','s','A short publisher description of the item.','Src','world','en',99,9,1,1,0,1)",
            [],
        )
        .unwrap();
        let short_id: i64 = conn.last_insert_rowid();
        (long_id, short_id)
    };
    let page = req(&srv.base, "GET", &format!("/story/{long_id}"), &[], None).unwrap();
    assert!(
        page.body.contains("<span>2 min</span>"),
        "400 words read as 2 minutes"
    );
    let short = req(&srv.base, "GET", &format!("/story/{short_id}"), &[], None).unwrap();
    assert!(
        !short.body.contains(" min</span>"),
        "thin stories carry no estimate"
    );
}

/// Read just the status line of a response (up to the first CRLF).
fn status_line(mut s: TcpStream) -> String {
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut buf = Vec::new();
    let mut b = [0u8; 128];
    loop {
        match s.read(&mut b) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buf.extend_from_slice(&b[..n]);
                if buf.windows(2).any(|w| w == b"\r\n") {
                    break;
                }
            }
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

#[test]
fn http_concurrent_requests_are_served_and_intake_is_capped() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    // Mixed concurrent load: reads and an idempotent write share the
    // thread-per-connection intake and the WAL; every request must finish.
    let base = srv.base.clone();
    let mut handles = Vec::new();
    for _ in 0..8 {
        let base = base.clone();
        handles.push(std::thread::spawn(move || {
            req(&base, "GET", "/feed", &[], None).unwrap().status
        }));
    }
    for _ in 0..4 {
        let base = base.clone();
        handles.push(std::thread::spawn(move || {
            req(
                &base,
                "POST",
                "/api/save",
                &[("Origin", &base)],
                Some(&format!(r#"{{"story_id":{id}}}"#)),
            )
            .unwrap()
            .status
        }));
    }
    for h in handles {
        assert_eq!(h.join().unwrap(), 200, "concurrent requests are served");
    }
    // Intake cap: connections holding a partial request line keep their
    // handler busy (the bounded read waits), so once the connection slots
    // are exhausted a new full request is shed with 503 instead of spawning
    // unbounded threads. The loop finds the cap whatever its size.
    let port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    let mut held = Vec::new();
    let mut saw_cap = false;
    for _ in 0..120 {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        // Partial request line: no newline yet, the handler blocks on read.
        s.write_all(b"GET ").unwrap();
        held.push(s);
        std::thread::sleep(Duration::from_millis(5));
        let mut probe = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = probe.write_all(
            format!("GET /feed HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        );
        let status = status_line(probe);
        if status.starts_with("HTTP/1.1 503") {
            saw_cap = true;
            break;
        }
        assert!(
            status.starts_with("HTTP/1.1 2"),
            "under-cap probe is served, not refused: {status}"
        );
    }
    assert!(
        saw_cap,
        "the connection cap sheds over-cap requests with 503"
    );
}

/// T54/F22: the overload 503 is not a bare status line; it carries the
/// full security header set (CSP with frame-ancestors 'none', nosniff,
/// no-referrer) like every served response. Status and body are unchanged.
#[test]
fn http_overload_503_carries_security_headers() {
    let srv = start();
    let port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    // Hold partial connections until the intake cap sheds a probe with 503,
    // then read the whole shed response, headers included.
    let mut held = Vec::new();
    let mut saw_cap = false;
    for _ in 0..120 {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        // Partial request line: no newline yet, the handler blocks on read.
        s.write_all(b"GET ").unwrap();
        held.push(s);
        std::thread::sleep(Duration::from_millis(5));
        let mut probe = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = probe.write_all(
            format!("GET /feed HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        );
        probe
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut buf = Vec::new();
        let mut b = [0u8; 256];
        loop {
            match probe.read(&mut b) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    buf.extend_from_slice(&b[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
            }
        }
        let resp = String::from_utf8_lossy(&buf).into_owned();
        if resp.starts_with("HTTP/1.1 503") {
            assert!(
                resp.contains("Content-Security-Policy: default-src 'self'"),
                "CSP on the 503: {resp}"
            );
            assert!(
                resp.contains("frame-ancestors 'none'"),
                "frame-ancestors: {resp}"
            );
            assert!(
                resp.contains("X-Content-Type-Options: nosniff"),
                "nosniff: {resp}"
            );
            assert!(
                resp.contains("Referrer-Policy: no-referrer"),
                "no-referrer: {resp}"
            );
            saw_cap = true;
            break;
        }
        assert!(
            resp.starts_with("HTTP/1.1 2"),
            "under-cap probe is served, not refused: {resp}"
        );
    }
    assert!(
        saw_cap,
        "the connection cap sheds over-cap requests with 503"
    );
}

#[test]
fn http_head_requests_answer_headers_without_a_body() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    // HEAD answers the same status and Content-Length as GET but carries no
    // body (RFC: caches and link checkers rely on this).
    for path in [
        "/feed".to_string(),
        format!("/story/{id}"),
        "/assets/ui.css".to_string(),
    ] {
        let head = req(&srv.base, "HEAD", &path, &[], None).unwrap();
        assert_eq!(head.status, 200, "{path}: {}", head.body);
        assert!(head.body.is_empty(), "{path}: HEAD must not carry a body");
        assert!(
            head.headers.to_lowercase().contains("content-length:"),
            "{path}: HEAD keeps Content-Length"
        );
    }
    // Sanity: the same paths do carry a body over GET, so HEAD is not
    // silently empty because the routes are broken.
    assert_ne!(req(&srv.base, "GET", "/feed", &[], None).unwrap().body, "");
}

#[test]
fn http_error_paths_are_honest() {
    let srv = start();
    let port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    // Unknown GET route: 404 with the not-found page.
    let nf = req(&srv.base, "GET", "/definitely-not-a-route", &[], None).unwrap();
    assert_eq!(nf.status, 404);
    assert!(nf.body.contains("Not found"), "404 page: {}", nf.body);
    // Unknown POST route: 404 JSON.
    let nf = req(
        &srv.base,
        "POST",
        "/api/definitely-not",
        &[("Origin", &srv.base)],
        Some("{}"),
    )
    .unwrap();
    assert_eq!(nf.status, 404, "unknown API route: {}", nf.body);
    assert!(nf.body.contains("not found"), "{}", nf.body);
    // A method that is neither read nor mutate: 405, not a crash.
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let _ = s.write_all(b"PUT /feed HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    let status = status_line(s);
    assert!(
        status.starts_with("HTTP/1.1 405"),
        "PUT is refused: {status}"
    );
    // Garbage at the TCP level: 400, not a crash or a hang.
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let _ = s.write_all(b"\r\n\r\n");
    let status = status_line(s);
    assert!(
        status.starts_with("HTTP/1.1 400"),
        "garbage is refused: {status}"
    );
}

/// First private, non-loopback IPv4 we could bind a test server to, so the
/// peer address is genuinely off-loopback. Prefers a physical interface over
/// a docker/bridge address. Returns None when there is none.
fn private_ipv4() -> Option<String> {
    let out = std::process::Command::new("ip")
        .args(["-4", "-o", "addr", "show", "scope", "global"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut fallback = None;
    for line in text.lines() {
        // "N: iface  inet  a.b.c.d/prefix brd ... scope global ..."
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 4 {
            continue;
        }
        let iface = cols[1];
        let ip = cols[3].split('/').next().unwrap_or("");
        let oct: Vec<&str> = ip.split('.').collect();
        if oct.len() != 4 {
            continue;
        }
        let private = oct[0] == "10"
            || oct[0] == "192" && oct[1] == "168"
            || oct[0] == "172" && (16..=31).contains(&oct[1].parse::<u8>().unwrap_or(0));
        if !private {
            continue;
        }
        if iface.starts_with("docker")
            || iface.starts_with("br-")
            || iface.starts_with("virbr")
            || iface.starts_with("veth")
        {
            fallback.get_or_insert(ip.to_string());
            continue;
        }
        return Some(ip.to_string());
    }
    fallback
}

/// Raw request against a non-loopback bind (`req()` is loopback-only).
fn lan_req(lan: &str, port: u16, method: &str, path: &str, cookie: Option<&str>) -> Resp {
    let mut s = TcpStream::connect((lan, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head =
        format!("{method} {path} HTTP/1.1\r\nHost: {lan}:{port}\r\nConnection: close\r\n");
    if let Some(c) = cookie {
        let _ = write!(head, "Cookie: rainbow_pair={c}\r\n");
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (h, b) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status: u16 = h
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Resp {
        status,
        headers: h.to_string(),
        body: b.to_string(),
    }
}

/// Redeem a pairing code against a non-loopback bind and return the session
/// token from the Set-Cookie header.
fn redeem_pairing_cookie(lan: &str, port: u16, code: &str) -> String {
    let body = format!(r#"{{"code":"{code}"}}"#);
    let mut s = TcpStream::connect((lan, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = s.write_all(
        format!(
            "POST /api/pair HTTP/1.1\r\nHost: {lan}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    String::from_utf8_lossy(&raw)
        .lines()
        .find_map(|l| {
            l.strip_prefix("set-cookie: rainbow_pair=")
                .or_else(|| l.strip_prefix("Set-Cookie: rainbow_pair="))
        })
        .and_then(|v| v.split(';').next())
        .map(str::to_string)
        .expect("session cookie")
}

#[test]
fn http_media_requires_pairing_from_a_non_local_peer() {
    // The LAN scenario: a phone on the private network reaches /media/ only
    // with a paired session cookie. Every other HTTP test connects over
    // loopback, where the peer check is bypassed by design, so this binds the
    // server to a private non-loopback address and the peer really is
    // off-loopback. Skips when there is no private IPv4 or ffmpeg is absent
    // (media import re-encodes).
    let has_ffmpeg = std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("ffmpeg"))
            .any(|p| p.is_file())
    });
    if !has_ffmpeg {
        eprintln!("skip: ffmpeg not on PATH");
        return;
    }
    let Some(lan) = private_ipv4() else {
        eprintln!("skip: no private IPv4 to bind");
        return;
    };
    let home = std::env::temp_dir().join(format!(
        "rainbow-http-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    // Seed one story and import a licensed still to serve.
    let id = {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://fixture.example/lan-media','Fixture story for LAN media','Fixture Wire','A fixture story long enough for the media pipeline to attach its own project-owned media.','world',1,5,1)",
            [],
        )
        .unwrap();
        let id: i64 = conn
            .query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
            .unwrap();
        id
    };
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/media/still.png")
        .to_str()
        .unwrap()
        .to_string();
    let imp = run(
        &home,
        &[
            "media",
            "import",
            &id.to_string(),
            &fixture,
            "Fixture still, project-owned",
            "Project-owned lunar sample fixture",
        ],
    );
    assert!(imp.contains("800x450"), "still re-encoded: {imp}");
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["serve", &format!("{lan}:{port}")])
        .env("RAINBOW_HOME", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve on LAN");
    let srv = Server {
        child,
        base: format!("http://{lan}:{port}"),
        home: home.clone(),
    };
    // Wait until it answers.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if TcpStream::connect((lan.as_str(), port)).is_ok() {
            break;
        }
        assert!(Instant::now() < deadline, "LAN server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    // Without a cookie, an off-loopback peer is refused.
    let no = lan_req(&lan, port, "GET", "/media/1", None);
    assert_eq!(
        no.status, 403,
        "off-loopback media without pairing: {}",
        no.body
    );
    // Pair from the CLI, redeem the code for a session cookie.
    let out = run(&home, &["pair", "phone"]);
    let code = out.split_whitespace().nth(3).expect("pair code: {out}");
    let cookie = redeem_pairing_cookie(&lan, port, code);
    // With the cookie, the same off-loopback peer is served.
    let yes = lan_req(&lan, port, "GET", "/media/1", Some(&cookie));
    assert_eq!(yes.status, 200, "paired off-loopback media: {}", yes.body);
    drop(srv);
}

#[test]
fn cli_operator_commands_report_honestly() {
    // The operator's first-response commands. On a fresh home, doctor must
    // report the real shape (counts, extractive only), health must report
    // the telemetry lines honestly, and validate must accept the config
    // init writes; an unknown key must be named and exit non-zero from
    // validate while doctor keeps working and just flags it.
    let home = std::env::temp_dir().join(format!(
        "rainbow-cli-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    // init seeds the welcome pack, so the counts are whatever it made; the
    // shape lines are what must stay honest.
    let doc = run(&home, &["doctor"]);
    assert!(
        doc.contains("stories=") && doc.contains("sources="),
        "{doc}"
    );
    assert!(doc.contains("schema_version="), "{doc}");
    assert!(
        doc.contains("scheduler=on interval_secs=600 visit_refresh_secs=0"),
        "default scheduler shape: {doc}"
    );
    assert!(
        doc.contains("model_tasks=none (extractive)"),
        "no model configured: {doc}"
    );
    assert!(doc.contains("disk_free_mb="), "{doc}");
    assert!(doc.contains("ok:"), "{doc}");
    let val = run(&home, &["validate"]);
    assert!(val.contains("config valid"), "{val}");
    // health: the telemetry the scheduler also logs. A fresh home has no
    // backups and no model; the exit convention is pinned by invariant -
    // an [error] line means a non-zero exit, warnings alone stay 0.
    let hel_out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["health"])
        .env("RAINBOW_HOME", &home)
        .output()
        .expect("run health");
    let hel = String::from_utf8_lossy(&hel_out.stdout).into_owned();
    assert!(hel.contains("rainbow health @"), "{hel}");
    assert!(
        hel.contains("stories=") && hel.contains("sources_healthy="),
        "{hel}"
    );
    assert!(
        hel.contains("jobs queued=") && hel.contains("disk_free_mb="),
        "{hel}"
    );
    assert!(hel.contains("newest_backup=never"), "no backup yet: {hel}");
    assert!(hel.contains("model_endpoint=not-configured"), "{hel}");
    assert!(
        hel.contains("issues"),
        "health ends with its issue verdict: {hel}"
    );
    if hel.contains("[error]") {
        assert!(!hel_out.status.success(), "an error means non-zero exit");
    }
    // An unknown key: validate refuses with exit 2 and names it; doctor
    // still answers but flags it.
    let cfg = home.join("config.toml");
    let mut text = std::fs::read_to_string(&cfg).unwrap();
    text.push_str("\nbogus.key = \"1\"\n");
    std::fs::write(&cfg, text).unwrap();
    let bad = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["validate"])
        .env("RAINBOW_HOME", &home)
        .output()
        .expect("run validate");
    assert!(!bad.status.success(), "unknown key must fail validate");
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(
        err.contains("unknown config key") && err.contains("bogus.key"),
        "the key is named: {err}"
    );
    let doc2 = run(&home, &["doctor"]);
    assert!(
        doc2.contains("config_unknown=") && doc2.contains("bogus.key"),
        "doctor flags it without failing: {doc2}"
    );
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn cli_media_import_refuses_private_and_metadata_urls() {
    // The media import URL path must pass the same SSRF guard as sources:
    // loopback, private, link-local (cloud metadata) and CGNAT targets are
    // refused before any download. Literal IPs, so no DNS is involved: the
    // loop is hermetic even offline.
    let home = std::env::temp_dir().join(format!(
        "rainbow-cli-media-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    for url in [
        "http://127.0.0.1:9/x.png",
        "http://192.168.1.1/x.png",
        "http://10.0.0.1/x.png",
        "http://169.254.169.254/latest/meta-data/x.png",
        "http://100.64.0.1/x.png",
    ] {
        // Five args so the usage gate never interferes: this loop pins the
        // SSRF guard alone, not the arg-count contract.
        let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
            .args(["media", "import", "1", url, "Fixture credit"])
            .env("RAINBOW_HOME", &home)
            .output()
            .expect("run media import");
        assert!(
            !out.status.success(),
            "{url} must be refused before any download"
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("media URL refused"),
            "{url} refused by the guard, not a fetch fault: {err}"
        );
    }
    // The usage line documents [credit] [alt] as optional, so a three-arg
    // import (no credit) must work, not hit the usage gate. Local fixture,
    // re-encoded like x02; needs ffmpeg.
    let has_ffmpeg = std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("ffmpeg"))
            .any(|p| p.is_file())
    });
    if has_ffmpeg {
        let id: i64 = {
            let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
            conn.execute(
                "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://fixture.example/no-credit','Fixture story without credit','Fixture Wire','A fixture story long enough for the media pipeline to attach its own project-owned media.','world',1,5,1)",
                [],
            )
            .unwrap();
            conn.query_row("SELECT MAX(id) FROM stories", [], |r| r.get(0))
                .unwrap()
        };
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/media/still.png")
            .to_str()
            .unwrap()
            .to_string();
        let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
            .args(["media", "import", &id.to_string(), &fixture])
            .env("RAINBOW_HOME", &home)
            .output()
            .expect("run media import");
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success() && stdout.contains("800x450"),
            "three-arg import works: {stdout} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn serve_warns_about_unknown_config_keys_at_startup() {
    // Honest startup: an unknown config key is a typo that silently
    // disables the owner's intent, so serve must name it in the journal -
    // without taking the feed down - and a clean config must warn about
    // nothing.
    let home = std::env::temp_dir().join(format!(
        "rainbow-warn-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let spawn_journal = |config: &str, err_name: &str| -> String {
        std::fs::write(home.join("config.toml"), config).unwrap();
        let port = free_port();
        let err_path = home.join(err_name);
        let err_file = std::fs::File::create(&err_path).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_rainbow"))
            .args(["serve", &format!("127.0.0.1:{port}")])
            .env("RAINBOW_HOME", &home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(err_file))
            .spawn()
            .expect("spawn serve");
        let base = format!("http://127.0.0.1:{port}");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if req(&base, "GET", "/healthz", &[], None).is_ok() {
                break;
            }
            assert!(Instant::now() < deadline, "server did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
        std::fs::read_to_string(&err_path).unwrap_or_default()
    };
    // A typo in the config is named, and the feed still serves (healthz
    // answered above).
    let mut good = std::fs::read_to_string(home.join("config.toml")).unwrap();
    good.push_str("\nbogus.key = \"1\"\n");
    let err = spawn_journal(&good, "stderr-bad.log");
    assert!(
        err.contains("unknown config key") && err.contains("bogus.key"),
        "the typo is named in the journal: {err}"
    );
    // The same config without the typo warns about nothing.
    good = good.replace("\nbogus.key = \"1\"\n", "");
    let err = spawn_journal(&good, "stderr-clean.log");
    assert!(
        !err.contains("unknown config key"),
        "a clean config warns about nothing: {err}"
    );
    std::fs::remove_dir_all(&home).ok();
}

/// T48/F4: the lexical search fallback ranks the FULL store, so a
/// significance-0 hit survives even when enough substantive stories exist
/// for `feed_order` to drop it from the display pool. (The card named
/// tests/router.rs; the /search route only runs end-to-end over a real
/// socket, so the pin lives in the http harness.)
#[test]
fn search_fallback_keeps_significance_zero_hits() {
    let srv = start();
    let db = srv.home.join("rainbow.sqlite3");
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        // Six substantive stories: the display pool now drops
        // significance-0 filler, so only the full-store fallback can
        // surface the quiet hit. Direct SQL inserts stay out of
        // stories_fts, forcing the lexical fallback path.
        for i in 0..6 {
            conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
                 VALUES(?1,?2,'','substantive body text for the cap','T','world','en',1,40,1,1,0)",
                rusqlite::params![
                    format!("https://8.8.8.8/t{i}"),
                    format!("Substantive {i}")
                ],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
             VALUES('https://8.8.8.8/zero','Quiet quokka report','','The quokka survey was published and archived','T','world','en',1,0,1,1,0)",
            [],
        )
        .unwrap();
    }
    let res = req(&srv.base, "GET", "/search?q=quokka", &[], None).unwrap();
    assert_eq!(res.status, 200);
    assert!(
        res.body.contains("Quiet quokka report"),
        "the significance-0 story survives the lexical fallback"
    );
}

/// T72: a scheduled ingest tick (no URLs) ends with the retention prune, so
/// old-dated items respect the window, and it reports honest
/// new/revised/unchanged counts instead of "all stored". The source points
/// at loopback, which the SSRF guard refuses before any network, so the
/// tick runs the full apply+prune path hermetically; a manual
/// `ingest <url>` must NOT prune. The count semantics themselves are
/// pinned by the unit test on `insert_story`'s `StoryWrite`.
#[test]
fn t72_scheduled_ingest_prunes_old_story_but_manual_does_not() {
    let home = |tag: &str| {
        let dir = std::env::temp_dir().join(format!(
            "rainbow-t72-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // init seeds the schema + fixture corpus and writes the default
        // config (retention.story_days = 30).
        run(&dir, &["init"]);
        dir
    };
    let seed_old_story = |dir: &PathBuf, now: i64| {
        let conn = rusqlite::Connection::open(dir.join("rainbow.sqlite3")).unwrap();
        // A 60-day-old story: outside the 30-day window.
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created) \
             VALUES('https://old.example/t72','T72 old','old','old story body with enough words to matter','Wire','world','en',?1,5,1,1,0,?1)",
            rusqlite::params![now - 60 * 86_400],
        )
        .unwrap();
    };
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap_or(i64::MAX);

    // Scheduled tick: source fetch is SSRF-refused (no network), then the
    // prune runs and the counts are honest zeros.
    let sched = home("sched");
    seed_old_story(&sched, now);
    {
        let conn = rusqlite::Connection::open(sched.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO sources(name,url,topic) VALUES('T72 blocked','http://127.0.0.1:1/feed.xml','world')",
            [],
        )
        .unwrap();
    }
    let out = run(&sched, &["ingest"]);
    assert!(
        out.contains("Ingest complete: 0 new, 0 revised, 0 unchanged"),
        "scheduled tick reports honest counts: {out}"
    );
    let conn = rusqlite::Connection::open(sched.join("rainbow.sqlite3")).unwrap();
    let old: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories WHERE url='https://old.example/t72'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old, 0, "the 60-day-old story is pruned on the due tick");
    let last: String = conn
        .query_row(
            "SELECT value FROM maintenance WHERE key='last_auto_prune'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        last.parse::<i64>().is_ok(),
        "the tick recorded last_auto_prune: {last:?}"
    );
    drop(conn);
    std::fs::remove_dir_all(&sched).unwrap();

    // Manual tick with a URL: the SSRF guard refuses it too, but no prune
    // runs, so the old story survives even though a prune would be due.
    let manual = home("manual");
    seed_old_story(&manual, now);
    let out = run(&manual, &["ingest", "http://127.0.0.1:1/feed.xml"]);
    assert!(
        out.contains("Ingest complete: 0 new, 0 revised, 0 unchanged"),
        "manual tick reports counts: {out}"
    );
    let conn = rusqlite::Connection::open(manual.join("rainbow.sqlite3")).unwrap();
    let old: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories WHERE url='https://old.example/t72'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old, 1, "a manual ingest <url> does not prune the old story");
    let last: Option<String> = conn
        .query_row(
            "SELECT value FROM maintenance WHERE key='last_auto_prune'",
            [],
            |r| r.get(0),
        )
        .ok();
    assert!(
        last.is_none(),
        "a manual tick records no last_auto_prune: {last:?}"
    );
    drop(conn);
    std::fs::remove_dir_all(&manual).unwrap();
}

#[test]
fn cli_backup_drill_includes_uncheckpointed_wal_commits() {
    // T75/F2, companion to T46: `rainbow backup` + `rainbow drill` must
    // fold in committed frames that live only in the -wal file. A writer
    // with wal_autocheckpoint=0 holds WAL-only commits (the story and its
    // referenced asset) while the backup runs; the archive must carry the
    // WAL-only story in its count and the asset sidecar the paired bytes.
    let home = std::env::temp_dir().join(format!(
        "rainbow-t75-wal-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(home.join("assets")).unwrap();
    run(&home, &["init"]);
    let db = home.join("rainbow.sqlite3");
    let base_count: i64 = {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
            .unwrap()
    };
    // A separate writer with autocheckpoint off: its commits stay in the
    // -wal file and never reach the main DB file, and the connection is
    // held open across the whole backup+drill.
    let writer = rusqlite::Connection::open(&db).unwrap();
    writer
        .execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
        .unwrap();
    writer
        .execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created) \
             VALUES('https://wal.example/t75','WAL-only story','summary for the wal-only story','body text long enough for a feed card in the backup drill check','Wal Wire','world','en',1,5,1,1,0,1)",
            [],
        )
        .unwrap();
    let wal_story: i64 = writer
        .query_row(
            "SELECT id FROM stories WHERE url='https://wal.example/t75'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    writer
        .execute(
            "INSERT INTO assets(story_id,kind,path,width,height,credit,origin_url,licensed,created) VALUES(?1,'still','t75-still.jpg',800,450,'credit','',1,1)",
            rusqlite::params![wal_story],
        )
        .unwrap();
    std::fs::write(home.join("assets/t75-still.jpg"), b"t75jpegdata").unwrap();
    // The uncheckpointed state: a non-empty -wal file exists next to the
    // main DB while the writer holds it open.
    let wal = home.join("rainbow.sqlite3-wal");
    assert!(wal.exists(), "the writer left a WAL file");
    assert!(
        std::fs::metadata(&wal).unwrap().len() > 0,
        "the WAL file is not empty"
    );

    let backup = home.join("backup.sqlite3");
    let out = run(&home, &["backup", backup.to_str().unwrap()]);
    assert!(out.contains("(verified, 1 asset(s))"), "{out}");
    assert_eq!(
        std::fs::read(home.join("backup.assets/t75-still.jpg")).unwrap(),
        b"t75jpegdata",
        "the backup sidecar carries the paired asset bytes"
    );
    let drill = run(&home, &["drill", backup.to_str().unwrap()]);
    assert!(
        drill.contains(&format!("kept {} stories", base_count + 1)),
        "the drill restored the WAL-only story too: {drill}"
    );
    assert!(drill.contains("1 assets"), "{drill}");
    drop(writer);
    let _ = std::fs::remove_dir_all(&home);
}

/// T76: every /api/ response carries a normalized X-Rainbow-Route label
/// (numeric segments folded to {id}); non-API routes carry nothing, and a
/// story id never leaks into the header.
#[test]
fn api_routes_carry_route_header() {
    let srv = start();
    // Plain GET route.
    let res = req(&srv.base, "GET", "/api/saved", &[], None).unwrap();
    assert_eq!(res.status, 200);
    assert!(
        res.headers.contains("x-rainbow-route: /api/saved\r\n"),
        "api/saved has no route header: {}",
        res.headers
    );
    // Parameterized route: the label, not the raw id.
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    let res = req(&srv.base, "GET", &format!("/api/story/{id}"), &[], None).unwrap();
    assert_eq!(res.status, 200);
    assert!(
        res.headers.contains("x-rainbow-route: /api/story/{id}\r\n"),
        "parameterized api route has no label: {}",
        res.headers
    );
    assert!(
        !res.headers.contains(&format!("/api/story/{id}\r\n")),
        "raw story id leaked into the route header"
    );
    // POST routes carry it too.
    let res = req(
        &srv.base,
        "POST",
        "/api/save",
        &[],
        Some(&format!("{{\"story_id\":{id}}}")),
    )
    .unwrap();
    assert_eq!(res.status, 200);
    assert!(
        res.headers.contains("x-rainbow-route: /api/save\r\n"),
        "POST api route has no route header: {}",
        res.headers
    );
    // Even an unknown /api/ path gets the label on its 404.
    let res = req(&srv.base, "GET", "/api/nope", &[], None).unwrap();
    assert_eq!(res.status, 404);
    assert!(
        res.headers.contains("x-rainbow-route: /api/nope\r\n"),
        "api 404 has no route header: {}",
        res.headers
    );
    // Non-API routes carry nothing.
    let res = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert!(
        !res.headers.contains("x-rainbow-route"),
        "html routes carry no route header"
    );
}

/// T76: `rainbow doctor --json` prints the same health fields the text
/// lines report, as one JSON object for health scripts — no reading data,
/// titles or personal details.
#[test]
fn doctor_json_reports_machine_readable_health() {
    let home = std::env::temp_dir().join(format!(
        "rainbow-doctor-json-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    run(&home, &["init"]);
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow"))
        .args(["doctor", "--json"])
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run rainbow doctor --json");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Strict: the whole stdout must be the JSON object.
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)
        .expect("doctor --json stdout is exactly one JSON object");
    assert!(v.is_object());
    for key in [
        "db",
        "stories",
        "sources",
        "fts5",
        "schema_version",
        "sources_healthy",
        "sources_errors",
        "scheduler",
        "scheduler_interval_secs",
        "visit_refresh_secs",
        "model_tasks",
        "config_unknown",
        "disk_free_mb",
    ] {
        assert!(v.get(key).is_some(), "missing field {key}");
    }
    assert!(
        v["stories"].as_i64().unwrap_or(0) > 0,
        "fixture stories counted"
    );
    assert!(
        !v["fts5"].as_str().unwrap_or("").is_empty(),
        "sqlite version present"
    );
    assert_eq!(v["scheduler"].as_str().unwrap_or(""), "on");
    assert_eq!(v["scheduler_interval_secs"].as_i64().unwrap_or(0), 600);
    assert_eq!(v["visit_refresh_secs"].as_i64().unwrap_or(0), 0);
    assert!(
        v["model_tasks"].as_array().unwrap_or(&vec![]).is_empty(),
        "no model configured: extractive only"
    );
    assert!(
        v["config_unknown"].as_array().unwrap_or(&vec![]).is_empty(),
        "init writes a valid config"
    );
    assert!(v["disk_free_mb"].as_i64().unwrap_or(-1) >= 0);
    let _ = std::fs::remove_dir_all(&home);
}

/// T78: with `feature.gravity` on, the sealed visit separates the grave
/// and light stories and the moved stories' pages explain the move in
/// `why()`; with the flag off the order is the baseline and no explanation
/// appears anywhere.
#[test]
fn t78_gravity_flag_orders_feed_and_explains_moves() {
    // ids 9001-9003, all significance 50 (they lead the fixture corpus)
    // and the same published: the id-DESC baseline order is
    // 9003(grave), 9002(light), 9001(neutral) — a grave-light adjacency
    // the pass must break by moving the light story below the neutral.
    let seed = |home: &std::path::Path| {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        let rows = [
            (9001, "Harvest report: grain yields above forecast, revised"),
            (9002, "River festival draws record crowds in the valley"),
            (9003, "Earthquake death toll climbs past 1,200"),
        ];
        for (id, title) in rows {
            conn.execute(
                "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
                 VALUES(?1,?2,?3,'t78 fixture deck','t78 fixture body long enough for a feed card','Fixture Wire (synthetic)','world','en',1735600000,50,1,1,0)",
                rusqlite::params![id, format!("https://t78.example/{id}"), title],
            )
            .unwrap();
        }
    };
    let card_ids = |html: &str| -> Vec<i64> {
        let mut out = Vec::new();
        let mut rest = html;
        while let Some(pos) = rest.find("id=\"story-") {
            let after = &rest[pos + "id=\"story-".len()..];
            let end = after.find('"').unwrap_or(after.len());
            if let Ok(id) = after[..end].parse::<i64>() {
                out.push(id);
            }
            rest = &after[end..];
        }
        out
    };
    // Flag on.
    let srv = start();
    seed(&srv.home);
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\ngravity = \"on\"\n"),
    )
    .unwrap();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let ids = card_ids(&feed);
    assert_eq!(
        &ids[..3],
        &[9003, 9001, 9002],
        "the light story moved below the neutral, away from the grave one"
    );
    let topic_feed = req(&srv.base, "GET", "/feed?topic=world", &[], None)
        .unwrap()
        .body;
    let tids = card_ids(&topic_feed);
    assert_eq!(
        &tids[..3],
        &[9003, 9001, 9002],
        "the topic page keeps the feed's gravity order"
    );
    let moved = req(&srv.base, "GET", "/story/9002", &[], None)
        .unwrap()
        .body;
    assert!(
        moved.contains("Moved down one place so it would not follow a report of deaths."),
        "the moved light story explains its move"
    );
    let up = req(&srv.base, "GET", "/story/9001", &[], None)
        .unwrap()
        .body;
    assert!(
        up.contains("Moved up one place so grave and light news would not sit beside each other."),
        "the story that filled the gap explains its move"
    );
    let still = req(&srv.base, "GET", "/story/9003", &[], None)
        .unwrap()
        .body;
    assert!(
        !still.contains("Moved "),
        "the grave story did not move and carries no sentence"
    );
    drop(srv);
    // Flag off: baseline order, no sentences.
    let srv2 = start();
    seed(&srv2.home);
    let feed2 = req(&srv2.base, "GET", "/feed", &[], None).unwrap().body;
    let ids2 = card_ids(&feed2);
    assert_eq!(&ids2[..3], &[9003, 9002, 9001], "baseline id-DESC order");
    let topic_feed2 = req(&srv2.base, "GET", "/feed?topic=world", &[], None)
        .unwrap()
        .body;
    let tids2 = card_ids(&topic_feed2);
    assert_eq!(
        &tids2[..3],
        &[9003, 9002, 9001],
        "topic page baseline order"
    );
    let plain = req(&srv2.base, "GET", "/story/9002", &[], None)
        .unwrap()
        .body;
    assert!(
        !plain.contains("Moved "),
        "flag off: no explanation anywhere"
    );
    drop(srv2);
}

/// T82: with `feature.voices` on, `/api/story/{id}` carries a structured
/// voices map plus a top-level mixed voice so clients can tell publisher
/// text from generated text; the text content is unchanged. With the flag
/// off the shape is exactly the legacy one (no voices/voice keys).
#[test]
fn t82_voices_metadata_in_story_api() {
    let seed = |home: &std::path::Path| {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
             VALUES(9101,'https://t82.example/1','T82 harvest story','A stored summary.','t82 fixture body','Fixture Wire (synthetic)','world','en',1735600000,50,1,1,0)",
            [],
        )
        .unwrap();
    };
    // Flag on.
    let srv = start();
    seed(&srv.home);
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\nvoices = \"on\"\n"),
    )
    .unwrap();
    let api = req(&srv.base, "GET", "/api/story/9101", &[], None)
        .unwrap()
        .body;
    let d: serde_json::Value = serde_json::from_str(&api).unwrap();
    assert_eq!(
        d["voice"],
        serde_json::json!("mixed"),
        "top-level mixed voice"
    );
    let voices = d["voices"].as_object().expect("voices map present");
    for field in ["title", "paragraphs", "quotes"] {
        assert_eq!(
            voices[field],
            serde_json::json!("source"),
            "{field} is source"
        );
    }
    for field in [
        "summary",
        "gist",
        "comparison",
        "timeline",
        "figures",
        "why",
        "answer",
    ] {
        assert_eq!(
            voices[field],
            serde_json::json!("system"),
            "{field} is system"
        );
    }
    // No text content changed: the legacy fields are intact.
    assert_eq!(d["title"], serde_json::json!("T82 harvest story"));
    assert_eq!(d["source"], serde_json::json!("Fixture Wire (synthetic)"));
    drop(srv);
    // Flag off: legacy shape, no voices/voice keys.
    let srv2 = start();
    seed(&srv2.home);
    let api2 = req(&srv2.base, "GET", "/api/story/9101", &[], None)
        .unwrap()
        .body;
    let d2: serde_json::Value = serde_json::from_str(&api2).unwrap();
    assert!(d2.get("voices").is_none(), "flag off adds no voices map");
    assert!(
        d2.get("voice").is_none(),
        "flag off adds no top-level voice"
    );
    assert_eq!(d2["title"], serde_json::json!("T82 harvest story"));
    drop(srv2);
}

/// T86: with `feature.ask_questions` on, `/api/story/{id}` carries
/// suggested questions built deterministically from the stored text: one
/// from the top numeric figure, one from the first verbatim quote, and the
/// uncertainty question only when the text carries a marker. Each is
/// capped at 120 chars. With the flag off the key is absent, and a story
/// with no figures/quotes/markers yields an empty list (never invented).
#[test]
fn t86_suggested_questions_from_story_gaps() {
    let seed_rich = |home: &std::path::Path| {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            r#"INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected)
               VALUES(9102,'https://t86.example/1','T86 harvest story','A stored summary.','Harvest yields rose 12 percent to 4.5 million tons, the ministry said. "The harvest is the best we have seen in a decade," the minister told reporters at a news conference this week. The outcome may still change.','Fixture Wire (synthetic)','world','en',1735600000,50,1,1,0)"#,
            [],
        )
        .unwrap();
    };
    let seed_plain = |home: &std::path::Path| {
        let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
        conn.execute(
            "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
             VALUES(9103,'https://t86.example/2','T86 plain story','A stored summary.','The council met on Tuesday and approved the budget without debate.','Fixture Wire (synthetic)','world','en',1735600000,50,1,1,0)",
            [],
        )
        .unwrap();
    };
    // Flag on, rich story: three suggested questions, each <= 120 chars.
    let srv = start();
    seed_rich(&srv.home);
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\nask_questions = \"on\"\n"),
    )
    .unwrap();
    let api = req(&srv.base, "GET", "/api/story/9102", &[], None)
        .unwrap()
        .body;
    let d: serde_json::Value = serde_json::from_str(&api).unwrap();
    let sq = d["suggested_questions"]
        .as_array()
        .expect("suggested_questions present");
    assert_eq!(sq.len(), 3, "figure + quote + uncertainty: {sq:?}");
    for q in sq {
        let s = q.as_str().unwrap();
        assert!(s.chars().count() <= 120, "question capped: {s}");
    }
    assert!(
        sq.iter()
            .any(|q| q.as_str().unwrap().contains("12 percent")),
        "a question from the top figure: {sq:?}"
    );
    assert!(
        sq.iter()
            .any(|q| q.as_str().unwrap() == "What is still not known?"),
        "the uncertainty question: {sq:?}"
    );
    drop(srv);
    // Flag off: the key is absent (backward compatible).
    let srv2 = start();
    seed_rich(&srv2.home);
    let api2 = req(&srv2.base, "GET", "/api/story/9102", &[], None)
        .unwrap()
        .body;
    let d2: serde_json::Value = serde_json::from_str(&api2).unwrap();
    assert!(
        d2.get("suggested_questions").is_none(),
        "flag off adds nothing"
    );
    drop(srv2);
    // Flag on but a plain story: an empty list, never an invented question.
    let srv3 = start();
    seed_plain(&srv3.home);
    let cfg3 = std::fs::read_to_string(srv3.home.join("config.toml")).unwrap();
    std::fs::write(
        srv3.home.join("config.toml"),
        format!("{cfg3}\n[feature]\nask_questions = \"on\"\n"),
    )
    .unwrap();
    let api3 = req(&srv3.base, "GET", "/api/story/9103", &[], None)
        .unwrap()
        .body;
    let d3: serde_json::Value = serde_json::from_str(&api3).unwrap();
    let sq3 = d3["suggested_questions"].as_array().expect("present");
    assert_eq!(sq3.len(), 0, "no figures/quotes/markers: {sq3:?}");
    drop(srv3);
}

/// T87: minimal OpenAI-compatible streaming endpoint for testing the SSE
/// ask path without loading a real model. Serves one connection: drains
/// the request, then emits `n` content deltas spaced `gap_ms` apart, then
/// `[DONE]`. If a write fails — rainbow killed the curl child because the
/// HTTP client disconnected — sets `closed_early` and stops.
fn mock_stream_endpoint(
    n: usize,
    gap_ms: u64,
    closed_early: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> (u16, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let Ok((mut sock, _)) = listener.accept() else {
            return;
        };
        let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));
        // Drain the request headers, then the body per Content-Length, so
        // curl never blocks writing.
        let mut buf: Vec<u8> = Vec::new();
        let mut b1 = [0u8; 1];
        loop {
            if sock.read(&mut b1).unwrap_or(0) == 0 {
                return;
            }
            buf.push(b1[0]);
            if buf.len() >= 4 && &buf[buf.len() - 4..] == b"\r\n\r\n" {
                break;
            }
            if buf.len() > 65536 {
                return;
            }
        }
        let text = String::from_utf8_lossy(&buf).to_ascii_lowercase();
        let content_len = text
            .lines()
            .find(|l| l.starts_with("content-length:"))
            .and_then(|l| l.split(':').nth(1))
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let mut left = content_len;
        let mut chunk = [0u8; 4096];
        while left > 0 {
            let Ok(nread) = sock.read(&mut chunk) else {
                break;
            };
            if nread == 0 {
                break;
            }
            left -= nread;
        }
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
        if sock.write_all(head.as_bytes()).is_err() {
            closed_early.store(true, std::sync::atomic::Ordering::SeqCst);
            return;
        }
        for i in 0..n {
            let chunk =
                format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"tok{i} \"}}}}]}}\n\n");
            if sock.write_all(chunk.as_bytes()).is_err() {
                closed_early.store(true, std::sync::atomic::Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(gap_ms));
        }
        let _ = sock.write_all(b"data: [DONE]\n\n");
    });
    (port, handle)
}

/// T87: rewrites the test home's config to pin the ask task at the mock
/// streaming endpoint and turn `feature.ask_stream` on. Top-level keys and
/// the new sections go BEFORE the template's sections, so they parse as
/// top level (a bare key after a section would take that section's prefix).
fn pin_mock_ask(home: &std::path::Path, port: u16) {
    let path = home.join("config.toml");
    let cfg = std::fs::read_to_string(&path).unwrap();
    // The strategy lives under [agent] (key `agent.{task}.strategy`); a
    // bare top-level `ask.strategy` would parse as an unknown key.
    let prepend = format!(
        "[agent]\nask.strategy = \"model\"\n\n[model.ask]\nendpoint = \"http://127.0.0.1:{port}/v1\"\nmodel = \"mock-model\"\ndaily_limit = \"500\"\n\n[feature]\nask_stream = \"on\"\n\n"
    );
    std::fs::write(&path, format!("{prepend}{cfg}")).unwrap();
}

/// T87: splits an SSE body into the JSON payloads of its `data:` events.
fn sse_payloads(body: &str) -> Vec<serde_json::Value> {
    body.split("\n\n")
        .filter_map(|ev| {
            let line = ev.lines().find(|l| l.starts_with("data: "))?;
            serde_json::from_str(line.trim_start_matches("data: ").trim()).ok()
        })
        .collect()
}

/// T87 acceptance: the first visible token lands within 1 s, the stream
/// carries the model's deltas in order, and the final event's citations are
/// exactly the extractive ones (compared against a live /api/ask answer).
#[test]
fn t87_ask_streams_tokens_and_keeps_citations_exact() {
    let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (port, mock) = mock_stream_endpoint(3, 30, closed.clone());
    let srv = start();
    pin_mock_ask(&srv.home, port);
    let query = r#"{"question":"What did researchers learn about archived lunar material?"}"#;
    let srv_port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", srv_port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let head = format!(
        "POST /api/ask/stream HTTP/1.1\r\nHost: 127.0.0.1:{srv_port}\r\nOrigin: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        srv.base,
        query.len()
    );
    s.write_all(head.as_bytes()).unwrap();
    s.write_all(query.as_bytes()).unwrap();
    let t0 = Instant::now();
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let mut first_delta: Option<Duration> = None;
    loop {
        let n = s.read(&mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if first_delta.is_none() {
            let text = String::from_utf8_lossy(&raw);
            if text.contains("data: {\"delta\"") {
                first_delta = Some(t0.elapsed());
            }
        }
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let head_low = head.to_ascii_lowercase();
    assert!(head_low.starts_with("http/1.1 200"), "stream opens: {head}");
    assert!(
        head_low.contains("content-type: text/event-stream"),
        "SSE content type: {head}"
    );
    assert!(
        head_low.contains("content-security-policy: default-src 'self'"),
        "CSP unchanged on the stream: {head}"
    );
    let elapsed = first_delta.expect("a delta arrived");
    assert!(
        elapsed < Duration::from_secs(1),
        "first token within 1 s (warm model): {elapsed:?}"
    );
    let payloads = sse_payloads(body);
    assert!(payloads.len() >= 4, "3 deltas + final event: {payloads:?}");
    for (i, p) in payloads.iter().take(3).enumerate() {
        let want = format!("tok{i} ");
        assert_eq!(
            p["delta"].as_str(),
            Some(want.as_str()),
            "deltas in order: {payloads:?}"
        );
    }
    let last = payloads.last().unwrap();
    assert_eq!(last["done"], serde_json::json!(true), "final event: {last}");
    let citations = last["citations"].as_array().expect("citations");
    assert!(!citations.is_empty(), "citations present: {last}");
    for c in citations {
        assert_eq!(
            c["checked"],
            serde_json::json!(true),
            "citations validated at offsets: {c}"
        );
    }
    // The non-streaming endpoint answers the same question with the same
    // extractive citations (its model call fails against the one-shot mock,
    // which is exactly the "any failure emits the extractive answer" path).
    let plain = req(
        &srv.base,
        "POST",
        "/api/ask",
        &[("Origin", &srv.base)],
        Some(query),
    )
    .unwrap();
    assert_eq!(plain.status, 200, "{}", plain.body);
    let pd: serde_json::Value = serde_json::from_str(&plain.body).unwrap();
    assert_eq!(
        pd["citations"],
        serde_json::Value::Array(citations.clone()),
        "stream citations are exactly the extractive ones"
    );
    drop(srv);
    let _ = mock.join();
}

/// T87 acceptance: aborting closes the stream and stops the model call —
/// rainbow's write to the dead socket fails, the curl child is killed, and
/// the endpoint sees the connection die before it sent every delta.
#[test]
fn t87_abort_closes_stream_and_stops_model_call() {
    let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    // 20 deltas at 150 ms: far longer than the test needs, so the only way
    // the endpoint sees the close is rainbow killing curl.
    let (port, mock) = mock_stream_endpoint(20, 150, closed.clone());
    let srv = start();
    pin_mock_ask(&srv.home, port);
    let body = r#"{"question":"What did researchers learn about archived lunar material?"}"#;
    let srv_port: u16 = srv.base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", srv_port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let head = format!(
        "POST /api/ask/stream HTTP/1.1\r\nHost: 127.0.0.1:{srv_port}\r\nOrigin: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        srv.base,
        body.len()
    );
    s.write_all(head.as_bytes()).unwrap();
    s.write_all(body.as_bytes()).unwrap();
    // Read until the first delta lands, then abandon the connection.
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = s.read(&mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if String::from_utf8_lossy(&raw).contains("data: {\"delta\"") {
            break;
        }
    }
    drop(s);
    let deadline = Instant::now() + Duration::from_secs(8);
    while !closed.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        closed.load(std::sync::atomic::Ordering::SeqCst),
        "the abort killed the model call before all deltas were sent"
    );
    let _ = mock.join();
    drop(srv);
}

/// T87: with the flag off the endpoint still speaks SSE, but the answer is
/// the extractive one in a single delta; overlong questions are refused
/// before any stream opens; and neither the story page nor the story API
/// carries a stream mark.
#[test]
fn t87_ask_stream_without_flag_streams_extractive_answer() {
    let srv = start();
    let body = r#"{"question":"What did researchers learn about archived lunar material?"}"#;
    let ok = req(
        &srv.base,
        "POST",
        "/api/ask/stream",
        &[("Origin", &srv.base)],
        Some(body),
    )
    .unwrap();
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(
        ok.headers.contains("content-type: text/event-stream"),
        "still SSE: {}",
        ok.headers
    );
    let payloads = sse_payloads(&ok.body);
    assert!(payloads.len() >= 2, "delta + final event: {payloads:?}");
    let last = payloads.last().unwrap();
    assert_eq!(last["done"], serde_json::json!(true), "final event: {last}");
    let deltas: Vec<String> = payloads
        .iter()
        .filter_map(|p| p["delta"].as_str().map(str::to_string))
        .collect();
    assert_eq!(deltas.len(), 1, "one extractive delta: {payloads:?}");
    assert!(
        deltas[0].contains("From the stored evidence"),
        "the extractive answer streams verbatim: {deltas:?}"
    );
    // Validation parity: overlong questions are refused before streaming.
    let over = serde_json::to_string(&serde_json::json!({"question": "a".repeat(2001)})).unwrap();
    let bad = req(
        &srv.base,
        "POST",
        "/api/ask/stream",
        &[("Origin", &srv.base)],
        Some(&over),
    )
    .unwrap();
    assert_eq!(bad.status, 400, "overlong question refused: {}", bad.body);
    // Flag off: no stream marks anywhere.
    let page = req(&srv.base, "GET", "/story/1", &[], None).unwrap();
    assert!(
        !page.body.contains("data-ask-stream"),
        "page carries no stream mark"
    );
    let api = req(&srv.base, "GET", "/api/story/1", &[], None).unwrap();
    let d: serde_json::Value = serde_json::from_str(&api.body).unwrap();
    assert!(d.get("ask_stream").is_none(), "API carries no stream mark");
    drop(srv);
}

/// T90: with `feature.content_visibility` on the server-rendered body
/// carries the `rb-cv` hook (the CSS then skips drawing offscreen cards);
/// with the flag off the body markup is unchanged.
#[test]
fn t90_content_visibility_body_hook() {
    let srv = start();
    let off = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(
        !off.body.contains("rb-cv"),
        "flag off leaves the body unchanged"
    );
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\ncontent_visibility = \"on\"\n"),
    )
    .unwrap();
    let on = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(on.status, 200, "{}", on.body);
    assert!(
        on.body.contains("<body class=\"rb-cv\">"),
        "flag on marks the body: {}",
        &on.body[..on.body.len().min(400)]
    );
    drop(srv);
}

/// T91: with `feature.prefetch` on, feed page 1 carries the next page's
/// URL as a head prefetch link; later pages and the flag-off state carry
/// none. Seeded before the first GET so the frozen visit has more than
/// `PAGE_SIZE` stories and page 1 really has a next page.
#[test]
fn t91_feed_prefetch_link() {
    let srv = start();
    let conn = rusqlite::Connection::open(srv.home.join("rainbow.sqlite3")).unwrap();
    for i in 0..25 {
        conn.execute(
            "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
             VALUES(?1,?2,'T91 story','s','b','Fixture Wire (synthetic)','world','en',1735600000,50,1,1,0)",
            rusqlite::params![9200 + i, format!("https://t91.example/{i}")],
        )
        .unwrap();
    }
    drop(conn);
    // Flag off: no prefetch link anywhere.
    let off = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(
        !off.body.contains("rel=\"prefetch\""),
        "flag off adds no prefetch link"
    );
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\nprefetch = \"on\"\n"),
    )
    .unwrap();
    let on = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(on.status, 200, "{}", on.body);
    assert!(
        on.body
            .contains("<link rel=\"prefetch\" href=\"/feed?page=2\">"),
        "page 1 prefetches page 2: {}",
        &on.body[..on.body.len().min(600)]
    );
    let p2 = req(&srv.base, "GET", "/feed?page=2", &[], None).unwrap();
    assert_eq!(p2.status, 200, "{}", p2.body);
    assert!(
        !p2.body.contains("rel=\"prefetch\""),
        "page 2 carries no prefetch link"
    );
    drop(srv);
}

/// T92: with `feature.header_autohide` on the server-rendered body
/// carries the `rb-autohide` hook (combined with `rb-cv` when both
/// features are on); off, the body markup is unchanged.
#[test]
fn t92_header_autohide_body_hook() {
    let srv = start();
    let off = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(!off.body.contains("rb-autohide"), "flag off adds nothing");
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\nheader_autohide = \"on\"\ncontent_visibility = \"on\"\n"),
    )
    .unwrap();
    let on = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(on.status, 200, "{}", on.body);
    assert!(
        on.body.contains("<body class=\"rb-cv rb-autohide\">"),
        "both hooks combine in order: {}",
        &on.body[..on.body.len().min(400)]
    );
    drop(srv);
}

/// T93: with `feature.why_view` on the story page's "Why this story?"
/// section becomes a disclosure of plain stored-reason lines; with the
/// flag off the T78 paragraph stays exactly as before.
#[test]
fn t93_why_view_disclosure() {
    let srv = start();
    let feed = req(&srv.base, "GET", "/feed", &[], None).unwrap().body;
    let id = first_story_id(&feed);
    let off = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(
        off.body
            .contains("<h2>Why this story?</h2><p class=\"why\""),
        "flag off keeps the T78 paragraph"
    );
    assert!(
        !off.body.contains("why-view"),
        "flag off adds no disclosure"
    );
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\nwhy_view = \"on\"\n"),
    )
    .unwrap();
    let on = req(&srv.base, "GET", &format!("/story/{id}"), &[], None).unwrap();
    assert_eq!(on.status, 200, "{}", on.body);
    assert!(
        on.body.contains("<details class=\"tool why-view\""),
        "flag on renders the disclosure"
    );
    assert!(
        on.body.contains("It ranks here because it reads as"),
        "disclosure carries the significance sentence"
    );
    assert!(
        !on.body.contains("<h2>Why this story?</h2><p class=\"why\""),
        "the old paragraph is replaced, not duplicated"
    );
    drop(srv);
}

/// T96: with `feature.mobile_headlines` on the server-rendered body
/// carries the `rb-mh` hook (the CSS then wraps phone-width headlines
/// naturally); off, the body markup is unchanged.
#[test]
fn t96_mobile_headlines_body_hook() {
    let srv = start();
    let off = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(off.status, 200, "{}", off.body);
    assert!(!off.body.contains("rb-mh"), "flag off adds nothing");
    let cfg = std::fs::read_to_string(srv.home.join("config.toml")).unwrap();
    std::fs::write(
        srv.home.join("config.toml"),
        format!("{cfg}\n[feature]\nmobile_headlines = \"on\"\n"),
    )
    .unwrap();
    let on = req(&srv.base, "GET", "/feed", &[], None).unwrap();
    assert_eq!(on.status, 200, "{}", on.body);
    assert!(
        on.body.contains("<body class=\"rb-mh\">"),
        "flag on marks the body"
    );
    drop(srv);
}
