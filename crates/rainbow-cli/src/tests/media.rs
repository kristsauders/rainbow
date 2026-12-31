//! media area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::*;
use crate::media::{encode_args, media_kind_for, register_local_asset, valid_dimensions};
use crate::render::{asset_version, boot_version, css_version, js_version};
use rainbow_store::SCHEMA;

#[test]
fn s01_prune_failure_rolls_back_and_assets_cascade() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let old = now() - 100 * 86_400;
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/old','Old','world',1,?1)",
            [old],
        )
        .unwrap();
    let id = conn.last_insert_rowid();
    conn.execute(
            "INSERT INTO assets(story_id,kind,path,width,height,licensed,created) VALUES(?1,'still','1-still.jpg',800,450,1,?2)",
            params![id, now()],
        )
        .unwrap();
    // A failing cleanup statement rolls the whole prune back.
    conn.execute("DROP TABLE feedback", []).unwrap();
    assert!(try_prune_old_at(&conn, 30, now()).is_err());
    let stories: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stories, 1, "failed prune must not delete stories");
    // With the schema repaired, the same prune removes story and asset row.
    conn.execute("CREATE TABLE feedback(id INTEGER PRIMARY KEY, story_id INTEGER, kind TEXT, created INTEGER)", []).unwrap();
    assert_eq!(try_prune_old_at(&conn, 30, now()).unwrap(), 1);
    let assets: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(assets, 0, "orphan asset row cascades with the story");
}

#[test]
fn readable_body_drops_politico_lead_image_caption() {
    // Politico video items store the item title plus an image caption
    // ("<title> lead image") as the entire body and summary: a repeated
    // headline, no article text. That exact shape cleans to empty so
    // the story shows the clean link-only state.
    let title = "What’s next after the Cuba strikes";
    assert_eq!(readable_body(&format!("{title} lead image"), title), "");
    // The match is case-insensitive.
    assert_eq!(readable_body(&format!("{title} LEAD IMAGE"), title), "");
    // Prose that merely mentions a lead image is kept.
    let prose = "The study's lead image shows the reactor at dawn.";
    assert_eq!(readable_body(prose, "Reactor study"), prose);
    // A body that is not the title+caption shape is kept too.
    let mismatch = "A different headline lead image";
    assert_eq!(
        readable_body(mismatch, "What’s next after the Cuba strikes"),
        mismatch
    );
}

#[test]
fn correction_propagation_marks_changed_body_and_drops_listen_cache() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "CREATE TABLE IF NOT EXISTS listen_cache(key TEXT PRIMARY KEY, segments TEXT NOT NULL)",
        [],
    )
    .unwrap();
    let mk = |body: &str| Story {
        id: 0,
        url: "https://ex.com/c".into(),
        title: "Event".into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &mk("Original text here.")).unwrap();
    conn.execute(
        "INSERT INTO listen_cache(key,segments) VALUES('1:1:default:1.00','[]')",
        [],
    )
    .unwrap();
    insert_story(&conn, &mk("Corrected text here.")).unwrap();
    let (rev, corr): (i64, i64) = conn
        .query_row(
            "SELECT revision, corrected FROM stories WHERE url='https://ex.com/c'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(rev, 2);
    assert_eq!(corr, 1, "changed body propagates as a correction");
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM listen_cache", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn t32_csp_has_no_unsafe_inline_and_assets_carry_behaviour() {
    assert!(!SECURITY_HEADERS.contains("unsafe-inline"));
    assert!(SECURITY_HEADERS.contains("script-src 'self'"));
    let html = page("T", "<p>x</p>");
    assert!(
        !html.contains("onclick")
            && !html.contains("<style>")
            && !html.contains("<script>(function")
    );
    assert!(
        html.contains("/assets/ui.css")
            && html.contains("/assets/ui.js")
            && html.contains("/assets/boot.js")
    );
    assert!(layout_script().contains("rainbow-theme"));
    for a in [
        "open-sheet",
        "save",
        "unsave",
        "listen",
        "feedback",
        "topic-weight",
        "ask",
        "research",
        "toggle-source",
        "delete-source",
        "add-source",
        "import-opml",
        "remove-preference",
        "add-preference",
        "reset-learning",
        "pair",
        "undo-diary",
    ] {
        assert!(JS.contains(a), "missing handler {a}");
    }
    assert!(JS.contains("data-action"));
}

