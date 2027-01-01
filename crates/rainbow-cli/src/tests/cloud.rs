//! C01 tests: the cloud build profile lock. The gates the `rainbow-cloud`
//! binary enforces at startup are pure config checks in `rainbow-config`,
//! so these run in both builds; `scripts/cloud_check.sh` additionally
//! exercises the compiled cloud binary end to end (build with
//! `--features cloud`, refuse a local profile, refuse images on, serve).
use rainbow_config::{cloud_posture_errors, parse_config, profile, require_cloud_profile};
// C03: the topics-page unit tests run only in the cloud build (the page
// itself is cloud-only), so the import is gated with them.
#[cfg(feature = "cloud")]
use rusqlite::Connection;

#[test]
fn c01_cloud_binary_requires_cloud_profile() {
    // The cloud build runs only on an explicit `profile = "cloud"`.
    let (entries, _) = parse_config("profile = \"cloud\"\n[ui]\ntheme = \"auto\"\n");
    assert!(require_cloud_profile(&entries).is_ok());
    // A local profile, a missing profile, or an invalid value all refuse,
    // and the error names the key plainly (no paths, no secrets).
    let (entries, _) = parse_config("profile = \"local\"\n");
    let err = require_cloud_profile(&entries).unwrap_err();
    assert!(err.contains("profile = \"cloud\""), "{err}");
    let (entries, _) = parse_config("[ui]\ntheme = \"auto\"\n");
    assert!(require_cloud_profile(&entries).is_err(), "missing profile");
    let (entries, _) = parse_config("profile = \"banana\"\n");
    assert!(require_cloud_profile(&entries).is_err(), "invalid profile");
    // The local build keeps its default: absent means `local`, and the
    // local build accepts either value (cloud-plan.md §3.1).
    let (entries, _) = parse_config("[ui]\ntheme = \"auto\"\n");
    assert_eq!(profile(&entries).unwrap(), "local");
    let (entries, _) = parse_config("profile = \"cloud\"\n");
    assert_eq!(profile(&entries).unwrap(), "cloud");
    let (entries, _) = parse_config("profile = \"banana\"\n");
    assert!(profile(&entries).is_err(), "invalid value is named");
}

#[test]
fn c01_cloud_profile_rejects_images_on() {
    // The cloud serves no images: the feature flag and the image fetch
    // job are posture violations; the errors name the keys plainly.
    let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"on\"\n");
    let errors = cloud_posture_errors(&entries);
    assert!(
        errors.iter().any(|e| e.contains("feature.images")),
        "{errors:?}"
    );
    let (entries, _) = parse_config("profile = \"cloud\"\n[fetch]\nimages.enabled = \"1\"\n");
    let errors = cloud_posture_errors(&entries);
    assert!(
        errors.iter().any(|e| e.contains("fetch.images.enabled")),
        "{errors:?}"
    );
    // "on" is case-insensitive, like every other feature flag.
    let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"ON\"\n");
    assert!(!cloud_posture_errors(&entries).is_empty(), "ON is on");
    // A clean cloud config has no violations.
    let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"off\"\n");
    assert!(
        cloud_posture_errors(&entries).is_empty(),
        "images off is clean"
    );
    let (entries, _) = parse_config("profile = \"cloud\"\n");
    assert!(
        cloud_posture_errors(&entries).is_empty(),
        "bare cloud config is clean"
    );
}

#[test]
fn c02_cloud_nav_items_are_the_four_public_pages() {
    // C02: the cloud header nav contract. Both builds compile this list;
    // the c02 HTTP tests compare the rendered nav against it, so the
    // markup can never drift from the matrix.
    assert_eq!(
        crate::render::CLOUD_NAV_ITEMS,
        [
            ("Feed", "/feed"),
            ("Topics", "/topics"),
            ("Search", "/search"),
            ("About", "/about"),
        ]
    );
}

#[cfg(not(feature = "cloud"))]
#[test]
fn c02_local_nav_markup_is_pinned() {
    // C02: the local nav keeps every local surface, byte for byte — the
    // cloud trim must not touch it.
    let html = crate::page("T", "x");
    let start = html.find("<nav aria-label=\"Main\">").expect("nav present");
    let end = html[start..]
        .find("</nav>")
        .map(|e| start + e + "</nav>".len())
        .expect("nav closed");
    assert_eq!(
        &html[start..end],
        "<nav aria-label=\"Main\"><a href=\"/feed\">Feed</a><a href=\"/topics\">Topics</a>\
         <a href=\"/saved\">Saved</a><a href=\"/sources\">Sources</a><a href=\"/search\">Search</a>\
         <a href=\"/what-changed\">Changes</a><a href=\"/settings\">Settings</a></nav>"
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c03_cloud_topics_page_has_picker_chip_and_cards() {
    // C03: the cloud /topics page renders the picker, the pre-rendered
    // chip and every story card with its data-topic. The selection lives
    // only in the browser; the page itself never varies per visitor.
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for (topic, title) in [
        ("science", "Fixture picker science story"),
        ("world", "Fixture picker world story"),
        ("retro", "Fixture picker unknown-topic story"),
    ] {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES(?1,?2,'','','Fixture Wire (synthetic)',?3,'en',1760000000,3,1,1,0,0)",
            rusqlite::params![format!("https://fixture.invalid/{topic}"), title, topic],
        )
        .unwrap();
    }
    let html = crate::render::cloud_topics_html(&conn);
    // Picker, chip and cards are all server-rendered.
    assert!(html.contains("id=\"topic-picker\""), "picker present");
    assert!(html.contains("id=\"topic-chip\""), "chip present");
    assert!(
        html.contains("Showing all stories"),
        "chip starts unfiltered"
    );
    for topic in ["science", "world", "retro"] {
        assert!(
            html.contains(&format!("value=\"{topic}\"")),
            "picker row for {topic}"
        );
        assert!(
            html.contains(&format!("data-topic=\"{topic}\"")),
            "card carries {topic}"
        );
        assert!(
            html.contains(&format!("href=\"/feed?topic={topic}\"")),
            "card keeps the ?topic= link for {topic}"
        );
    }
    // Curated description for a known topic, honest fallback otherwise.
    assert!(html.contains("Science and research"), "known topic blurb");
    assert!(
        html.contains("Stories tagged retro"),
        "unknown topic fallback"
    );
    // Live counts with the story/stories wording.
    assert!(html.contains("1 story</span>"), "singular count");
    // Story titles and the noscript fallback are in the page.
    assert!(html.contains("Fixture picker science story"), "story card");
    assert!(html.contains("JavaScript is off"), "noscript note");
    // No inline handlers anywhere on the page (CSP-safe).
    for banned in ["onclick=", "onchange=", "oninput=", "onsubmit="] {
        assert!(!html.contains(banned), "no inline handler {banned}");
    }
}

#[cfg(feature = "cloud")]
#[test]
fn c03_cloud_topics_page_empty_state_has_no_picker() {
    // An empty corpus renders the honest empty line, not a dead picker.
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let html = crate::render::cloud_topics_html(&conn);
    assert!(html.contains("No topics yet"), "empty state");
    assert!(!html.contains("topic-picker"), "no picker without topics");
    assert!(!html.contains("topic-chip"), "no chip without topics");
}
