//! C02: the cloud route surface over a real socket, and the local
//! non-regression half. The cloud half spawns the `rainbow-cloud` binary
//! (only meaningful when the crate is built with `--features cloud`, which
//! `scripts/cloud_check.sh` does) against a temp home with the fixture
//! corpus seeded by `init`; the local half spawns the `rainbow` binary and
//! asserts every local route and surface still answers, so trimming the
//! cloud build can never quietly break the local reader.
//!
//! Both halves speak raw HTTP over TCP (same pattern as `http.rs`), so
//! status lines and markup are checked exactly as a browser sees them.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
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

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn temp_home(tag: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!(
        "rainbow-c02-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// Seeds a home (`init`) with the given binary and config, then serves it
/// on an ephemeral port. Returns once /healthz answers.
fn start(bin: &str, home: &Path, config: Option<&str>) -> Server {
    if let Some(config) = config {
        std::fs::write(home.join("config.toml"), config).unwrap();
    }
    let out = Command::new(bin)
        .args(["init"])
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run init");
    assert!(
        out.status.success(),
        "init: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let port = free_port();
    let child = Command::new(bin)
        .args(["serve", &format!("127.0.0.1:{port}")])
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve");
    let base = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if probe(port) {
            break;
        }
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    Server {
        child,
        base,
        home: home.to_path_buf(),
    }
}

/// A live /healthz GET, without panicking while the server is still
/// coming up.
fn probe(port: u16) -> bool {
    let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let head =
        format!("GET /healthz HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if s.write_all(head.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 32];
    matches!(s.read(&mut buf), Ok(n) if n > 0 && &buf[..5] == b"HTTP/")
}

struct Resp {
    status: u16,
    /// Lowercased header block (everything before the blank line), so
    /// tests can assert on headers like Set-Cookie exactly.
    headers: String,
    body: String,
}

fn req_with(base: &str, method: &str, path: &str, extra: &[(&str, &str)]) -> Resp {
    use std::fmt::Write as _;
    let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (k, v) in extra {
        let _ = write!(head, "{k}: {v}\r\n");
    }
    head.push_str("Connection: close\r\n\r\n");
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
    Resp {
        status,
        headers,
        body: String::from_utf8_lossy(&raw[split + 4..]).into_owned(),
    }
}

fn req(base: &str, method: &str, path: &str) -> Resp {
    req_with(base, method, path, &[])
}

/// The `<nav aria-label="Main">…</nav>` substring of a page, or "" when
/// the page has no nav.
fn nav_of(html: &str) -> &str {
    let Some(start) = html.find("<nav aria-label=\"Main\">") else {
        return "";
    };
    let Some(end) = html[start..]
        .find("</nav>")
        .map(|e| start + e + "</nav>".len())
    else {
        return "";
    };
    &html[start..end]
}

/// Story 1 is the fixture "Moon landing anniversary" story (science,
/// Fixture Wire). Insert a stored gist for it so the cloud story and feed
/// can be checked against a real gist row; the fixtures carry no summary
/// of their own.
#[cfg(feature = "cloud")]
fn seed_gist(home: &Path) {
    let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO story_summaries
            (story_id, revision, body, model, citations, timeline, sentence_citations, created)
         VALUES (1, 1, 'Fixture gist: researchers revisit archived lunar samples.',
                 'extractive', '[]', '[]', '[]', 0)",
        [],
    )
    .unwrap();
}

#[cfg(feature = "cloud")]
const CLOUD_CONFIG: &str = "profile = \"cloud\"\n[scheduler]\nenabled = \"false\"\n";

// ---- the cloud half: only compiled when the crate carries the feature ----

// The matrix test is split into per-surface helpers so each stays a
// focused list of assertions; `c02_cloud_route_matrix` is the gate name
// the C02 card and cloud_check.sh run.

#[cfg(feature = "cloud")]
fn matrix_registered(srv: &Server) {
    // The registered cloud surface answers 200 (cloud-plan.md §2).
    for path in [
        "/healthz",
        "/",
        "/feed",
        "/feed?page=1",
        "/feed?topic=science",
        "/story/1",
        "/topics",
        "/search",
        "/search?q=moon",
        "/about",
        "/assets/ui.css",
        "/assets/ui.js",
        "/assets/boot.js",
        "/assets/manifest.webmanifest",
        "/assets/icon.svg",
    ] {
        let r = req(&srv.base, "GET", path);
        assert_eq!(r.status, 200, "cloud route {path} must answer 200");
    }
}

#[cfg(feature = "cloud")]
fn matrix_removed(srv: &Server) {
    // Every removed route 404s (not 403, not a redirect leak).
    for (method, path) in [
        ("GET", "/saved"),
        ("GET", "/sources"),
        ("GET", "/sources/export"),
        ("GET", "/settings"),
        ("GET", "/preferences"),
        ("GET", "/pair"),
        ("GET", "/what-changed"),
        ("GET", "/stats"),
        ("GET", "/media/1"),
        ("GET", "/api/story/1"),
        ("GET", "/api/trends"),
        ("GET", "/api/saved"),
        ("GET", "/api/preferences"),
        ("GET", "/api/sources"),
        ("GET", "/api/listen/1"),
        ("POST", "/api/save"),
        ("POST", "/api/ask"),
        ("POST", "/api/feedback"),
        ("POST", "/api/seen"),
        ("GET", "/admin"),
        ("GET", "/diary"),
        ("GET", "/story/999999"),
        ("GET", "/nope"),
    ] {
        let r = req(&srv.base, method, path);
        assert_eq!(
            r.status, 404,
            "{method} {path} must be 404 in the cloud build"
        );
    }
}

#[cfg(feature = "cloud")]
fn matrix_nav(srv: &Server) {
    // The cloud nav is exactly Feed, Topics, Search, About (C02 card).
    let feed = req(&srv.base, "GET", "/feed");
    assert_eq!(
        nav_of(&feed.body),
        "<nav aria-label=\"Main\"><a href=\"/feed\">Feed</a><a href=\"/topics\">Topics</a>\
         <a href=\"/search\">Search</a><a href=\"/about\">About</a></nav>"
    );
    for page in ["/feed", "/topics", "/search", "/about", "/story/1"] {
        let html = req(&srv.base, "GET", page).body;
        assert!(
            nav_of(&html).contains(">About</a>"),
            "{page} carries the About item"
        );
        for banned in [">Saved<", ">Sources<", ">Changes<", ">Settings<"] {
            assert!(
                !nav_of(&html).contains(banned),
                "{page} nav must not carry {banned}"
            );
        }
    }
}

#[cfg(feature = "cloud")]
fn matrix_cards(srv: &Server) {
    // Cloud feed cards: title/source/time/topic/gist/link and nothing
    // else — no reader actions, no images, no article body.
    let feed = req(&srv.base, "GET", "/feed");
    assert!(feed.body.contains("id=\"story-1\""), "story card present");
    assert!(
        feed.body.contains("data-topic=\"science\""),
        "topic carried"
    );
    assert!(
        feed.body.contains("<a href=\"/story/1\">"),
        "card links to the story page"
    );
    assert!(
        feed.body
            .contains("<a href=\"/feed?topic=science\">science</a>"),
        "cacheable ?topic= link on the card"
    );
    assert!(
        feed.body
            .contains("Fixture gist: researchers revisit archived lunar samples."),
        "the stored gist leads the card"
    );
    assert!(
        !feed
            .body
            .contains("fresh analysis of archived lunar material"),
        "the article body never reaches the cloud feed"
    );
    assert!(
        !feed.body.contains("overnight noise complaints"),
        "the summary column (an article opening when a feed carries no description) never reaches the cloud feed"
    );
    assert!(
        !feed.body.contains("data-action"),
        "no reader actions on cloud cards"
    );
    assert!(!feed.body.contains("/media/"), "no images on cloud cards");
    // The topic browse view renders the same gist cards.
    let topic = req(&srv.base, "GET", "/feed?topic=science");
    assert_eq!(topic.status, 200);
    assert!(
        topic.body.contains("id=\"story-1\""),
        "topic view lists the story"
    );
    assert!(
        topic
            .body
            .contains("Fixture gist: researchers revisit archived lunar samples."),
        "topic view carries the gist"
    );
    assert!(
        !topic.body.contains("data-action"),
        "no reader actions on topic cards"
    );
    // The /topics tiles use cacheable ?topic= URLs.
    let topics = req(&srv.base, "GET", "/topics");
    assert!(
        topics.body.contains("href=\"/feed?topic=science\""),
        "topic tiles link ?topic="
    );
}

#[cfg(feature = "cloud")]
fn matrix_search(srv: &Server) {
    // Cloud search matches title + gist + source only and serves the
    // same gist cards; a body-only phrase must not match.
    let hit = req(&srv.base, "GET", "/search?q=lunar");
    assert_eq!(hit.status, 200);
    assert!(hit.body.contains("id=\"story-1\""), "title match");
    let gist_hit = req(&srv.base, "GET", "/search?q=revisit");
    assert!(
        gist_hit.body.contains("id=\"story-1\""),
        "gist match (the word only appears in the stored gist)"
    );
    let body_only = req(&srv.base, "GET", "/search?q=dust+lanes");
    assert!(
        !body_only.body.contains("id=\"story-1\""),
        "article-body text is not searched"
    );
    // The phrase only exists in story 1's auto-filled summary column
    // (the article opening); with the summary out of the haystack it
    // must not match.
    let summary_only = req(&srv.base, "GET", "/search?q=fresh+analysis");
    assert!(
        !summary_only.body.contains("id=\"story-1\""),
        "the summary column (article text) is not searched"
    );
    assert!(
        !hit.body.contains("data-action"),
        "search results are cloud cards"
    );
}

#[cfg(feature = "cloud")]
fn matrix_story(srv: &Server) {
    // Cloud story variant: title, source, relative time, topic, gist and
    // the "Read at source" link — no body, no images, no reader tools.
    let story = req(&srv.base, "GET", "/story/1");
    assert_eq!(story.status, 200);
    assert!(
        story
            .body
            .contains("Moon landing anniversary prompts new look at lunar samples"),
        "story title"
    );
    assert!(story.body.contains("Fixture Wire (synthetic)"), "source");
    assert!(
        story.body.contains("<time datetime="),
        "relative time with a semantic day"
    );
    assert!(
        story
            .body
            .contains("<a href=\"/feed?topic=science\">science</a>"),
        "topic link"
    );
    assert!(
        story
            .body
            .contains("Fixture gist: researchers revisit archived lunar samples."),
        "the stored gist renders"
    );
    assert!(
        story.body.contains("Read at source")
            && story
                .body
                .contains("href=\"https://fixture.rainbow.local/story-1\""),
        "Read at source links the original"
    );
    assert!(
        !story
            .body
            .contains("fresh analysis of archived lunar material"),
        "no article body on the cloud story"
    );
    for banned in [
        "<button",
        "data-action",
        "/media/",
        ">Save<",
        "Listen",
        "Research",
        "feedback",
    ] {
        assert!(
            !story.body.contains(banned),
            "cloud story must not carry {banned}"
        );
    }
}

#[cfg(feature = "cloud")]
#[test]
fn c02_cloud_route_matrix() {
    let home = temp_home("cloud");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_gist(&home);
    matrix_registered(&srv);
    matrix_removed(&srv);
    matrix_nav(&srv);
    matrix_cards(&srv);
    matrix_search(&srv);
    matrix_story(&srv);
    // /about is the C02 stub the nav links to.
    let about = req(&srv.base, "GET", "/about");
    assert!(about.body.contains("About"), "about page");
    assert!(
        about.body.contains("no accounts"),
        "privacy promise in plain words"
    );
}

/// C03: the topic filter is purely client-side. The picker, the chip and
/// the data-topic cards are server-rendered; the selection itself never
/// reaches the server, so the HTML is byte-identical for every visitor
/// and no cookie is ever set.
#[cfg(feature = "cloud")]
#[test]
fn c03_topic_filter_is_client_side_only() {
    let home = temp_home("c03");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_gist(&home);
    let topics = req(&srv.base, "GET", "/topics");
    assert_eq!(topics.status, 200);

    // The picker, the chip and every story card are in the server HTML.
    for needle in [
        "id=\"topic-picker\"",
        "<legend>Choose topics</legend>",
        "id=\"topic-chip\"",
        "id=\"topic-chip-label\"",
        "Showing all stories",
        "id=\"topic-edit\"",
        "id=\"topic-show-all\"",
        // one checkbox per fixture topic, with the live count
        "value=\"world\"",
        "value=\"science\"",
        "value=\"astronomy\"",
        "value=\"math\"",
        "value=\"education\"",
        "value=\"culture\"",
        "5 stories",
        "1 story</span>",
        // curated description for a known topic
        "World and national news",
        // cards carry the topic for the client filter, plus the gist and
        // the cacheable ?topic= links (the no-JS path)
        "data-topic=\"science\"",
        "href=\"/feed?topic=science\"",
        "href=\"/story/1\"",
        "Fixture gist: researchers revisit archived lunar samples.",
        // the noscript fallback is stated, not left implicit
        "JavaScript is off",
    ] {
        assert!(topics.body.contains(needle), "/topics must carry {needle}");
    }

    // CSP-safe: no inline event handlers; only the two external asset
    // scripts (boot.js and ui.js) appear on the page.
    for banned in ["onclick=", "onchange=", "oninput=", "onsubmit=", "onload="] {
        assert!(
            !topics.body.contains(banned),
            "/topics must not carry inline handler {banned}"
        );
    }
    assert_eq!(
        topics.body.matches("<script").count(),
        2,
        "/topics carries only the two external asset scripts"
    );

    // Byte-identical regardless of client state: the server never sees
    // the selection, so a presented (ignored) topic cookie, an ignored
    // query parameter and a plain repeat request all return the same
    // bytes, and none of them sets a cookie.
    let with_cookie = req_with(
        &srv.base,
        "GET",
        "/topics",
        &[("Cookie", "rainbow-topics=[\"world\"]; rainbow-theme=dark")],
    );
    assert_eq!(with_cookie.status, 200);
    assert_eq!(with_cookie.body, topics.body, "cookie must not change HTML");
    let with_query = req(&srv.base, "GET", "/topics?ignored=1");
    assert_eq!(with_query.body, topics.body, "query must not change HTML");
    let again = req(&srv.base, "GET", "/topics");
    assert_eq!(again.body, topics.body, "same window, same bytes");
    for r in [&topics, &with_cookie, &with_query, &again] {
        assert!(
            !r.headers.contains("set-cookie"),
            "/topics must not set a cookie"
        );
    }

    // No cookie on any other public route either (plan invariant 1).
    for path in ["/", "/feed", "/story/1", "/search", "/about", "/healthz"] {
        let r = req(&srv.base, "GET", path);
        assert_eq!(r.status, 200, "{path} answers");
        assert!(!r.headers.contains("set-cookie"), "{path} sets a cookie");
    }

    // The served bundle carries the filter and its storage key.
    let js = req(&srv.base, "GET", "/assets/ui.js");
    assert_eq!(js.status, 200);
    assert!(
        js.body.contains("rainbow-topics"),
        "storage key in the bundle"
    );
    assert!(
        js.body.contains("topic-picker"),
        "picker wiring in the bundle"
    );

    // The no-JS path keeps working: ?topic= still serves the topic feed.
    let topic_feed = req(&srv.base, "GET", "/feed?topic=science");
    assert_eq!(topic_feed.status, 200);
    assert!(
        topic_feed.body.contains("id=\"story-1\""),
        "?topic= link works"
    );
}

// ---- C08: the sealed render cache and the CDN cache headers ----

/// One named header value out of the (lowercased) response header block.
#[cfg(feature = "cloud")]
fn header_of(resp: &Resp, name: &str) -> Option<String> {
    resp.headers
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name}: ")).map(str::to_string))
}

/// Story 1 sealed the way the C06 pipeline leaves it: the gist stored
/// and the body cleared, so the story page is sealable (C08 seal rule).
#[cfg(feature = "cloud")]
fn seed_sealed_story1(home: &Path) {
    seed_gist(home);
    let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
    conn.execute("UPDATE stories SET body='' WHERE id=1", [])
        .unwrap();
}

/// `count` extra stories in the sealed (post-discard) state: gist stored,
/// body cleared. Returns their ids, for the bounded-cache flood.
#[cfg(feature = "cloud")]
fn seed_sealed_stories(home: &Path, count: usize) -> Vec<i64> {
    let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
    let mut ids = Vec::new();
    for i in 0..count {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES(?1,?2,'','','Flood Fixture (synthetic)','science','en',1760000000,3,1,1,0,1760000000)",
            rusqlite::params![
                format!("https://fixture.invalid/flood-{i}"),
                format!("Flood fixture story {i}")
            ],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        conn.execute(
            "INSERT OR REPLACE INTO story_summaries
                (story_id, revision, body, model, citations, timeline, sentence_citations, created)
             VALUES (?1, 1, 'Flood fixture gist: the bounded cache stays bounded.',
                     'extractive', '[]', '[]', '[]', 1760000000)",
            [id],
        )
        .unwrap();
        ids.push(id);
    }
    ids
}

/// C08: every visitor in a window gets the exact same bytes. Two
/// requests to each cacheable page return byte-identical HTML and the
/// same strong `ETag`, and a presented (server-ignored) cookie changes
/// nothing - the cached page carries no per-request content.
#[cfg(feature = "cloud")]
#[test]
fn c08_two_requests_same_window_identical() {
    let home = temp_home("c08-identical");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_sealed_story1(&home);
    for path in [
        "/",
        "/feed",
        "/feed?page=1",
        "/feed?topic=science",
        "/story/1",
        "/topics",
        "/about",
    ] {
        let a = req(&srv.base, "GET", path);
        let b = req(&srv.base, "GET", path);
        assert_eq!(a.status, 200, "{path} answers");
        assert_eq!(a.body, b.body, "{path} same window, same bytes");
        assert_eq!(
            header_of(&a, "etag"),
            header_of(&b, "etag"),
            "{path} same validator"
        );
        // A different client state (cookie, ignored) gets the same bytes.
        let c = req_with(&srv.base, "GET", path, &[("Cookie", "anything=1")]);
        assert_eq!(c.body, a.body, "{path} visitor-independent");
        assert!(
            !c.headers.contains("set-cookie"),
            "{path} cached page sets no cookie"
        );
    }
}

/// C08: the strong `ETag` validates. A matching `If-None-Match` is a 304
/// with no body and the validator kept; a mismatching one is a full 200.
/// HEAD follows the same rule.
#[cfg(feature = "cloud")]
#[test]
fn c08_etag_304() {
    let home = temp_home("c08-etag");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_sealed_story1(&home);
    for path in ["/feed", "/story/1", "/topics"] {
        let r = req(&srv.base, "GET", path);
        assert_eq!(r.status, 200);
        let etag = header_of(&r, "etag").unwrap_or_else(|| panic!("{path} carries an ETag"));
        // Strong ETag: the quoted SHA-256 of the exact bytes served.
        let hash = etag.trim_matches('"');
        assert_eq!(hash.len(), 64, "{path} ETag is a SHA-256 hex digest");
        assert!(
            hash.chars().all(|c| c.is_ascii_hexdigit()),
            "{path} hex digest"
        );
        // Validator match: 304, no body, validator kept.
        let nm = req_with(&srv.base, "GET", path, &[("If-None-Match", &etag)]);
        assert_eq!(nm.status, 304, "{path} If-None-Match is a 304");
        assert!(nm.body.is_empty(), "{path} 304 carries no body");
        assert_eq!(
            header_of(&nm, "etag").as_deref(),
            Some(etag.as_str()),
            "{path} 304 keeps the validator"
        );
        // A list containing the validator matches too.
        let listed = req_with(
            &srv.base,
            "GET",
            path,
            &[("If-None-Match", &format!("\"deadbeef\", {etag}"))],
        );
        assert_eq!(listed.status, 304, "{path} list match is a 304");
        // Mismatch: the full representation.
        let wrong = req_with(&srv.base, "GET", path, &[("If-None-Match", "\"deadbeef\"")]);
        assert_eq!(wrong.status, 200, "{path} mismatch is a 200");
        assert_eq!(wrong.body, r.body, "{path} mismatch serves the bytes");
        // HEAD with a matching validator is a 304 as well.
        let head_nm = req_with(&srv.base, "HEAD", path, &[("If-None-Match", &etag)]);
        assert_eq!(head_nm.status, 304, "{path} HEAD validates too");
    }
}

/// C08: the CDN contract on the wire. Cacheable pages carry the window
/// headers and an `ETag`; search and health stay uncached; hashed assets
/// keep their immutable headers; nothing sets a cookie.
#[cfg(feature = "cloud")]
#[test]
fn c08_cache_control_present() {
    let home = temp_home("c08-headers");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_sealed_story1(&home);
    // The window contract (default window 300 s: CLOUD_CONFIG carries no
    // [cloud] override): public, max-age=window, stale-while-revalidate
    // = 2*window, plus the strong ETag.
    for path in ["/feed", "/story/1", "/topics", "/about"] {
        let r = req(&srv.base, "GET", path);
        assert_eq!(r.status, 200, "{path} answers");
        assert!(
            r.headers
                .contains("cache-control: public, max-age=300, stale-while-revalidate=600"),
            "{path} carries the window contract, got: {}",
            r.headers
        );
        assert!(r.headers.contains("etag:"), "{path} carries an ETag");
        assert!(!r.headers.contains("set-cookie"), "{path} sets no cookie");
    }
    // Search and health are never cached (C08 card: do not cache
    // admin/search/health); they keep the plain no-cache default and
    // carry no validator.
    for path in ["/search", "/search?q=moon", "/healthz"] {
        let r = req(&srv.base, "GET", path);
        assert!(
            r.headers.contains("cache-control: no-cache"),
            "{path} stays no-cache"
        );
        assert!(!r.headers.contains("etag:"), "{path} carries no ETag");
    }
    // An unsealed story (body stored, no gist - the fixture default) is
    // never cached: it renders fresh under the default no-cache.
    let unsealed_home = temp_home("c08-unsealed");
    let unsealed = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &unsealed_home,
        Some(CLOUD_CONFIG),
    );
    let story = req(&unsealed.base, "GET", "/story/1");
    assert_eq!(story.status, 200);
    assert!(
        story.headers.contains("cache-control: no-cache"),
        "unsealed story is not cached"
    );
    assert!(
        !story.headers.contains("etag:"),
        "unsealed story has no ETag"
    );
    // Hashed assets keep their immutable headers (already in place;
    // pinned here as part of the CDN contract).
    let css = req(&srv.base, "GET", "/assets/ui.css");
    assert!(
        css.headers
            .contains("cache-control: public, max-age=31536000, immutable")
    );
}

/// C08: the cache is bounded. A flood of distinct sealed story pages
/// past the LRU cap evicts the earliest entry, which then re-renders -
/// byte-identical - instead of being served from an ever-growing cache.
#[cfg(feature = "cloud")]
#[test]
fn c08_cache_bounded() {
    let home = temp_home("c08-bounded");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_sealed_story1(&home);
    // First request: rendered and sealed (miss); second: from the cache
    // (hit), same bytes.
    let first = req(&srv.base, "GET", "/story/1");
    assert_eq!(first.status, 200);
    assert_eq!(
        header_of(&first, "x-rainbow-cache").as_deref(),
        Some("miss"),
        "the first request renders"
    );
    let second = req(&srv.base, "GET", "/story/1");
    assert_eq!(
        header_of(&second, "x-rainbow-cache").as_deref(),
        Some("hit"),
        "the second request is served from the sealed cache"
    );
    assert_eq!(first.body, second.body);
    // Flood the cache with distinct sealed story pages, well past the
    // 64-entry cap.
    let ids = seed_sealed_stories(&home, 80);
    assert_eq!(ids.len(), 80);
    for id in &ids {
        let r = req(&srv.base, "GET", &format!("/story/{id}"));
        assert_eq!(r.status, 200, "flood page /story/{id} answers");
    }
    // The bounded LRU evicted story 1: it re-renders, byte-identical,
    // rather than living forever in the cache.
    let after = req(&srv.base, "GET", "/story/1");
    assert_eq!(
        header_of(&after, "x-rainbow-cache").as_deref(),
        Some("miss"),
        "the flood evicted story 1 (bounded LRU)"
    );
    assert_eq!(first.body, after.body, "the re-render is byte-identical");
}

// ---- the local half: the default build, run by the workspace gate ----

#[cfg(not(feature = "cloud"))]
#[test]
fn c02_local_routes_unchanged() {
    let home = temp_home("local");
    let srv = start(env!("CARGO_BIN_EXE_rainbow"), &home, None);

    // Every local route still answers 200 (C02: the cloud trim must not
    // touch the local reader).
    for path in [
        "/healthz",
        "/",
        "/feed",
        "/feed?topic=science",
        "/story/1",
        "/topics",
        "/search",
        "/saved",
        "/sources",
        "/sources/export",
        "/settings",
        "/preferences",
        "/pair",
        "/what-changed",
        "/stats",
        "/api/story/1",
        "/api/trends",
        "/api/saved",
        "/assets/ui.css",
    ] {
        let r = req(&srv.base, "GET", path);
        assert_eq!(r.status, 200, "local route {path} must still answer 200");
    }

    // The local nav keeps all seven items, byte for byte.
    let feed = req(&srv.base, "GET", "/feed");
    assert_eq!(
        nav_of(&feed.body),
        "<nav aria-label=\"Main\"><a href=\"/feed\">Feed</a><a href=\"/topics\">Topics</a>\
         <a href=\"/saved\">Saved</a><a href=\"/sources\">Sources</a><a href=\"/search\">Search</a>\
         <a href=\"/what-changed\">Changes</a><a href=\"/settings\">Settings</a></nav>"
    );

    // Local cards keep their reader actions; the local story keeps the
    // full body and the reader tools.
    assert!(
        feed.body.contains("data-action"),
        "local feed cards keep reader actions"
    );
    let story = req(&srv.base, "GET", "/story/1");
    assert!(
        story
            .body
            .contains("fresh analysis of archived lunar material"),
        "local story keeps the article body"
    );
    assert!(
        story.body.contains("data-action"),
        "local story keeps reader tools"
    );
}

/// C03: the local /topics page keeps its tiles, byte for byte, and gains
/// none of the cloud picker markup. The shared ui.js bundle carries the
/// (inert) filter module, but the local page never renders the elements
/// it wires to, so local behaviour is unchanged.
#[cfg(not(feature = "cloud"))]
#[test]
fn c03_local_topics_page_unchanged() {
    let home = temp_home("c03-local");
    let srv = start(env!("CARGO_BIN_EXE_rainbow"), &home, None);
    let topics = req(&srv.base, "GET", "/topics");
    assert_eq!(topics.status, 200);
    // The tiles stay, with their cacheable ?topic= links.
    assert!(topics.body.contains("topic-tile"), "local keeps the tiles");
    assert!(
        topics.body.contains("href=\"/feed?topic=world\""),
        "tile links ?topic="
    );
    assert!(
        topics
            .body
            .contains("browse the feed by topic; counts are live stories"),
        "local topics copy is unchanged"
    );
    // None of the cloud picker surfaces appear on the local page.
    for banned in [
        "topic-picker",
        "topic-chip",
        "topic-choice",
        "rainbow-topics",
        "Showing all stories",
    ] {
        assert!(
            !topics.body.contains(banned),
            "local /topics must not carry {banned}"
        );
    }
    assert!(!topics.headers.contains("set-cookie"));
}
