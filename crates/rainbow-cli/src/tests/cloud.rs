//! C01 tests: the cloud build profile lock. The gates the `rainbow-cloud`
//! binary enforces at startup are pure config checks in `rainbow-config`,
//! so these run in both builds; `scripts/cloud_check.sh` additionally
//! exercises the compiled cloud binary end to end (build with
//! `--features cloud`, refuse a local profile, refuse images on, serve).
use rainbow_config::{cloud_posture_errors, parse_config, profile, require_cloud_profile};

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
