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

// Owner 2027-01-01: the Lemmy thread adapter (feature.lemmy_threads).

#[test]
fn lemmy_post_ref_maps_only_post_urls() {
    assert_eq!(
        lemmy_post_ref("https://lemmy.world/post/56411636"),
        Some(("lemmy.world", "56411636"))
    );
    // Not Lemmy post URLs: the generic article path keeps them. Other
    // news sites use /post/ paths too (abc7ny), so only the mapped
    // instances qualify.
    assert_eq!(lemmy_post_ref("https://lemmy.world/wiki/something"), None);
    assert_eq!(lemmy_post_ref("https://abc7ny.com/post/12"), None);
    assert_eq!(lemmy_post_ref("https://example.com/post/12"), None);
    assert_eq!(lemmy_post_ref("http://lemmy.world/post/12"), None);
    assert_eq!(lemmy_post_ref("https://lemmy.world/post/12/extra"), None);
    assert_eq!(lemmy_post_ref("https://lemmy.world/post/abc"), None);
    assert_eq!(lemmy_post_ref("https://user@lemmy.world/post/12"), None);
}

#[test]
fn lemmy_thread_formatter_orders_comments_and_drops_removed() {
    // Real /api/v3/comment/list shape: the text is on comment.content and
    // the score on the wrapper's counts, not on the comment object.
    let v = json!({
        "post_view": {"post": {
            "name": "How to open a file in Emacs",
            "body": "I keep fumbling the keybinding.",
            "url": "https://example.com/emacs-tip"
        }},
        "comments": [
            {"comment": {"content": "Use C-x C-f. It is the classic way and works everywhere.", "removed": false, "deleted": false}, "counts": {"score": 12}},
            {"comment": {"content": "M-x find-file also works if you prefer the name over the chord.", "removed": false, "deleted": false}, "counts": {"score": 30}},
            {"comment": {"content": "removed spam", "removed": true, "deleted": false}, "counts": {"score": 5}},
            {"comment": {"content": "deleted by author", "removed": false, "deleted": true}, "counts": {"score": 9}},
            {"comment": {"content": "   ", "removed": false, "deleted": false}, "counts": {"score": 1}}
        ]
    });
    let out = format_lemmy_thread(&v).expect("thread formats");
    assert!(
        out.starts_with("How to open a file in Emacs"),
        "title leads"
    );
    assert!(
        out.contains("I keep fumbling the keybinding."),
        "post body stored"
    );
    assert!(
        out.contains("(Link: https://example.com/emacs-tip)"),
        "link named"
    );
    let top = out.find("M-x find-file").expect("top comment");
    let second = out.find("Use C-x C-f").expect("second comment");
    assert!(top < second, "comments ordered by score");
    assert!(
        !out.contains("removed spam") && !out.contains("deleted by author"),
        "removed/deleted dropped"
    );
    assert!(!out.contains("   \n"), "blank comments dropped");
}

#[test]
fn lemmy_thread_formatter_needs_something_beyond_the_headline() {
    // A title-only link post: no body, no comments -> None, so the story
    // keeps its feed description instead of storing a bare title.
    let v = json!({
        "post_view": {"post": {"name": "Look at this", "body": "", "url": "https://example.com/pic.jpg"}},
        "comments": []
    });
    assert!(format_lemmy_thread(&v).is_none());
    // With a body it formats.
    let v2 = json!({
        "post_view": {"post": {"name": "Look at this", "body": "The caption carries context.", "url": ""}},
        "comments": []
    });
    assert!(format_lemmy_thread(&v2).is_some());
}

#[test]
fn lemmy_thread_formatter_caps_comments() {
    let mut comments = Vec::new();
    for i in 0..20 {
        comments.push(json!({"comment": {
            "content": format!("Comment number {i} with enough text to be kept by the formatter."),
            "removed": false, "deleted": false
        }, "counts": {"score": 100 - i}}));
    }
    let v = json!({
        "post_view": {"post": {"name": "Busy thread", "body": "", "url": ""}},
        "comments": comments
    });
    let out = format_lemmy_thread(&v).expect("formats");
    assert!(out.contains("Comment number 0"), "top kept");
    assert!(
        !out.contains("Comment number 19"),
        "tail dropped by the 12 cap"
    );
    assert!(out.contains("Comment number 11"), "twelfth kept");
}

// Owner 2027-01-01: lead-image format sniffing (feature.images).

#[test]
fn image_magic_only_passes_real_still_images() {
    use crate::media::image_magic;
    assert_eq!(image_magic(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]), Some("jpeg"));
    assert_eq!(
        image_magic(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
        Some("png")
    );
    let webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
    assert_eq!(image_magic(&webp), Some("webp"));
    let avif = b"\0\0\0 ftypavif".to_vec();
    assert_eq!(image_magic(&avif), Some("avif"));
    // svg, html, gif, truncations: refused.
    assert_eq!(
        image_magic(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>"),
        None
    );
    assert_eq!(image_magic(b"GIF89a"), None);
    assert_eq!(image_magic(&[0xFF, 0xD8]), None);
    assert_eq!(image_magic(b""), None);
}