#[test]
fn ui_assets_are_content_versioned_and_favicon_inlined() {
    // asset_version is stable for identical content and changes with it.
    let v1 = asset_version("hello");
    assert_eq!(v1, asset_version("hello"));
    assert_ne!(v1, asset_version("hello!"));
    assert_eq!(css_version(), asset_version(CSS));
    assert_eq!(js_version(), asset_version(JS));
    // T58: the generated boot script is content-versioned too.
    assert_eq!(boot_version(), asset_version(&layout_script()));
    // The page links content-versioned css/js and boot.js (so a deploy is
    // picked up immediately) and inlines a data-URI favicon (no extra
    // request, no 404). boot.js stays external for the no-inline CSP.
    let html = page("Feed", "<p>x</p>");
    assert!(html.contains(&format!("/assets/ui.css?v={}", css_version())));
    assert!(html.contains(&format!("/assets/ui.js?v={}", js_version())));
    assert!(html.contains(&format!("/assets/boot.js?v={}", boot_version())));
    assert!(html.contains("<link rel=\"icon\" href=\"data:image/svg+xml,"));
}

#[test]
fn x02_unlicensed_and_traversal_assets_are_not_served() {
    assert!(safe_asset_rel("1-still.jpg"));
    assert!(!safe_asset_rel("../secret"));
    assert!(!safe_asset_rel("sub/1-still.jpg"));
    assert!(!safe_asset_rel("..\\secret"));
    assert!(!safe_asset_rel(""));
    let dir = std::env::temp_dir().join(format!("rb-x02u-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO assets(story_id,kind,path,width,height,credit,origin_url,licensed,created) VALUES(1,'still','1-still.jpg',800,450,'','',0,1)",
            [],
        )
        .unwrap();
    assert_eq!(
        assets_html(&conn, 1),
        "",
        "unlicensed assets are never rendered or served"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn x02_asset_alt_column_is_added_to_an_old_db() {
    let dir = std::env::temp_dir().join(format!("rb-x02alt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("old.sqlite3");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
            "CREATE TABLE assets(id INTEGER PRIMARY KEY, story_id INTEGER NOT NULL, kind TEXT NOT NULL, path TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, credit TEXT DEFAULT '', origin_url TEXT DEFAULT '', licensed INTEGER DEFAULT 0, created INTEGER NOT NULL);\nINSERT INTO assets(story_id,kind,path,width,height,created) VALUES(1,'still','1-still.jpg',800,450,1);",
        )
        .unwrap();
    migrate(&path, &conn).unwrap();
    let has_alt: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('assets') WHERE name='alt'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(has_alt, 1, "existing assets table gains alt column");
    let alt: String = conn
        .query_row("SELECT alt FROM assets LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(alt, "", "old rows default to empty alt");
    migrate(&path, &conn).unwrap(); // idempotent
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn x02_assets_are_local_encoded_and_dimension_bounded() {
    assert_eq!(
        media_kind_for("https://example.com/a.jpg?x=1"),
        Some("still")
    );
    assert_eq!(
        media_kind_for("https://example.com/clip.MP4"),
        Some("video")
    );
    assert_eq!(media_kind_for("https://example.com/doc.pdf"), None);
    assert!(encode_args("still", "in", "out").is_some());
    assert!(encode_args("video", "in", "out").is_some());
    assert!(encode_args("gif", "in", "out").is_none());
    assert!(valid_dimensions(800, 450));
    assert!(!valid_dimensions(0, 450));
    assert!(!valid_dimensions(9999, 450));
    let dir = std::env::temp_dir().join(format!("rb-x02-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let id = register_local_asset(
        &conn,
        7,
        "still",
        "7-still.jpg",
        800,
        450,
        "Example Press",
        "A researcher holds a lunar sample",
        "https://example.com/a.jpg",
    )
    .unwrap();
    assert_eq!(id, 1);
    let html = assets_html(&conn, 7);
    assert!(
            html.contains(
                "<img src=\"/media/1\" width=\"800\" height=\"450\" alt=\"A researcher holds a lunar sample\""
            ),
            "{html}"
        );
    assert!(html.contains("Example Press"));
    assert!(!html.contains("autoplay"));
    let decorative = register_local_asset(
        &conn,
        7,
        "still",
        "7-deco.jpg",
        800,
        450,
        "",
        "",
        "https://example.com/deco.jpg",
    )
    .unwrap();
    assert_eq!(decorative, 2);
    let html2 = assets_html(&conn, 7);
    assert!(
        html2.contains("alt=\"\""),
        "omitted alt renders decorative empty alt: {html2}"
    );
    assert!(!html2.contains("Story image"));
    assert!(register_local_asset(&conn, 7, "video", "7-video.mp4", 10, 10, "", "", "").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
