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
    parse_resp(&raw)
}

/// Split a raw response into status, the lowercased header block and the
/// body, exactly as the helpers below hand it out.
fn parse_resp(raw: &[u8]) -> Resp {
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

/// C09: a raw request written line for line, for the bodies and verbs the
/// header helpers do not carry (a GET with a body, a POST with a payload).
#[cfg(feature = "cloud")]
fn raw_req(base: &str, raw_request: &str) -> Resp {
    let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(raw_request.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    parse_resp(&raw)
}

/// C09: the header block exactly as it went over the wire (case kept),
/// for the checks that care about the wire spelling.
#[cfg(feature = "cloud")]
fn raw_headers(base: &str, raw_request: &str) -> String {
    let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(raw_request.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..split]).into_owned()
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
    // C09: the read-only method gate runs before routing, so the removed
    // mutation verbs are 405 (Allow: GET, HEAD), not 404 - the cloud
    // never silently accepts POST/OPTIONS anywhere (cloud-plan.md §4).
    for path in ["/api/save", "/api/ask", "/api/feedback", "/api/seen"] {
        let r = req(&srv.base, "POST", path);
        assert_eq!(r.status, 405, "POST {path} must be 405 in the cloud build");
        // The harness lowercases the header block; the value is the
        // Allow list (the wire case is pinned by c09_only_get_head_cloud).
        assert_eq!(
            header_of(&r, "allow").as_deref(),
            Some("get, head"),
            "POST {path} carries the Allow list"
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
    // Owner 2027-01-01: the whole card is a tap target (data-action
    // open-story, navigation only), but no reader actions.
    assert!(
        feed.body.contains("data-action=\"open-story\""),
        "cloud cards are whole-card tap targets"
    );
    assert!(
        !feed.body.contains("data-action=\"save\"")
            && !feed.body.contains("data-action=\"listen\"")
            && !feed.body.contains("data-action=\"hide\""),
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
        topic.body.contains("data-action=\"open-story\""),
        "topic cards are whole-card tap targets"
    );
    assert!(
        !topic.body.contains("data-action=\"save\"")
            && !topic.body.contains("data-action=\"listen\"")
            && !topic.body.contains("data-action=\"hide\""),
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
        hit.body.contains("data-action=\"open-story\""),
        "search results are cloud cards"
    );
    assert!(
        !hit.body.contains("data-action=\"save\"")
            && !hit.body.contains("data-action=\"listen\"")
            && !hit.body.contains("data-action=\"hide\""),
        "no reader actions on search results"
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

// ---- C09: the read-only HTTP boundary and the security headers ----

/// C09: the public surface accepts GET and HEAD only. Every other method
/// is a 405 with the Allow list on every route - registered or removed -
/// and request bodies are refused instead of parsed. OPTIONS is never
/// silently allowed (cloud-plan.md §4).
#[cfg(feature = "cloud")]
#[test]
fn c09_only_get_head_cloud() {
    let home = temp_home("c09-methods");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    // GET answers on the registered surface...
    for path in [
        "/",
        "/feed",
        "/story/1",
        "/topics",
        "/search",
        "/about",
        "/healthz",
        "/assets/ui.css",
    ] {
        assert_eq!(req(&srv.base, "GET", path).status, 200, "GET {path}");
    }
    // ...and so does HEAD.
    for path in ["/", "/feed", "/story/1", "/healthz"] {
        assert_eq!(req(&srv.base, "HEAD", path).status, 200, "HEAD {path}");
    }
    // Everything else is 405 with the Allow list, on live routes, removed
    // mutation routes and the 404 surface alike.
    for (method, path) in [
        ("POST", "/feed"),
        ("POST", "/api/save"),
        ("POST", "/api/ask"),
        ("POST", "/api/seen"),
        ("OPTIONS", "/"),
        ("OPTIONS", "/feed"),
        ("PUT", "/feed"),
        ("DELETE", "/story/1"),
        ("PATCH", "/topics"),
        ("TRACE", "/"),
    ] {
        let r = req(&srv.base, method, path);
        assert_eq!(
            r.status, 405,
            "{method} {path} must be 405, not silently allowed"
        );
        // The harness lowercases the header block; the value is the
        // Allow list (the exact wire case is pinned by the raw check
        // below).
        assert_eq!(
            header_of(&r, "allow").as_deref(),
            Some("get, head"),
            "{method} {path} carries the Allow list"
        );
        // The 405 is the custom HTML page under the full header set, not
        // a plain-text refusal.
        assert!(
            r.headers.contains("content-type: text/html"),
            "{method} {path} answers an HTML page"
        );
        assert!(
            r.headers.contains("content-security-policy"),
            "{method} {path} carries the security headers"
        );
        assert!(
            r.body.contains("Method not allowed") && r.body.contains("read-only"),
            "{method} {path} explains the read-only surface"
        );
    }
    // A request body is refused, never parsed: a GET that carries one is
    // a 400, and a POST with a payload is the 405 above (the method gate
    // runs before any body is read).
    let port = srv.base.rsplit(':').next().unwrap();
    let r = raw_req(
        &srv.base,
        &format!(
            "GET /feed HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
        ),
    );
    assert_eq!(r.status, 400, "a GET with a body is refused");
    let r = raw_req(
        &srv.base,
        &format!(
            "POST /api/save HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 9\r\nConnection: close\r\n\r\n{{\"q\":\"x\"}}"
        ),
    );
    assert_eq!(
        r.status, 405,
        "a POST with a body is the 405, body never parsed"
    );
    c09_wire_spelling_and_limits(&srv);
}

/// C09: the wire spelling of the Allow header, and the request-line and
/// header limits on this surface (the shared parser: 8192-byte lines,
/// 100 headers): an oversize request line and a header flood are both a
/// plain 400.
#[cfg(feature = "cloud")]
fn c09_wire_spelling_and_limits(srv: &Server) {
    let port = srv.base.rsplit(':').next().unwrap();
    let h = raw_headers(
        &srv.base,
        &format!("OPTIONS /feed HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert!(
        h.contains("Allow: GET, HEAD"),
        "the wire carries the exact Allow spelling: {h}"
    );
    let long_line = format!(
        "GET /{} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n",
        "a".repeat(8193)
    );
    let r = raw_req(&srv.base, &long_line);
    assert_eq!(r.status, 400, "an oversize request line is refused");
    let mut many_headers = String::from("GET /feed HTTP/1.1\r\n");
    {
        use std::fmt::Write as _;
        for i in 0..101 {
            let _ = writeln!(many_headers, "X-H{i}: v\r");
        }
        let _ = write!(
            many_headers,
            "Host: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
    }
    let r = raw_req(&srv.base, &many_headers);
    assert_eq!(r.status, 400, "a header flood is refused");
}

/// C09: every cloud response - pages, assets, 404s, 405s - carries the
/// full public-boundary header set, and no response ever carries a
/// Server or version header. The headers are static constants, so the
/// sealed pages keep their byte-identity (C08).
#[cfg(feature = "cloud")]
fn assert_security_headers(r: &Resp, what: &str) {
    let h = &r.headers;
    assert!(
        h.contains(
            "content-security-policy: default-src 'self'; script-src 'self'; style-src 'self'"
        ),
        "{what} carries the strict CSP"
    );
    assert!(
        h.contains("frame-ancestors 'none'"),
        "{what} CSP blocks framing"
    );
    assert!(
        h.contains("strict-transport-security: max-age=31536000; includesubdomains"),
        "{what} carries HSTS"
    );
    assert!(
        h.contains("x-content-type-options: nosniff"),
        "{what} carries nosniff"
    );
    assert!(
        h.contains("referrer-policy: no-referrer"),
        "{what} carries the referrer policy"
    );
    assert!(
        h.contains("permissions-policy: camera=(), microphone=(), geolocation=()"),
        "{what} denies the sensitive features"
    );
    assert!(
        h.contains("cross-origin-opener-policy: same-origin"),
        "{what} carries COOP"
    );
    assert!(
        h.contains("cross-origin-resource-policy: same-origin"),
        "{what} carries CORP"
    );
    assert!(
        !h.lines().any(|l| l.starts_with("server:")),
        "{what} leaks a Server header"
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c09_security_headers_present() {
    let home = temp_home("c09-headers");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_gist(&home);
    // Pages, assets, the health probe, a 404 and a 405 all carry them.
    for path in [
        "/",
        "/feed",
        "/story/1",
        "/topics",
        "/search",
        "/about",
        "/assets/ui.css",
        "/assets/ui.js",
        "/assets/boot.js",
        "/healthz",
        "/nope",
    ] {
        let r = req(&srv.base, "GET", path);
        assert_security_headers(&r, &format!("GET {path}"));
    }
    let r = req(&srv.base, "POST", "/api/save");
    assert_eq!(r.status, 405);
    assert_security_headers(&r, "POST /api/save");
}

/// C09: the CSP is static and script-src is 'self' only - no
/// 'unsafe-inline', no 'unsafe-eval', no data: script source - and the
/// rendered pages give it nothing to block: every <script> tag is an
/// external src= include, and no inline event handlers or style
/// attributes exist anywhere.
#[cfg(feature = "cloud")]
#[test]
fn c09_csp_no_inline_script() {
    let home = temp_home("c09-csp");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_gist(&home);
    let feed = req(&srv.base, "GET", "/feed");
    let csp = header_of(&feed, "content-security-policy").expect("CSP on /feed");
    assert!(
        csp.contains("script-src 'self'"),
        "scripts from 'self' only: {csp}"
    );
    assert!(!csp.contains("unsafe-inline"), "no unsafe-inline: {csp}");
    assert!(!csp.contains("unsafe-eval"), "no unsafe-eval: {csp}");
    assert!(
        !csp.contains("default-src 'self' data: 'unsafe"),
        "no data: scripts: {csp}"
    );
    for path in ["/", "/feed", "/story/1", "/topics", "/search", "/about"] {
        let body = req(&srv.base, "GET", path).body;
        // Every <script ...> tag is an external include: nothing after
        // "<script" may carry inline content.
        for frag in body.split("<script").skip(1) {
            let tag = frag.split('>').next().unwrap_or("");
            assert!(
                tag.contains(" src=") && !tag.contains('<'),
                "{path} carries an inline <script>: {tag}"
            );
        }
        for banned in [
            "onclick=",
            "onchange=",
            "onload=",
            "onerror=",
            " onsubmit=",
            "javascript:",
        ] {
            assert!(!body.contains(banned), "{path} carries {banned}");
        }
        assert!(!body.contains("<style"), "{path} carries a <style> block");
        assert!(!body.contains(" style="), "{path} carries an inline style");
    }
}

/// C09: the /search token bucket. The default allowance is 30 requests
/// per minute per client: the first 30 answer 200, the bucket then
/// refuses with the custom 429 page (Retry-After, no trace), while the
/// catch-all bucket on other routes is untouched.
#[cfg(feature = "cloud")]
#[test]
fn c09_rate_limiter_returns_429() {
    let home = temp_home("c09-rate");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    for i in 0..30 {
        let r = req(&srv.base, "GET", "/search?q=moon");
        assert_eq!(r.status, 200, "search request {i} is within the allowance");
    }
    // Past the allowance the bucket refuses. The last of a 40-request
    // burst is 429 no matter how slow the burst ran (refill is 0.5/s).
    let mut refused = 0;
    let mut last = 0u16;
    for _ in 30..40 {
        let r = req(&srv.base, "GET", "/search?q=moon");
        last = r.status;
        if r.status == 429 {
            refused += 1;
            assert!(
                header_of(&r, "retry-after").is_some(),
                "the 429 carries Retry-After"
            );
            assert!(
                r.body.contains("Too many requests") && r.body.contains("Back to the feed"),
                "the 429 is the custom page"
            );
            for banned in [".rs", "/home", "stack", "panic"] {
                assert!(!r.body.contains(banned), "the 429 page leaks {banned}");
            }
        } else {
            assert_eq!(r.status, 200, "search answers 200 or 429, got {}", r.status);
        }
    }
    assert_eq!(last, 429, "the burst ends refused");
    assert!(
        refused >= 5,
        "the burst is actually refused ({refused} 429s)"
    );
    // The catch-all bucket is separate: other routes keep answering.
    assert_eq!(
        req(&srv.base, "GET", "/feed").status,
        200,
        "the feed is unaffected"
    );
    assert_eq!(
        req(&srv.base, "GET", "/healthz").status,
        200,
        "health is unaffected"
    );
}

/// C09: the custom error pages (404, 405) carry no stack trace, no path
/// and no internals - just the heading, one plain sentence and the way
/// back - under the full security header set.
#[cfg(feature = "cloud")]
#[test]
fn c09_error_no_stacktrace() {
    let home = temp_home("c09-errors");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    for (method, path, want) in [
        ("GET", "/nope", 404),
        ("GET", "/story/999999", 404),
        ("GET", "/api/story/1", 404),
        ("POST", "/feed", 405),
        ("OPTIONS", "/api/save", 405),
    ] {
        let r = req(&srv.base, method, path);
        assert_eq!(r.status, want, "{method} {path}");
        assert!(
            r.headers.contains("content-type: text/html"),
            "{method} {path} answers an HTML page"
        );
        assert_security_headers(&r, &format!("{method} {path}"));
        for banned in [
            ".rs",
            "/home",
            "stack",
            "panic",
            "thread '",
            "RUST_BACKTRACE",
            "src/",
        ] {
            assert!(
                !r.body.contains(banned),
                "{method} {path} leaks \"{banned}\" in the error page"
            );
        }
        assert!(
            r.body.contains("Back to the feed"),
            "{method} {path} offers the way back"
        );
    }
}

// ---- C10: the admin plane and the minimal public health ----

/// C10: a cloud config with an explicit admin port (the tests never share
/// the default 8183 with each other).
#[cfg(feature = "cloud")]
fn c10_config(admin_port: u16) -> String {
    format!(
        "profile = \"cloud\"\n[scheduler]\nenabled = \"false\"\n[cloud]\nadmin_port = \"{admin_port}\"\n"
    )
}

/// C10: serve with an explicit admin port and (optionally) the admin
/// token, capturing stderr so a test can assert the token never reaches
/// the log. Returns the public server, the admin base URL and the log
/// path.
#[cfg(feature = "cloud")]
fn start_admin(
    home: &Path,
    config: &str,
    admin_port: u16,
    token: Option<&str>,
) -> (Server, String, PathBuf) {
    std::fs::write(home.join("config.toml"), config).unwrap();
    let init = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["init"])
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run init");
    assert!(
        init.status.success(),
        "init: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    let port = free_port();
    let log = home.join("serve.log");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"));
    cmd.args(["serve", &format!("127.0.0.1:{port}")])
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            std::fs::File::create(&log).expect("create serve log"),
        ));
    if let Some(token) = token {
        cmd.env("RAINBOW_ADMIN_TOKEN", token);
    }
    let child = cmd.spawn().expect("spawn serve");
    let base = format!("http://127.0.0.1:{port}");
    let admin_base = format!("http://127.0.0.1:{admin_port}");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let admin_up = TcpStream::connect(("127.0.0.1", admin_port)).is_ok();
        if probe(port) && admin_up {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "server or admin port did not come up"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    (
        Server {
            child,
            base,
            home: home.to_path_buf(),
        },
        admin_base,
        log,
    )
}

/// C10: seed the numbers the admin stats must show - one month-to-date
/// usage row at 84% of the $25 cap and one story awaiting a model gist
/// (a non-fixture source, so the backlog count sees it).
#[cfg(feature = "cloud")]
fn seed_admin_numbers(home: &Path) {
    let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
    conn.execute(
        "INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',1200,80,21.0,strftime('%s','now'))",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,source,topic,body,significance,revision,published,created) VALUES('https://example.invalid/c10','C10 seed','C10 Test Wire','world',?1,5,1,strftime('%s','now'),strftime('%s','now'))",
        rusqlite::params!["x".repeat(200)],
    )
    .unwrap();
}

/// C10: the public health probe is minimal - exactly `{"ok":true,
/// "version":"..."}` and nothing else (cloud-plan.md §3.5): no DB, no
/// budget, no path, no address. The local build keeps its plain "ok".
#[cfg(feature = "cloud")]
#[test]
fn c10_public_healthz_minimal() {
    let home = temp_home("c10-healthz");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    let r = req(&srv.base, "GET", "/healthz");
    assert_eq!(r.status, 200);
    assert!(
        r.headers.contains("content-type: application/json"),
        "healthz is JSON: {}",
        r.headers
    );
    let v: serde_json::Value = serde_json::from_str(&r.body).expect("healthz parses");
    assert_eq!(
        v.as_object().map(serde_json::Map::len),
        Some(2),
        "exactly two keys: {}",
        r.body
    );
    assert_eq!(v["ok"], serde_json::json!(true));
    assert_eq!(v["version"], serde_json::json!(env!("CARGO_PKG_VERSION")));
    for banned in [
        "sqlite",
        "budget",
        "db",
        "/home",
        "127.0.0.1",
        "8183",
        ".rs",
        "src/",
    ] {
        assert!(
            !r.body.contains(banned),
            "healthz leaks \"{banned}\": {}",
            r.body
        );
    }
    // HEAD answers the same probe without a body.
    let h = req(&srv.base, "HEAD", "/healthz");
    assert_eq!(h.status, 200);
    assert!(h.body.is_empty(), "HEAD carries no body");
}

/// C10: the public `/stats` stays removed in the cloud build (C01/C02
/// compiled it out; C10 keeps it that way - the ops numbers live on the
/// loopback admin port only).
#[cfg(feature = "cloud")]
#[test]
fn c10_public_stats_404() {
    let home = temp_home("c10-stats404");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    assert_eq!(req(&srv.base, "GET", "/stats").status, 404);
    assert_eq!(req(&srv.base, "GET", "/admin/stats").status, 404);
}

/// C10: with `RAINBOW_ADMIN_TOKEN` set, every admin endpoint demands it
/// (401 without or wrong, 200 with), and the token never reaches the log.
#[cfg(feature = "cloud")]
#[test]
fn c10_admin_requires_token() {
    let home = temp_home("c10-token");
    let admin_port = free_port();
    // A synthetic value for the test; never a real secret anywhere.
    let token = "c10-test-token";
    let (_srv, admin_base, log) =
        start_admin(&home, &c10_config(admin_port), admin_port, Some(token));
    for path in ["/admin/stats", "/admin/readyz", "/admin/metrics"] {
        let none = req(&admin_base, "GET", path);
        assert_eq!(none.status, 401, "{path} without a token");
        assert!(none.body.contains("unauthorized"), "{path} says why");
        let wrong = req_with(
            &admin_base,
            "GET",
            path,
            &[("x-rainbow-admin-token", "not-the-token")],
        );
        assert_eq!(wrong.status, 401, "{path} with a wrong token");
        let ok = req_with(
            &admin_base,
            "GET",
            path,
            &[("x-rainbow-admin-token", token)],
        );
        assert_eq!(ok.status, 200, "{path} with the token");
    }
    // The token never appears in the serve log (cloud-plan.md §3.5).
    let log_text = std::fs::read_to_string(&log).unwrap();
    assert!(!log_text.contains(token), "the token must never be logged");
}

/// C10: the admin listener binds loopback only - it answers on the admin
/// port over 127.0.0.1, never on the public port, and the listening
/// socket itself is 127.0.0.1-bound (the Linux /proc view pins the
/// address, not just the code path).
#[cfg(feature = "cloud")]
#[test]
fn c10_admin_bound_loopback() {
    let home = temp_home("c10-loopback");
    let admin_port = free_port();
    let (srv, admin_base, _log) = start_admin(&home, &c10_config(admin_port), admin_port, None);
    // The admin plane answers on its own loopback port...
    assert_eq!(req(&admin_base, "GET", "/admin/stats").status, 200);
    // ...and the public port knows nothing about it.
    for path in ["/admin", "/admin/stats", "/admin/readyz", "/admin/metrics"] {
        assert_eq!(
            req(&srv.base, "GET", path).status,
            404,
            "{path} must not be registered on the public port"
        );
    }
    // The listening socket for the admin port is 127.0.0.1-bound (0100007F
    // in /proc/net/tcp), never 0.0.0.0 (00000000). Skipped where /proc is
    // not available; the bind-address unit test pins the code path.
    if let Ok(proc) = std::fs::read_to_string("/proc/net/tcp") {
        let needle = format!(":{admin_port:04X}");
        // /proc/net/tcp fields: sl, local_address, rem_address, st.
        let fields = |line: &str| {
            let mut f = line.split_whitespace();
            f.next();
            let local = f.next().unwrap_or("").to_string();
            f.next();
            let state = f.next().unwrap_or("").to_string();
            (local, state)
        };
        let listening = proc.lines().any(|line| {
            let (local, state) = fields(line);
            state == "0A" && local.ends_with(&needle)
        });
        assert!(listening, "the admin port should be listening");
        let loopback_only = proc.lines().all(|line| {
            let (local, state) = fields(line);
            state != "0A" || !local.ends_with(&needle) || local.starts_with("0100007F:")
        });
        assert!(
            loopback_only,
            "the admin port must listen on 127.0.0.1 only"
        );
    }
}

/// C10: the admin stats carry the owner's numbers - month-to-date model
/// spend vs the $25/month cap, percent used, the stories-awaiting-gist
/// backlog - plus the rest of the §9 surface, and nothing reader-side.
#[cfg(feature = "cloud")]
#[test]
fn c10_admin_stats_have_owner_numbers() {
    let home = temp_home("c10-owner-numbers");
    let admin_port = free_port();
    let (_srv, admin_base, _log) = start_admin(&home, &c10_config(admin_port), admin_port, None);
    seed_admin_numbers(&home);
    let r = req(&admin_base, "GET", "/admin/stats");
    assert_eq!(r.status, 200);
    assert!(
        r.headers.contains("content-type: application/json"),
        "{}",
        r.headers
    );
    assert!(
        r.headers.contains("cache-control: no-store"),
        "stats are never cached: {}",
        r.headers
    );
    let v: serde_json::Value = serde_json::from_str(&r.body).expect("stats parse");
    // The owner numbers (cloud-plan.md §9, $25/month cap decision).
    assert_eq!(v["budget"]["month_spend_usd"], serde_json::json!(21.0));
    assert_eq!(v["budget"]["monthly_cap_usd"], serde_json::json!(25.0));
    assert_eq!(v["budget"]["percent_used"].as_f64(), Some(84.0));
    assert_eq!(v["budget"]["state"], serde_json::json!("near_limit"));
    assert_eq!(v["budget"]["gist_backlog"], serde_json::json!(1));
    assert_eq!(v["assets"], serde_json::json!(0), "the cloud has no images");
    assert!(v["db_bytes"].as_u64().unwrap_or(0) > 0, "database size");
    assert!(v["uptime_secs"].is_number());
    assert_eq!(v["version"], serde_json::json!(env!("CARGO_PKG_VERSION")));
    assert!(v["routes"].is_array());
    assert!(v["cache"]["hit_ratio_percent"].is_number());
    assert!(v["jobs"]["queued"].is_number());
    assert_eq!(v["provider"]["month_calls"].as_i64(), Some(1));
    assert!(v["recent_errors"].is_array());
    assert!(v["last_ingest"].as_i64().unwrap_or(0) > 0);
    // Privacy: no address, no path, no story URL or text anywhere.
    for banned in ["127.0.0.1", "0.0.0.0", "sqlite", "/home", "example.invalid"] {
        assert!(
            !r.body.contains(banned),
            "stats leak \"{banned}\" in the response"
        );
    }
    // Readiness answers, metrics scrape.
    let ready = req(&admin_base, "GET", "/admin/readyz");
    assert_eq!(ready.status, 200);
    assert!(ready.body.contains("\"ok\":true"), "{}", ready.body);
    let m = req(&admin_base, "GET", "/admin/metrics");
    assert_eq!(m.status, 200);
    assert!(m.headers.contains("text/plain"), "{}", m.headers);
    assert!(
        m.body.contains("rainbow_budget_month_spend_usd 21"),
        "{}",
        m.body
    );
    assert!(m.body.contains("rainbow_gist_backlog 1"), "{}", m.body);
}

/// C10: `rainbow-cloud admin stats` prints the human summary straight
/// from the local database (works over SSH), and an unknown subcommand
/// is a usage error.
#[cfg(feature = "cloud")]
#[test]
fn c10_admin_stats_cli_prints_summary() {
    let home = temp_home("c10-cli");
    std::fs::write(home.join("config.toml"), CLOUD_CONFIG).unwrap();
    let init = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["init"])
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run init");
    assert!(
        init.status.success(),
        "init: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    seed_admin_numbers(&home);
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["admin", "stats"])
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .env_remove("RAINBOW_ADMIN_TOKEN")
        .output()
        .expect("run admin stats");
    assert!(
        out.status.success(),
        "admin stats: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))),
        "{text}"
    );
    assert!(
        text.contains("month spend $21.00 of $25.00 cap (84.0% used)"),
        "{text}"
    );
    assert!(text.contains("state near_limit"), "{text}");
    assert!(text.contains("backlog awaiting a model gist: 1"), "{text}");
    assert!(text.contains("last ingest:"), "{text}");
    assert!(text.contains("assets: 0"), "{text}");
    assert!(text.contains("admin port"), "{text}");
    let bad = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["admin", "nope"])
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run admin nope");
    assert!(!bad.status.success(), "an unknown subcommand fails");
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("usage: rainbow-cloud admin stats"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
}

// ---- C11: the privacy-safe log posture over a real socket ----

/// C11: serve with stderr captured to a file (the JSON log stream), on a
/// config that also exercises the `cloud.log_level` knob end to end.
#[cfg(feature = "cloud")]
fn start_c11(home: &Path, config: &str) -> (Server, PathBuf) {
    std::fs::write(home.join("config.toml"), config).unwrap();
    let init = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["init"])
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run init");
    assert!(
        init.status.success(),
        "init: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    let port = free_port();
    let log = home.join("serve.log");
    let child = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["serve", &format!("127.0.0.1:{port}")])
        .env("RAINBOW_HOME", home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            std::fs::File::create(&log).expect("create serve log"),
        ))
        .spawn()
        .expect("spawn serve");
    let base = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(15);
    while !probe(port) {
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    (
        Server {
            child,
            base,
            home: home.to_path_buf(),
        },
        log,
    )
}

/// C11: SIGTERM the server and wait for it to exit, so the graceful
/// shutdown path (metrics flush, drain) runs. The test reads the log and
/// the database before the Server's Drop removes the home.
#[cfg(feature = "cloud")]
fn stop_gracefully(server: &mut Server) {
    let pid = server.child.id().to_string();
    let status = Command::new("kill")
        .args(["-TERM", &pid])
        .status()
        .expect("send SIGTERM");
    assert!(status.success(), "kill -TERM {pid}");
    let _ = server.child.wait();
}

/// C11: any dotted-quad-looking substring of a log line, so the no-IP
/// assertion scans instead of trusting one address.
#[cfg(feature = "cloud")]
fn dotted_quads(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let mut j = i;
            let mut dots = 0;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                if bytes[j] == b'.' {
                    dots += 1;
                }
                j += 1;
            }
            if dots == 3 && j > i + 3 {
                found.push(text[i..j].to_string());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    found
}

/// C11: the closed field allowlist of a log line (`cloud_logs::LogEvent`).
#[cfg(feature = "cloud")]
const C11_LOG_KEYS: &[&str] = &[
    "ts",
    "level",
    "event",
    "route",
    "status",
    "duration_ms",
    "bytes",
    "cache",
    "reason",
    "month_spend_usd",
    "monthly_cap_usd",
    "percent_used",
    "port",
];

/// C11: every line the cloud service writes is one JSON object from the
/// closed field set, carrying a collapsed route label, a status and the
/// cache state - and never a query string, a user agent, a header, a body,
/// an address or a secret. The requests below deliberately carry a query,
/// a custom user agent and a 404/405 pair, the surfaces where a careless
/// access log would leak.
#[cfg(feature = "cloud")]
#[test]
fn c11_log_lines_redacted() {
    let home = temp_home("c11-logs");
    let config =
        "profile = \"cloud\"\n[scheduler]\nenabled = \"false\"\n[cloud]\nlog_level = \"debug\"\n";
    let (mut srv, log) = start_c11(&home, config);
    // A spread of the surfaces: a page, a sealed story, the first static
    // asset (sampled 1-in-100, so position 1 logs), a query, a 404, a 405.
    assert_eq!(req(&srv.base, "GET", "/feed").status, 200);
    assert_eq!(req(&srv.base, "GET", "/story/1").status, 200);
    assert_eq!(req(&srv.base, "GET", "/assets/ui.css").status, 200);
    assert_eq!(
        req_with(
            &srv.base,
            "GET",
            "/search?q=moon&x=1",
            &[("User-Agent", "c11-secret-agent/1.0")]
        )
        .status,
        200
    );
    assert_eq!(req(&srv.base, "GET", "/definitely-not-here").status, 404);
    assert_eq!(req(&srv.base, "POST", "/feed").status, 405);
    stop_gracefully(&mut srv);
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(!text.trim().is_empty(), "the log stream is not silent");
    let mut request_lines = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: serde_json::Value = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("log line is not JSON ({e}): {line}"));
        let obj = v.as_object().expect("every log line is an object");
        for key in obj.keys() {
            assert!(
                C11_LOG_KEYS.contains(&key.as_str()),
                "log key \"{key}\" is outside the closed allowlist: {line}"
            );
        }
        assert!(
            obj.contains_key("ts") && obj.contains_key("level") && obj.contains_key("event"),
            "every line carries ts, level and event: {line}"
        );
        if obj["event"] == "request" {
            request_lines += 1;
            assert!(
                obj["route"].is_string(),
                "request lines carry the route: {line}"
            );
            assert!(
                obj["status"].is_number(),
                "request lines carry the status: {line}"
            );
        }
    }
    assert!(
        request_lines >= 5,
        "the served requests logged, got {request_lines}"
    );
    // The reader-side surfaces never reach the journal.
    for banned in [
        "q=moon",
        "c11-secret-agent",
        "User-Agent",
        "user-agent",
        "moon",
        "x=1",
    ] {
        assert!(
            !text.contains(banned),
            "the log leaks \"{banned}\" (query, user agent or header echo)"
        );
    }
}

/// C11: no IP address of any kind appears in the cloud log stream - not
/// the client's, not the bind address, not one smuggled through a query -
/// and the startup line carries the port only (the log posture has no IP
/// field at all).
#[cfg(feature = "cloud")]
#[test]
fn c11_no_ip_in_logs() {
    let home = temp_home("c11-noip");
    let (mut srv, log) = start_c11(&home, CLOUD_CONFIG);
    // Requests from loopback with a query that looks like an address.
    assert_eq!(req(&srv.base, "GET", "/feed").status, 200);
    assert_eq!(
        req_with(&srv.base, "GET", "/search?q=203.0.113.9", &[]).status,
        200
    );
    assert_eq!(req(&srv.base, "GET", "/healthz").status, 200);
    stop_gracefully(&mut srv);
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(
        dotted_quads(&text).is_empty(),
        "the log carries an IP-like address: {:?}",
        dotted_quads(&text)
    );
    for banned in ["127.0.0.1", "203.0.113.9", "q=203"] {
        assert!(!text.contains(banned), "the log leaks \"{banned}\"");
    }
    // The startup event is there, with the port and no address.
    let start: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("\"serve_start\""))
        .collect();
    assert_eq!(start.len(), 1, "exactly one serve_start line: {start:?}");
    let v: serde_json::Value = serde_json::from_str(start[0]).unwrap();
    assert!(
        v["port"].is_number(),
        "serve_start carries the port: {}",
        start[0]
    );
    assert!(v.get("route").is_none(), "serve_start carries no route");
}

/// C11: a graceful stop rolls the day's request metrics into SQLite
/// `ops_metrics`, so `admin stats` sees them without waiting for the UTC
/// day to turn. Aggregate numbers only: route labels, counts, bytes.
#[cfg(feature = "cloud")]
#[test]
fn c11_ops_metrics_rollup_flushed() {
    let home = temp_home("c11-rollup");
    let (mut srv, _log) = start_c11(&home, CLOUD_CONFIG);
    assert_eq!(req(&srv.base, "GET", "/feed").status, 200);
    assert_eq!(req(&srv.base, "GET", "/feed").status, 200);
    assert_eq!(req(&srv.base, "GET", "/story/1").status, 200);
    assert_eq!(req(&srv.base, "GET", "/nope").status, 404);
    stop_gracefully(&mut srv);
    let conn = rusqlite::Connection::open(home.join("rainbow.sqlite3")).unwrap();
    let feed: (i64, i64) = conn
        .query_row(
            "SELECT SUM(requests), MAX(max_ms) FROM ops_metrics WHERE route='/feed'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(feed.0 >= 2, "the feed's requests rolled up: {feed:?}");
    let story: i64 = conn
        .query_row(
            "SELECT requests FROM ops_metrics WHERE route='/story/{id}'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        story >= 1,
        "the sealed story rolled up under its collapsed label"
    );
    let nope: i64 = conn
        .query_row(
            "SELECT requests FROM ops_metrics WHERE route='/nope'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(nope >= 1, "the 404 rolled up too");
    // The story id never survives into a label (route_label collapses it),
    // and no row carries a query or an address.
    let mut stmt = conn.prepare("SELECT route FROM ops_metrics").unwrap();
    let routes: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    for route in routes {
        assert!(
            !route.contains('?') && !route.contains("203.0.113") && !route.contains("127.0.0.1"),
            "a rollup row carries reader data: {route}"
        );
    }
    // `admin stats` shows the rollups without a running server.
    let out = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["admin", "stats"])
        .env("RAINBOW_HOME", &home)
        .env("RAINBOW_SCHEDULER_ENABLED", "false")
        .output()
        .expect("run admin stats");
    assert!(
        out.status.success(),
        "admin stats: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains("route rollups"),
        "admin stats shows the rollups: {text}"
    );
    assert!(text.contains("/feed"), "{text}");
}

// ---- C12: the About/Privacy pages, robots.txt, footer and brand ----

/// C12: the config the About/Privacy pages read their links from (the
/// template placeholders; https and mailto shapes are validate's job).
#[cfg(feature = "cloud")]
const C12_CONFIG: &str = "profile = \"cloud\"\n[scheduler]\nenabled = \"false\"\n\
     [cloud]\nbase_url = \"https://base.invalid\"\n\
     contact_url = \"https://contact.invalid/opt-out\"\n\
     download_url = \"https://download.invalid/releases\"\n";

/// Every absolute http(s) URL the page carries in an href or src, in
/// document order: the "no third-party URLs" assertion's input.
#[cfg(feature = "cloud")]
fn external_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["href=\"", "src=\""] {
        let mut rest = html;
        while let Some(pos) = rest.find(attr) {
            let after = &rest[pos + attr.len()..];
            let Some(end) = after.find('"') else { break };
            let value = &after[..end];
            if value.starts_with("http://") || value.starts_with("https://") {
                out.push(value.to_string());
            }
            rest = &after[end..];
        }
    }
    out
}

/// C24 brand rename (pre-C20 follow-up): the cloud build embeds the
/// Meadow News PWA manifest, so "Add to Home Screen" installs the public
/// brand. The local build keeps the Rainbow manifest (its own serving
/// test in http.rs covers that surface).
#[cfg(feature = "cloud")]
#[test]
fn c24_cloud_manifest_carries_the_public_brand() {
    let home = temp_home("c24-manifest");
    let srv = start(env!("CARGO_BIN_EXE_rainbow-cloud"), &home, Some(C12_CONFIG));
    let m = req(&srv.base, "GET", "/assets/manifest.webmanifest");
    assert_eq!(m.status, 200);
    assert!(
        m.body.contains("\"name\": \"Meadow News\""),
        "the public brand as the install name"
    );
    assert!(
        !m.body.contains("Rainbow"),
        "no Rainbow brand in the cloud manifest"
    );
}

/// C20 (live finding on the first deploy, 2027-01-02): a fresh cloud home
/// must not serve the fictional fixture corpus. `serve` does not seed in
/// the cloud build; the public feed carries only really ingested stories.
/// The demo and the checks still seed explicitly with `init`.
#[cfg(feature = "cloud")]
#[test]
fn c20_fresh_cloud_serve_does_not_seed_fixture_stories() {
    let home = temp_home("c20-fresh-serve");
    std::fs::write(home.join("config.toml"), C12_CONFIG).unwrap();
    let port = free_port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rainbow-cloud"))
        .args(["serve", &format!("127.0.0.1:{port}")])
        .env("RAINBOW_HOME", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn serve");
    let deadline = Instant::now() + Duration::from_secs(15);
    while !probe(port) {
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("fresh cloud serve did not start");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let feed = req(&format!("http://127.0.0.1:{port}"), "GET", "/feed");
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&home);
    assert_eq!(feed.status, 200, "the empty feed still renders");
    assert!(
        !feed.body.contains("class=\"card\""),
        "a fresh cloud home serves no fixture card"
    );
    assert!(
        !feed.body.contains("Fixture Wire") && !feed.body.contains("Moon landing anniversary"),
        "no fictional fixture story reaches the public feed"
    );
}

/// C20 (live finding on the first edge deploy, 2027-01-02): Front Door
/// forwards the public Host (the site host or the endpoint's
/// `*.azurefd.net` default host). The local I07 Host guard answered 403
/// "forbidden host" to those, so the edge could not serve the origin.
/// The cloud build accepts public hosts; the local build keeps its guard
/// unchanged (its own tests cover that).
#[cfg(feature = "cloud")]
#[test]
fn c20_cloud_accepts_public_host_headers() {
    let home = temp_home("c20-public-host");
    let srv = start(env!("CARGO_BIN_EXE_rainbow-cloud"), &home, Some(C12_CONFIG));
    for host in [
        "www.meadow.news",
        "meadow-endpoint-vlm4wdnh7py2m-gpgahrh2gjg0aafz.z01.azurefd.net",
    ] {
        let r = raw_req(
            &srv.base,
            &format!("GET /feed HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        );
        assert_eq!(r.status, 200, "the public host {host} must be served");
        assert!(
            r.body.contains("class=\"card\""),
            "the feed renders for {host}"
        );
    }
}

/// C20 follow-up (owner 2027-01-02): the cloud story page carries the
/// previous / next story ids from the active visit list so the swipe
/// gesture can move through the feed order (the cloud equivalent of the
/// local reader sheet's swipe).
#[cfg(feature = "cloud")]
#[test]
fn c20_cloud_story_page_carries_swipe_neighbors() {
    let home = temp_home("c20-swipe");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    seed_gist(&home);
    let feed = req(&srv.base, "GET", "/feed");
    assert_eq!(feed.status, 200);
    let pos = feed
        .body
        .find("id=\"story-")
        .expect("a feed card to start from");
    let rest = &feed.body[pos + "id=\"story-".len()..];
    let end = rest.find('"').expect("card id terminator");
    let first: i64 = rest[..end].parse().expect("numeric story id");
    let story = req(&srv.base, "GET", &format!("/story/{first}"));
    assert_eq!(story.status, 200);
    let npos = story
        .body
        .find("data-next=\"")
        .expect("the first feed story has a next neighbour");
    let nrest = &story.body[npos + "data-next=\"".len()..];
    let nend = nrest.find('"').expect("data-next terminator");
    let next: i64 = nrest[..nend].parse().expect("numeric next id");
    assert_ne!(next, first);
    let next_story = req(&srv.base, "GET", &format!("/story/{next}"));
    assert_eq!(next_story.status, 200);
    assert!(
        next_story.body.contains(&format!("data-prev=\"{first}\"")),
        "the next story points back to the first"
    );
}

/// C12: the card's HTTP acceptance test. /about carries the philosophy,
/// the gist method, the privacy promises, the download link and the
/// contact link - and nothing third-party.
#[cfg(feature = "cloud")]
#[test]
fn c12_about_page_has_required_sections() {
    let home = temp_home("c12-about");
    let srv = start(env!("CARGO_BIN_EXE_rainbow-cloud"), &home, Some(C12_CONFIG));
    let about = req(&srv.base, "GET", "/about");
    assert_eq!(about.status, 200);
    assert!(
        !about.headers.contains("set-cookie"),
        "the About page sets no cookie"
    );
    // Public brand in the title, heading and footer.
    assert!(
        about.body.contains("<title>About · Meadow News</title>"),
        "the cloud brand in the page title"
    );
    assert!(about.body.contains("About Meadow News"), "the heading");
    // Philosophy, adapted from docs/philosophy.md, in plain words.
    assert!(about.body.contains("What this is"), "what-this-is section");
    assert!(
        about.body.contains("understand the world somewhat better"),
        "the promise"
    );
    // How gists are made, honest to the implemented pipeline.
    assert!(
        about.body.contains("How a gist is made"),
        "gist-method section"
    );
    assert!(about.body.contains("grounded in that text"), "grounding");
    assert!(
        about.body.contains("full article text is discarded"),
        "the discard promise (C06)"
    );
    assert!(
        about.body.contains("opts out of text and data mining"),
        "TDM opt-outs respected (C06)"
    );
    // The privacy promises the posture implements.
    assert!(about.body.contains("What we never do"), "never-do section");
    assert!(
        about
            .body
            .contains("No accounts, no cookies, no tracking and no analytics scripts."),
        "the no-data promises"
    );
    assert!(about.body.contains("href=\"/privacy\""), "the privacy page");
    // Sources and attribution.
    assert!(
        about.body.contains("Sources and attribution"),
        "attribution section"
    );
    // The download link and the opt-out/takedown contact, from config.
    assert!(
        about
            .body
            .contains("href=\"https://download.invalid/releases\""),
        "the download link"
    );
    assert!(
        about
            .body
            .contains("href=\"https://contact.invalid/opt-out\""),
        "the contact link"
    );
    assert!(
        about.body.contains("Opt-out and takedown"),
        "contact section"
    );
    // The canonical link from base_url.
    assert!(
        about
            .body
            .contains("<link rel=\"canonical\" href=\"https://base.invalid/about\">"),
        "the canonical link"
    );
    // No third-party URLs: every absolute URL on the page is one the
    // operator configured, and there are no external scripts or images.
    let allowed = [
        "https://base.invalid/about",
        "https://contact.invalid/opt-out",
        "https://download.invalid/releases",
    ];
    for url in external_urls(&about.body) {
        assert!(
            allowed.contains(&url.as_str()),
            "the About page carries an unconfigured external URL: {url}"
        );
    }
    assert!(
        !about.body.contains("<script src=\"http"),
        "no external scripts"
    );
    assert!(!about.body.contains("<img"), "no images");
}

/// C12: /privacy states the collection posture, /robots.txt is served,
/// the footer links the static pages on every cloud page, and the two
/// static pages seal like the rest of the surface (same window, same
/// bytes, window contract, no cookie).
#[cfg(feature = "cloud")]
#[test]
fn c12_privacy_robots_footer_and_sealing() {
    let home = temp_home("c12-privacy");
    let srv = start(env!("CARGO_BIN_EXE_rainbow-cloud"), &home, Some(C12_CONFIG));
    // The privacy page: the plain-language collection posture.
    let privacy = req(&srv.base, "GET", "/privacy");
    assert_eq!(privacy.status, 200);
    assert!(privacy.body.contains("collects no personal data"), "claim");
    assert!(privacy.body.contains("about 14 days"), "retention honesty");
    assert!(
        privacy
            .body
            .contains("href=\"https://contact.invalid/opt-out\""),
        "contact"
    );
    assert!(
        !privacy.headers.contains("set-cookie"),
        "the privacy page sets no cookie"
    );
    // robots.txt: plain text, allow-all, short cache.
    let robots = req(&srv.base, "GET", "/robots.txt");
    assert_eq!(robots.status, 200);
    assert!(
        robots.headers.contains("content-type: text/plain"),
        "plain text: {}",
        robots.headers
    );
    assert!(robots.body.contains("User-agent: *"), "the directive");
    assert!(robots.body.contains("Allow: /"), "allow-all");
    assert!(
        robots
            .headers
            .contains("cache-control: public, max-age=3600"),
        "cacheable: {}",
        robots.headers
    );
    // The footer links the static pages on the feed and the About page.
    for path in ["/feed", "/about"] {
        let page = req(&srv.base, "GET", path);
        assert!(
            page.body.contains("<footer class=\"site-foot\">"),
            "{path} carries the footer"
        );
        assert!(page.body.contains("href=\"/about\""), "{path} links About");
        assert!(
            page.body.contains("href=\"/privacy\""),
            "{path} links Privacy"
        );
    }
    // The static pages seal: same window, same bytes, same validator,
    // the window contract, and no cookie on any of them.
    for path in ["/about", "/privacy"] {
        let a = req(&srv.base, "GET", path);
        let b = req(&srv.base, "GET", path);
        assert_eq!(a.body, b.body, "{path} sealed bytes");
        assert_eq!(
            header_of(&a, "etag"),
            header_of(&b, "etag"),
            "{path} same validator"
        );
        assert!(
            a.headers
                .contains("cache-control: public, max-age=300, stale-while-revalidate=600"),
            "{path} window contract: {}",
            a.headers
        );
        assert!(!a.headers.contains("set-cookie"), "{path} no cookie");
    }
}

/// C12: with no `[cloud]` URLs configured, the static pages carry
/// plainly-marked placeholders instead of links - no dead link, no
/// address baked into the code.
#[cfg(feature = "cloud")]
#[test]
fn c12_placeholders_without_configured_links() {
    let home = temp_home("c12-placeholders");
    let srv = start(
        env!("CARGO_BIN_EXE_rainbow-cloud"),
        &home,
        Some(CLOUD_CONFIG),
    );
    let about = req(&srv.base, "GET", "/about");
    assert_eq!(about.status, 200);
    assert!(
        about.body.contains("the first release is not out yet"),
        "the download placeholder"
    );
    assert!(
        about
            .body
            .contains("the opt-out and takedown contact address is being set up"),
        "the contact placeholder"
    );
    assert!(
        !about.body.contains("https://"),
        "no external URL while unconfigured"
    );
    let privacy = req(&srv.base, "GET", "/privacy");
    assert!(
        !privacy.body.contains("https://"),
        "no external URL on privacy while unconfigured"
    );
}

/// C12 (local non-regression): the About/Privacy pages and robots.txt are
/// cloud surface; the local build keeps 404ing them and its shell keeps
/// the Rainbow brand with no footer.
#[cfg(not(feature = "cloud"))]
#[test]
fn c12_local_build_does_not_serve_the_cloud_pages() {
    let home = temp_home("c12-local");
    let srv = start(env!("CARGO_BIN_EXE_rainbow"), &home, None);
    for path in ["/about", "/privacy", "/robots.txt"] {
        let r = req(&srv.base, "GET", path);
        assert_eq!(r.status, 404, "local {path} stays 404");
    }
    let feed = req(&srv.base, "GET", "/feed");
    assert!(feed.body.contains("· Rainbow</title>"), "local brand");
    assert!(!feed.body.contains("<footer"), "local shell has no footer");
    assert!(!feed.body.contains("Meadow"), "no cloud brand locally");
}
