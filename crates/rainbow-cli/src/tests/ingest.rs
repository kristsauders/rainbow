//! ingest area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::*;
use rainbow_config::ui_defaults_from;
use rainbow_core::{parse_date, strip_tags};
use rainbow_extract::parse_feed;
use rainbow_store::{SCHEMA, StoryWrite, backfill_story_tokens};
use std::fmt::Write as _;

#[test]
fn parse_rss_and_json() {
    let rss = parse_feed(
        "<rss><channel><item><title>Hello &amp; World</title><link>https://ex.com/1</link><description>Summary</description></item></channel></rss>",
        "S",
        "world",
    );
    assert_eq!(rss[0].title, "Hello & World");
    let jf = parse_feed(
        r#"{"items":[{"title":"JSON News","url":"https://ex.com/2","summary":"s","content_text":"body text"}]}"#,
        "S",
        "world",
    );
    assert_eq!(jf[0].body, "body text");
}

#[test]
fn parse_feed_decodes_content_html_entities() {
    // T66: a JSON Feed `content_html` carries HTML entities; they must be
    // decoded like the RSS branch instead of being stored as raw entity text.
    let jf = parse_feed(
        r#"{"items":[{"title":"T","url":"https://ex.com/1","content_html":"<p>Sales &amp; profits rose; the board&#8217;s verdict was final.</p>"}]}"#,
        "S",
        "world",
    );
    assert_eq!(jf.len(), 1);
    let body = &jf[0].body;
    assert!(body.contains("Sales & profits"), "amp decoded: {body}");
    assert!(
        body.contains("board\u{2019}s verdict"),
        "numeric apostrophe decoded: {body}"
    );
    assert!(
        !body.contains("&amp;") && !body.contains("&#8217;"),
        "raw entities leaked into body: {body}"
    );
}

#[test]
fn parse_feed_strips_inline_script_and_style_from_body() {
    // Regression (Hechinger story 753): a feed body can embed a chart
    // widget's inline <script>/<style>; strip_tags keeps the text between
    // tags, so the JS used to leak into the stored body. parse_feed now
    // removes those blocks from the item before any field extraction.
    let rss = parse_feed(
        "<rss><channel><item><title>College closures</title><link>https://ex.com/1</link><content:encoded><![CDATA[<p>College enrollment is decreasing as birthrates fall.</p><script>var x = document.getElementById('chart'); table.src = x;</script><style>.chart{color:red}</style><p>Fewer students means fewer tuition dollars.</p>]]></content:encoded></item></channel></rss>",
        "S",
        "education",
    );
    assert_eq!(rss.len(), 1);
    let body = &rss[0].body;
    assert!(body.contains("College enrollment is decreasing"), "{body}");
    assert!(
        body.contains("Fewer students means fewer tuition dollars"),
        "{body}"
    );
    assert!(
        !body.contains("getElementById")
            && !body.contains("table.src")
            && !body.contains("color:red"),
        "JS/CSS leaked into body: {body}"
    );
    // The description fallback path strips scripts too.
    let rss2 = parse_feed(
        "<rss><channel><item><title>T2</title><link>https://ex.com/2</link><description>Real prose here. <script>alert(1)</script></description></item></channel></rss>",
        "S",
        "world",
    );
    assert!(
        rss2[0].body.contains("Real prose here."),
        "{:?}",
        rss2[0].body
    );
    assert!(!rss2[0].body.contains("alert"), "{:?}", rss2[0].body);
    // The JSON Feed content_html path strips scripts and styles too.
    let jf = parse_feed(
        r#"{"items":[{"title":"T3","url":"https://ex.com/3","content_html":"<p>Prose kept.</p><script>alert(1)</script><style>.x{}</style>"}]}"#,
        "S",
        "world",
    );
    assert_eq!(jf[0].body, "Prose kept.");
}

#[test]
fn parse_feed_decodes_title_entities() {
    // Regression (live 2026-12-30): three stored titles carried raw
    // &#8217; entities (MIT-TR) and rendered as literal "&#8217;"
    // through esc(). The RSS title now goes through plain_text like
    // the summary/body path; the JSON-feed title stays raw (plain
    // text by spec).
    let rss = parse_feed(
        "<rss><channel><item><title>How will we know when we&#8217;ve found life &amp; more?</title><link>https://ex.com/1</link><description>Body prose.</description></item></channel></rss>",
        "S",
        "science",
    );
    assert_eq!(rss.len(), 1);
    assert_eq!(
        rss[0].title, "How will we know when we\u{2019}ve found life & more?",
        "entities decoded: {:?}",
        rss[0].title
    );
    // Markup in a title strips too.
    let rss2 = parse_feed(
        "<rss><channel><item><title>Big <b>News</b> Today</title><link>https://ex.com/2</link><description>Body prose.</description></item></channel></rss>",
        "S",
        "world",
    );
    assert_eq!(rss2[0].title, "Big News Today");
    // A JSON-feed title is plain text: entities there are literal.
    let jf = parse_feed(
        r#"{"items":[{"title":"Literal &amp; stays","url":"https://ex.com/3"}]}"#,
        "S",
        "world",
    );
    assert_eq!(jf[0].title, "Literal &amp; stays");
}

#[test]
fn parse_feed_drops_read_more_link_labels() {
    // EarthSky digest items carry "Read more: <headline>" related-link
    // anchors between sections; the anchor text is navigational, not
    // article prose, and drops at ingest (feed body and summary).
    let rss = parse_feed(
        "<rss><channel><item><title>Night sky guide</title><link>https://ex.com/1</link><content:encoded><![CDATA[<p>Saturn shines in the evening sky. It is the lone bright planet visible at nightfall.</p><p><a href=\"https://ex.com/other\">Read more: Spica, the bright beacon of Virgo</a></p><p>The moon near Antares rewards a look before dawn.</p>]]></content:encoded><description>Guide text. <a href=\"https://ex.com/other\">Read more: Spica</a></description></item></channel></rss>",
        "EarthSky",
        "space",
    );
    assert_eq!(rss.len(), 1);
    let body = &rss[0].body;
    assert!(body.contains("Saturn shines in the evening sky"), "{body}");
    assert!(
        body.contains("The moon near Antares rewards a look before dawn"),
        "{body}"
    );
    assert!(
        !body.contains("Read more") && !body.contains("Spica"),
        "related-link label leaked into body: {body}"
    );
    assert!(
        !rss[0].summary.contains("Read more"),
        "label leaked into summary: {:?}",
        rss[0].summary
    );
    // Ordinary links and prose that merely contains the words stay.
    let rss2 = parse_feed(
        "<rss><channel><item><title>T2</title><link>https://ex.com/2</link><content:encoded><![CDATA[<p>Read the full analysis at <a href=\"https://ex.com/r\">the source</a> for more detail on the finding.</p>]]></content:encoded></item></channel></rss>",
        "S",
        "world",
    );
    assert!(
        rss2[0].body.contains("the source"),
        "ordinary link text kept: {:?}",
        rss2[0].body
    );
    // An anchor without a closing tag is kept (conservative).
    let rss3 = parse_feed(
        "<rss><channel><item><title>T3</title><link>https://ex.com/3</link><content:encoded><![CDATA[<p>Truncated item with <a href=\"https://ex.com/x\">Read more: never closed</p>]]></content:encoded></item></channel></rss>",
        "S",
        "world",
    );
    assert!(
        rss3[0].body.contains("never closed"),
        "unclosed anchor kept: {:?}",
        rss3[0].body
    );
    // EarthSky's label-paragraph shape: <p>Read more:</p> followed by
    // a paragraph holding only the related-headline link; both drop.
    let rss4 = parse_feed(
        "<rss><channel><item><title>T4</title><link>https://ex.com/4</link><content:encoded><![CDATA[<p>Bottom line: Look for bright Venus before sunrise.</p><p>Read more:</p><p><a href=\"https://ex.com/why\">Why is Venus so bright?</a></p><p>It will be at its greatest distance in January.</p>]]></content:encoded></item></channel></rss>",
        "EarthSky",
        "space",
    );
    let body4 = &rss4[0].body;
    assert!(body4.contains("Bottom line"), "{body4}");
    assert!(body4.contains("greatest distance in January"), "{body4}");
    assert!(
        !body4.contains("Read more") && !body4.contains("Why is Venus"),
        "label + headline paragraph leaked: {body4}"
    );
    // A lone-anchor paragraph NOT preceded by a "Read more:" label is
    // kept (the label is what marks the unit navigational).
    let rss5 = parse_feed(
        "<rss><channel><item><title>T5</title><link>https://ex.com/5</link><content:encoded><![CDATA[<p>See also</p><p><a href=\"https://ex.com/arch\">the full archive</a></p>]]></content:encoded></item></channel></rss>",
        "S",
        "world",
    );
    assert!(
        rss5[0].body.contains("the full archive"),
        "unlabelled lone anchor kept: {:?}",
        rss5[0].body
    );
}

#[test]
fn cdata_and_dates() {
    // Regression: BBC titles are CDATA; strip_tags used to eat them.
    assert_eq!(strip_tags("<![CDATA[Hello World]]>"), "Hello World");
    assert_eq!(
        parse_date("Wed, 30 Dec 2026 01:21:28 GMT"),
        parse_date("2026-12-30T01:21:28Z")
    );
    assert!(parse_date("not a date").is_none());
    let rss = parse_feed(
        "<rss><channel><item><title><![CDATA[BBC Story]]></title><link>https://ex.com/bbc</link><description><![CDATA[Desc here]]></description><pubDate>Wed, 30 Dec 2026 01:21:28 GMT</pubDate></item></channel></rss>",
        "BBC",
        "world",
    );
    assert_eq!(rss[0].title, "BBC Story");
    assert_eq!(rss[0].body, "Desc here");
    assert_eq!(
        rss[0].published,
        parse_date("2026-12-30T01:21:28Z").unwrap()
    );
}
/// W05: claim a queued job with a lease; stale leases reclaim; only the
/// current lease owner may commit, atomically and idempotently.

#[test]
fn fill_thin_members_fetches_once_through_the_guarded_path() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let title = "Bridge opens after long crossing debate";
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/a',?1,'Alpha',?2,'world',1,8,1)",
            params![title, "The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region. The debate covered cost and safety for many months before the final decision was made."],
        )
        .unwrap();
    // Thin member whose URL fails the SSRF guard before any network.
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('http://127.0.0.1/blocked',?1,'Beta','thin','world',1,8,1)",
            params![title],
        )
        .unwrap();
    // Raw-SQL seeds bypass insert_story's token maintenance.
    backfill_story_tokens(&conn).unwrap();
    let cluster = comparison_cluster(&conn, &get_story(&conn, 1).unwrap()).unwrap();
    // Disabled: nothing happens.
    fill_thin_members(&conn, &cluster, false);
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM article_texts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "fetch opt-in off: no fetch");
    // Enabled: the blocked URL stores a failure once, no retry, no crash.
    fill_thin_members(&conn, &cluster, true);
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM article_texts WHERE story_id=2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let err: String = conn
        .query_row(
            "SELECT COALESCE(MAX(error),'') FROM article_texts WHERE story_id=2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "one stored attempt: {n}");
    assert!(!err.is_empty(), "the guard's refusal is recorded: {err}");
    fill_thin_members(&conn, &cluster, true);
    let n2: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM article_texts WHERE story_id=2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n2, 1, "a stored failure is not retried");
}

#[test]
fn l03_community_rss_adapter_parses_hn_and_lobsters_fixtures_bounded() {
    // Hacker News RSS: <item> with link + description.
    let hn = r#"<?xml version="1.0"?><rss><channel>
        <item><title>Show HN: a tiny rss reader</title><link>https://news.ycombinator.com/item?id=1</link><description>A tiny reader.</description><pubDate>Wed, 30 Dec 2026 01:00:00 GMT</pubDate></item>
        </channel></rss>"#;
    let stories = parse_feed(hn, "Hacker News", "ai-tech");
    assert_eq!(stories.len(), 1);
    assert_eq!(stories[0].source, "Hacker News");
    assert_eq!(stories[0].url, "https://news.ycombinator.com/item?id=1");
    // Lobsters RSS: <entry> Atom with href link.
    let lob = r#"<?xml version="1.0"?><feed>
        <entry><title>Volcanology feed reader</title><link href="https://lobste.rs/s/volc"/></entry>
        </feed>"#;
    let stories = parse_feed(lob, "Lobsters", "ai-tech");
    assert_eq!(stories.len(), 1);
    assert_eq!(stories[0].url, "https://lobste.rs/s/volc");
    // Breadth bound: 120 items -> at most 100 parsed.
    let mut many = String::from("<rss><channel>");
    for i in 0..120 {
        use std::fmt::Write as _;
        let _ = write!(
            many,
            "<item><title>T{i}</title><link>https://ex.com/{i}</link></item>"
        );
    }
    many.push_str("</channel></rss>");
    assert_eq!(parse_feed(&many, "Hacker News", "ai-tech").len(), 100);
}

#[test]
fn readable_body_cleans_boilerplate_and_blobs() {
    // Feed boilerplate drops out; the real sentences stay.
    let blob = "submitted by rss to latam 5 points | 0 comments https://ex.com/a The armed forces declared readiness. The military also accused rivals of disinformation. Families joined the commemorations. Source: Example via This RSS Feed.";
    let out = readable_body(blob, "");
    assert!(!out.contains("submitted by"), "{out}");
    assert!(!out.contains("https://ex.com/a"), "{out}");
    assert!(!out.contains("Source:"), "{out}");
    assert!(
        out.contains("The armed forces declared readiness."),
        "{out}"
    );
    // A long single line regroups into several paragraphs.
    let long = ("Sentence number that is long enough to matter here. ").repeat(12);
    let out2 = readable_body(&long, "");
    assert!(out2.contains("\n\n"), "blob becomes paragraphs: {out2}");
    assert!(out2.split("\n\n").count() >= 3, "{out2}");
    // Link-only submission (Lemmy-style): boilerplate plus a trailing
    // URL and nothing else cleans to empty, so the read view never
    // renders a bare link block; "Open original" covers the link.
    let link_only =
        "submitted by technocrit to linux 8 points | 1 comments https://news.example/story/123";
    assert_eq!(
        readable_body(link_only, ""),
        "",
        "link-only body cleans to empty"
    );
    // Bare URLs become links; & stays escaped inside href.
    let l = linkify_urls(&esc("see https://ex.com/a?b=1&c=2 now"));
    assert!(
        l.contains("<a href=\"https://ex.com/a?b=1&amp;c=2\">https://ex.com/a?b=1&amp;c=2</a>"),
        "{l}"
    );
}

#[test]
fn readable_body_drops_bare_comments_placeholder() {
    // HN and Lobsters describe a link submission with a bare "Comments"
    // placeholder (a link to the discussion, no article text). It must
    // clean to empty so the story renders the link-only state instead of
    // junk prose above the "Open original" button.
    assert_eq!(readable_body("Comments", ""), "");
    assert_eq!(readable_body("comments", ""), "");
    assert_eq!(readable_body("  COMMENTS  ", ""), "");
    // A legitimate sentence that merely contains the word is untouched.
    let real = "The comments section filled quickly, and the article drew wide attention from readers across the country.";
    let out = readable_body(real, "");
    assert!(out.contains("comments section"), "real prose kept: {out}");
    assert!(!out.is_empty(), "{out}");
}

#[test]
fn readable_body_strips_html_attribute_residue() {
    // MIT Tech Review leaks chronoton attribute runs between sentences.
    let mit = "Emissions may be turning a corner, the report found. Meanwhile, corn- and soy-derived fuels.\" data-chronoton-post-id=\"1153980\" data-chronoton-expand-collapse=\"1\" data-chronoton-analytics-enabled=\"1\" Jet fuel prices have basically stabilised.";
    let out = readable_body(mit, "");
    assert!(!out.contains("data-chronoton"), "{out}");
    assert!(!out.contains("1153980"), "{out}");
    assert!(
        out.contains("soy-derived fuels.") && out.contains("Jet fuel prices"),
        "both sentences survive: {out}"
    );
    // No double space where the run used to be.
    assert!(!out.contains("  "), "no double space left: {out}");
    // WordPress image-tag attributes drop too.
    let wp = "The report covers California. \" data-large-file=\"https://i0.wp.com/hechingerreport.org/wp-content/upload/x.png\" Two years on, the deficit grew.";
    let out2 = readable_body(wp, "");
    assert!(!out2.contains("data-large-file"), "{out2}");
    assert!(!out2.contains("hechingerreport.org/wp-content"), "{out2}");
    // Legitimate prose that merely contains "data-" is untouched, and
    // unquoted values are left alone (conservative).
    let legit = "A data-driven approach to data coverage works.";
    assert_eq!(readable_body(legit, ""), legit, "prose with data- kept");
}

#[test]
fn readable_body_drops_trailing_link_labels() {
    // Chalkbeat ends with a "click here" continuation label.
    let chalk = "These debates will surely shape next year too. Click here to continue reading.";
    assert_eq!(
        readable_body(chalk, ""),
        "These debates will surely shape next year too."
    );
    // Spin ends with a "To see our running list ..., click here."
    // pointer sentence.
    let spin = "The list spans five decades of rock. To see our running list of the top 100 greatest rock stars of all time, click here.";
    assert_eq!(
        readable_body(spin, ""),
        "The list spans five decades of rock."
    );
    // A chain of "Read more: <headline>" related-link labels pops from
    // the end, one by one.
    let chain = "The molecule is a building block of life. Read more: Frigid Titan has soaring clouds. Read more: Will Dragonfly find dust devils?";
    assert_eq!(
        readable_body(chain, ""),
        "The molecule is a building block of life."
    );
    // A mid-body "Read more:" is real prose and stays.
    let mid =
        "Read more: the earlier report on the same topic. The follow-up confirmed the finding.";
    assert_eq!(readable_body(mid, ""), mid, "mid-body label kept");
    // An article that ends with prose is untouched.
    let prose = "The study closed with a call for replication. The results held.";
    assert_eq!(readable_body(prose, ""), prose);
}

#[test]
fn readable_body_strips_img_tag_dump_residue() {
    // Hechinger Report leaks whole <img> attribute dumps between
    // caption text and the next paragraph (the fetch cap can even
    // truncate one mid-value).
    let dump = "A student uses AI in class. \" data-large-file=\"https://i0.wp.com/x/1.jpg?fit=780\" /> HINESBURG, Vt. — Schools react.";
    assert_eq!(
        readable_body(dump, ""),
        "A student uses AI in class. HINESBURG, Vt. — Schools react."
    );
    // A multi-attribute dump (src/alt/class/srcset) drops whole, with
    // one space where the fragment used to be.
    let multi = "Leland looks at artwork. \" data-large-file=\"https://x/2.jpg\" src=\"https://x/2s.jpg\" alt=\"\" class=\"wp-image-119670\" srcset=\"https://x/2s.jpg 1024w\" Two years on, the deficit grew.";
    let out = readable_body(multi, "");
    assert_eq!(
        out,
        "Leland looks at artwork. Two years on, the deficit grew."
    );
    assert!(!out.contains("  "), "no double space left: {out}");
    // A truncated run (no closing quote before the end) drops from the
    // attribute name to the end.
    let trunc = "Sally writes. \" srcset=\"https://x/3.jpg 1200w, https://x/4.jpg 800w";
    assert_eq!(readable_body(trunc, ""), "Sally writes.");
    // A quote-only `" />` fragment drops too.
    let qo = "Caption text. \" /> Next sentence here.";
    assert_eq!(readable_body(qo, ""), "Caption text. Next sentence here.");
    // Prose quotes, a bare "srcset" mention and angle brackets stay.
    let prose = "She said \"use AI wisely,\" the teacher noted. The srcset attribute is new. It was a <big> day.";
    assert_eq!(readable_body(prose, ""), prose, "prose untouched");
}

#[test]
fn readable_body_drops_trailing_placeholder_runs() {
    // Ars Technica leaves a "Read full article Comments" link label at
    // the end of an otherwise real body; the label drops, prose stays.
    let ars = "Smart devices made a mess of mealtime. Vendors are figuring out how to sustain products. Read full article Comments";
    let out = readable_body(ars, "");
    assert_eq!(
        out,
        "Smart devices made a mess of mealtime. Vendors are figuring out how to sustain products."
    );
    // A Lemmy/Disqus image post carries the embed label at the end.
    let lemmy = "Caption: A sample caption. No alt text Disqus comments";
    assert_eq!(
        readable_body(lemmy, ""),
        "Caption: A sample caption. No alt text"
    );
    // A Lobsters text post ends in a bare "Comments" link label after
    // a complete sentence; the orphan word drops, the post stays.
    let lobster =
        "The font binaries are SIL OFL 1.1. Curious if anyone hits quirks on it. Comments";
    assert_eq!(
        readable_body(lobster, ""),
        "The font binaries are SIL OFL 1.1. Curious if anyone hits quirks on it."
    );
    // Guards: prose that merely contains the words is untouched.
    let attached = "Readers flooded the Disqus comments";
    assert_eq!(readable_body(attached, ""), attached, "attached run kept");
    let mid = "The comments section closed early because of the volume.";
    assert_eq!(readable_body(mid, ""), mid, "mid-sentence kept");
    // A bare trailing "Comments" NOT after a sentence stays (ambiguous:
    // it could be part of a phrase like "Join the Comments").
    let ambiguous = "Join the Comments";
    assert_eq!(readable_body(ambiguous, ""), ambiguous);
    // A run glued to other text (no whitespace boundary) stays.
    let glued = "Some prose about thedisqus comments";
    assert_eq!(readable_body(glued, ""), glued);
}

#[test]
fn readable_body_drops_www_lead_after_boilerplate() {
    // Lemmy image posts lead with the post URL in www. form after the
    // submitted-by boilerplate; the URL drops like the http form and
    // the caption survives.
    let img = "submitted by a_user to some_community 26 points | 0 comments www.example.com/photo/4 Caption: A sample caption. No alt text Disqus comments";
    let out = readable_body(img, "");
    assert!(!out.contains("www.example.com"), "{out}");
    assert!(!out.contains("Disqus comments"), "{out}");
    assert!(out.starts_with("Caption: A sample caption."), "{out}");
}

#[test]
fn readable_body_drops_trailing_publisher_credit() {
    // WordPress/Feedburner credit: "The post <title> appeared first on
    // <site>." repeats the headline and names the publisher; it is not
    // article text.
    let wp = "Rocket launches pick up in the New Year. The post Top Spaceflight Missions to Watch in 2027 appeared first on Sky & Telescope.";
    assert_eq!(
        readable_body(wp, ""),
        "Rocket launches pick up in the New Year."
    );
    // The "The article …" variant drops the same way.
    let article = "A gallery of glass sculptures. The article Carson Teal’s Stained-Glass Sculptures Illuminate appeared first on Colossal.";
    assert_eq!(readable_body(article, ""), "A gallery of glass sculptures.");
    // An HN-style "— Read the rest" label in front of the credit goes
    // with it; the content before the label survives.
    let hn = "A luminous metallic balloon trailing the battleship. — Read the rest The post In 1945, a US battleship opened fire on Venus appeared first on Boing Boing.";
    assert_eq!(
        readable_body(hn, ""),
        "A luminous metallic balloon trailing the battleship."
    );
    // An internal title boundary ("?") does not leave a dangling
    // "The post …" fragment: the whole credit drops.
    let qmark = "This little object could have some big implications. The post Have We Found the Earliest Little Red Dot? appeared first on Sky & Telescope.";
    assert_eq!(
        readable_body(qmark, ""),
        "This little object could have some big implications."
    );
    // A quoted sentence ending in an apostrophe before the label is a
    // valid boundary too.
    let quoted = "Sailors spotted 'a luminous metallic balloon trailing the battleship.' — Read the rest The post In 1945, a US battleship opened fire on Venus appeared first on Boing Boing.";
    assert_eq!(
        readable_body(quoted, ""),
        "Sailors spotted 'a luminous metallic balloon trailing the battleship.'"
    );
}

#[test]
fn readable_body_keeps_midbody_appeared_first_on() {
    // The credit is only dropped when it ends the body. A mid-body
    // mention of "appeared first on" is real prose and stays.
    let mid = "The theory appeared first on arXiv in 2019, and a peer-reviewed version followed later that year.";
    assert_eq!(readable_body(mid, ""), mid, "mid-body mention kept");
    // A credit-shaped tail with real content after it is not trailing,
    // so nothing is dropped.
    let not_trailing =
        "The post X appeared first on Y. But the story continued with more reporting.";
    assert_eq!(
        readable_body(not_trailing, ""),
        not_trailing,
        "non-trailing credit kept"
    );
}

#[test]
fn readable_body_drops_trailing_read_more_at() {
    // Slashdot's RSS adds "Read more of this story at Slashdot." to
    // every item; the story page already links the original.
    let sd = "China proposes expanding its mining ban. Read more of this story at Slashdot.";
    assert_eq!(
        readable_body(sd, ""),
        "China proposes expanding its mining ban."
    );
    // The marker match is case-insensitive.
    let mixed = "Some real text. READ MORE OF THIS STORY AT Slashdot.";
    assert_eq!(readable_body(mixed, ""), "Some real text.");
    // A mid-body mention, or one with prose after the trailer, stays.
    let mid = "The crew said read more of this story at their site before the launch.";
    assert_eq!(readable_body(mid, ""), mid, "mid-body mention kept");
    let not_trailing = "Read more of this story at Slashdot. But the item kept reporting after it.";
    assert_eq!(
        readable_body(not_trailing, ""),
        not_trailing,
        "non-trailing trailer kept"
    );
}

#[test]
fn readable_body_keeps_content_after_a_link_style_source_credit() {
    // "Source: <url> <clause>" is a link-style credit with no sentence
    // terminator before the next clause (split_sentences only breaks on
    // . ! ?), so dropping the whole "sentence" would eat the content
    // too; only the credit prefix drops (a Lemmy post's commentary was
    // being lost whole).
    let body = "Source: example.com/book/123 For those unfamiliar with the history, a substantial clause follows the credit and must survive the cleanup.";
    let out = readable_body(body, "");
    assert!(
        out.starts_with("For those unfamiliar"),
        "content after the credit survives: {out}"
    );
    assert!(!out.contains("example.com/book"), "{out}");
    // A prose citation is provenance in full and drops whole.
    let cite =
        "The study is solid. Source: Detection of Methanimine on Titan Via ALMA Via Astrobiology.";
    assert_eq!(readable_body(cite, ""), "The study is solid.");
    // A credit with nothing substantial after it drops entirely.
    let bare = "Sales rose. Source: https://ex.com/a";
    assert_eq!(readable_body(bare, ""), "Sales rose.");
}

#[test]
fn t17_ingest_limits_and_ui_defaults_come_from_config() {
    let (iv, mx) = ingest_limits_from(&parse_config("").0);
    assert_eq!((iv, mx), (20, 50));
    let (entries, unknown) = parse_config(
        "[ingest]\nmax_per_feed = \"60\"\ntimeout_secs = \"25\"\n[ui]\ntheme = \"dark\"\nlayout = \"index\"\n",
    );
    assert!(unknown.is_empty(), "unknown: {unknown:?}");
    assert_eq!(ingest_limits_from(&entries), (25, 60));
    assert_eq!(
        ui_defaults_from(&entries),
        ("dark".to_string(), "index".to_string())
    );
    let (bad, _) = parse_config("[ui]\ntheme = \"purple\"\nlayout = \"grid\"\n");
    assert_eq!(
        ui_defaults_from(&bad),
        ("system".to_string(), "reading".to_string())
    );
    let (clamped, _) = parse_config("[ingest]\nmax_per_feed = \"9999\"\ntimeout_secs = \"1\"\n");
    assert_eq!(ingest_limits_from(&clamped), (5, 100));
    // layout_script honours injected config defaults before localStorage.
    assert!(layout_script().contains("window.__rbConfig"));
    assert!(layout_script().contains("c.theme||'system'"));
    assert!(layout_script().contains("c.layout||'reading'"));
}

#[test]
fn i02_parser_bounds_and_malformed() {
    assert!(
        parse_feed(
            "<rss><channel><item><title></title></item></channel></rss>",
            "X",
            "world"
        )
        .is_empty()
    );
    assert!(parse_feed("not xml at all", "X", "world").is_empty());
    let big = format!(
        r#"{{"items":[{{"title":"T","url":"https://ex.com/1","content_text":"{}"}}]}}"#,
        "x".repeat(20000)
    );
    let parsed = parse_feed(&big, "X", "world");
    // No sentence boundary anywhere: the cap holds and the body
    // carries the truncation mark (word-boundary fallback).
    assert_eq!(parsed[0].body.chars().count(), 8001);
    assert!(parsed[0].body.ends_with('…'));
    // Sentence-aware cap: a body of real sentences ends at a
    // sentence boundary, never mid-word.
    let mut sentences = String::new();
    for i in 0..400 {
        let _ = write!(sentences, "Sentence number {i} holds a few words. ");
    }
    let big2 = format!(
        r#"{{"items":[{{"title":"T","url":"https://ex.com/2","content_text":"{sentences}"}}]}}"#
    );
    let parsed2 = parse_feed(&big2, "X", "world");
    let body2 = &parsed2[0].body;
    assert!(body2.chars().count() <= 8000);
    assert!(
        body2.ends_with('.'),
        "the capped body must end at a sentence"
    );
    // The tail is a whole sentence, not a fragment.
    assert!(
        body2.contains("Sentence number 205 holds a few words."),
        "whole sentences survive the cut: {}",
        body2.chars().rev().take(60).collect::<String>()
    );
}

#[test]
fn opml_roundtrip() {
    let sources = parse_opml(STARTER_OPML);
    assert!(
        sources
            .iter()
            .any(|(n, u, _)| n == "BBC World News" && u.contains("bbci"))
    );
    assert_eq!(sources.len(), 51);
    assert!(
        sources
            .iter()
            .any(|(n, u, _)| n == "Lobsters" && u.contains("lobste.rs"))
    );
    // Thin-topic additions verified 2026-12-30 (curl probe +
    // temp-home re-fetch before the live add; same acceptance
    // applies to the starter pack).
    for (name, frag) in [
        ("London Math Society", "lms.ac.uk"),
        ("Gödel's Lost Letter", "rjlipton"),
        ("STAT News", "statnews"),
        ("MedPage Today", "medpagetoday"),
        ("EdSource", "edsource"),
        ("BBC Sport", "sport"),
        ("Universe Today", "universetoday"),
        ("Healthcare Dive", "healthcaredive"),
        ("BBC Health", "bbci.co.uk/news/health"),
        ("KFF Health News", "kffhealthnews"),
        ("Math with Bad Drawings", "mathwithbaddrawings"),
        ("Guardian Science", "theguardian.com/science"),
        ("The Marginalian", "themarginalian"),
        ("Literary Hub", "lithub.com"),
    ] {
        assert!(
            sources
                .iter()
                .any(|(n, u, _)| n == name && u.contains(frag)),
            "starter pack missing {name}"
        );
    }
    let topics: std::collections::HashSet<&str> =
        sources.iter().map(|(_, _, t)| t.as_str()).collect();
    for needed in [
        "world",
        "us",
        "ai-tech",
        "science",
        "education",
        "math",
        "astronomy",
        "community",
        "culture",
        "health",
        "sports",
    ] {
        assert!(
            topics.contains(needed),
            "starter pack missing topic {needed}"
        );
    }
}

#[test]
fn i03_opml_export_import_roundtrip_preserves_escapes() {
    let xml = "<opml><body><outline text=\"A &amp; B &lt;x&gt;\" title=\"A &amp; B\" type=\"rss\" xmlUrl=\"https://ex.com/feed?a=1&amp;b=2\" topic=\"world\"/></body></opml>";
    let parsed = parse_opml(xml);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].0, "A & B <x>");
    assert_eq!(parsed[0].1, "https://ex.com/feed?a=1&b=2");
    assert_eq!(parsed[0].2, "world");
}

#[test]
fn g12_source_input_caps_and_opml_import_validation() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // add_source_row enforces the caps and the URL guard.
    assert!(add_source_row(&conn, "", "https://8.8.8.8/f.xml", "world").is_err());
    let long_name = "n".repeat(121);
    assert!(
        add_source_row(&conn, &long_name, "https://8.8.8.8/f.xml", "world").is_err(),
        "name over 120 chars refused"
    );
    let long_topic = "t".repeat(61);
    assert!(
        add_source_row(&conn, "ok", "https://8.8.8.8/f.xml", &long_topic).is_err(),
        "topic over 60 chars refused"
    );
    let long_url = format!("https://8.8.8.8/{}", "u".repeat(2048));
    assert!(
        add_source_row(&conn, "ok", &long_url, "world").is_err(),
        "url over 2048 chars refused"
    );
    assert!(
        add_source_row(&conn, "ok", "http://127.0.0.1/feed.xml", "world").is_err(),
        "private url refused"
    );
    assert!(
        add_source_row(&conn, "ok", "https://8.8.8.8/f.xml", "world").unwrap(),
        "a valid source is accepted"
    );
    // Mixed good/bad OPML: the good one inserts, the bad ones are counted.
    let mixed = "<opml><body>\
<outline text=\"good\" xmlUrl=\"https://8.8.8.8/good.xml\" topic=\"world\"/>\
<outline text=\"private\" xmlUrl=\"http://127.0.0.1/x.xml\" topic=\"world\"/>\
<outline text=\"\" xmlUrl=\"\" topic=\"world\"/>\
</body></opml>";
    let res = install_opml(&conn, mixed);
    assert_eq!(res.inserted, 1, "only the good outline inserts");
    assert_eq!(res.rejected.len(), 2, "two bad outlines rejected");
    assert!(!res.capped);
    // The per-import cap stops a flood at 500 sources.
    let mut flood = String::from("<opml><body>");
    for i in 0..501 {
        let _ = write!(
            flood,
            "<outline text=\"c{i}\" xmlUrl=\"https://8.8.8.8/c{i}.xml\" topic=\"world\"/>"
        );
    }
    flood.push_str("</body></opml>");
    let res = install_opml(&conn, &flood);
    assert!(res.capped, "a 501-source import is capped");
    assert_eq!(res.inserted, 500, "exactly 500 insert before the cap");
    assert_eq!(res.rejected.len(), 0, "every flood outline validates");
}

#[test]
fn r04_non_news_subject_crosses_ingest_to_feed() {
    // Domain-agnostic seam: a music subject carries no news
    // assumptions (no date/significance requirement) and the
    // generic feed query surfaces it like any other story.
    let sub = SubjectRef::new("music.album", 42, "kind");
    assert_eq!(sub.kind, "music.album");
    assert_eq!(sub.id, 42);
    let dir = std::env::temp_dir().join(format!("rb-r04-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://example.com/album','New album release','music','album release body','Example','music')", []).unwrap();
    let stories = load_stories(&conn);
    assert_eq!(stories.len(), 1);
    assert_eq!(stories[0].title, "New album release");
    assert!(stories[0].body.contains("album release"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn url_decode_handles_multibyte_percent_without_panicking() {
    // Slicing the str at i+1..i+3 panicked when a percent sign was
    // followed by a multibyte UTF-8 character; decode bytes instead.
    assert_eq!(url_decode("q=%€x"), "q=%€x");
    assert_eq!(url_decode("%E2%82%AC"), "€");
    assert_eq!(url_decode("a+b%20c"), "a b c");
    assert_eq!(url_decode("%zz%2"), "%zz%2");
}

#[test]
fn g4_rss_item_without_link_never_takes_a_content_href() {
    // The RSS twin of the Atom bug: an item whose <link> is empty must
    // not borrow an anchor from its content as its identity.
    let rss = "<rss><channel><item><title>Story without a link</title><link></link><description>&lt;a href=\"https://ads.example/click?id=7\"&gt;read more&lt;/a&gt; Body text about schools.</description></item><item><title>Normal</title><link>https://ex.com/normal</link><description>Text.</description></item></channel></rss>";
    let items = parse_feed(rss, "Src", "world");
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].url, "",
        "no link element means no URL, never a content href"
    );
    assert_eq!(items[1].url, "https://ex.com/normal");
    let (_, collapsed, unkeyed) = collapse_feed_items(items);
    assert_eq!(
        (collapsed, unkeyed),
        (0, 1),
        "the unkeyed item is counted, not stored"
    );
}

#[test]
fn j2_forum_thread_items_are_skipped_at_ingest() {
    // Question-form titles from true forums are threads, not news
    // (eval 2026-12-30: 11/11 hand-checked).
    assert!(is_forum_thread(
        "https://news.ycombinator.com/rss",
        "Ask HN: Which Linux distros are your favs?"
    ));
    assert!(is_forum_thread(
        "https://lemmy.world/feeds/all.xml",
        "What was your reddit-related breaking point?"
    ));
    assert!(is_forum_thread("https://lobste.rs/rss", "Best books?"));
    // Trailing whitespace is trimmed before the shape check.
    assert!(is_forum_thread(
        "https://lemmy.world/feeds/all.xml",
        "  What is the significance?  "
    ));
    // News sites are never filtered, even on question headlines.
    assert!(!is_forum_thread(
        "https://www.france24.com/en/rss",
        "Why Trump can't expect the Venezuela-style playbook?"
    ));
    // Non-question items from forums stay.
    assert!(!is_forum_thread(
        "https://news.ycombinator.com/rss",
        "Tactical Lessons of the Gaza War: 2023-2026 [pdf]"
    ));
    assert!(!is_forum_thread(
        "https://lemmy.world/feeds/all.xml",
        "ICE accuses BART employee of interfering with Christmas Eve"
    ));
    // Aggregators outside the forum set keep their question headlines.
    assert!(!is_forum_thread(
        "https://news.slashdot.org/rss/slashdot.rss",
        "What Happened When?"
    ));
}

#[test]
fn g28_concurrent_ingest_same_feed_stored_once_no_duplicate_revisions() {
    // G28: two ingests over the same feed at once (own connections, WAL
    // on, shared temp home). Stories must be stored exactly once, no
    // duplicate revision snapshots, no locked errors surfaced.
    let dir = std::env::temp_dir().join(format!(
        "rainbow-g28-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rainbow.sqlite3");
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")
            .unwrap();
        conn.execute_batch(SCHEMA).unwrap();
    }
    let rounds: i64 = 16;
    let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let path = path.clone();
        let errors = std::sync::Arc::clone(&errors);
        handles.push(std::thread::spawn(move || {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")
                .unwrap();
            for r in 0..rounds {
                for i in 0..3 {
                    let s = Story {
                        id: 0,
                        url: format!("https://ex.com/{i}"),
                        title: format!("Story {i}"),
                        summary: String::new(),
                        body: format!("Round {r} body text for story {i}; enough words to matter."),
                        source: "Concurrent Feed".to_string(),
                        topic: "world".to_string(),
                        lang: "en".to_string(),
                        published: 1_767_139_200,
                        significance: 1,
                        independent: 1,
                        revision: 1,
                        corrected: false,
                    };
                    if let Err(e) = insert_story(&conn, &s) {
                        errors.lock().unwrap().push(e);
                    }
                }
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let conn = Connection::open(&path).unwrap();
    let errs = errors.lock().unwrap().clone();
    for e in &errs {
        assert!(!e.contains("locked"), "no locked errors surfaced: {e}");
    }
    assert!(errs.is_empty(), "concurrent inserts all succeed: {errs:?}");
    let total: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(total, 3, "stories stored exactly once per URL");
    let dup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM (SELECT story_id, revision FROM story_revisions GROUP BY story_id, revision HAVING COUNT(*)>1)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(dup, 0, "no duplicate revision snapshots");
    // The writers run at different speeds, so every write can legitimately
    // observe a change; the invariant is that each bump has exactly one
    // snapshot: revision == 1 + snapshots, with no duplicate snapshots.
    for i in 0..3 {
        let (rev, snaps): (i64, i64) = conn
            .query_row(
                "SELECT s.revision, (SELECT COUNT(*) FROM story_revisions r WHERE r.story_id=s.id) FROM stories s WHERE s.url=?1",
                [format!("https://ex.com/{i}")],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(rev, 1 + snaps, "every bump has one snapshot for story {i}");
        assert!(snaps > 0, "changed bodies snapshot for story {i}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn h1_feed_anomaly_is_recorded_per_source_shown_and_cleared() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,topic,enabled) VALUES('Chalky','https://ex.com/f.xml','world',1)",
        [],
    )
    .unwrap();
    // A repeated-link feed: two items share a link, one has none.
    let mut items = parse_feed(
        "<rss><channel>
<item><title>A</title><link>https://ex.com/1</link></item>
<item><title>B</title><link>https://ex.com/1</link></item>
<item><title>C</title></item>
</channel></rss>",
        "Chalky",
        "world",
    );
    items.extend(parse_feed(
        "<rss><channel><item><title>D</title><link>   </link></item></channel></rss>",
        "Chalky",
        "world",
    ));
    let (_, collapsed, unkeyed) = collapse_feed_items(items);
    assert_eq!(
        (collapsed, unkeyed),
        (1, 2),
        "repeated link + unkeyed counted"
    );
    let note = format!("{collapsed} share a link, {unkeyed} without one");
    record_feed_note(&conn, "https://ex.com/f.xml", &note);
    let stored: String = conn
        .query_row(
            "SELECT note FROM sources WHERE url='https://ex.com/f.xml'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, note);
    // Visible on /sources.
    let html = sources_html(&conn);
    assert!(html.contains(&note), "anomaly shown on the sources page");
    // A clean fetch clears it.
    record_feed_note(&conn, "https://ex.com/f.xml", "");
    let stored: String = conn
        .query_row(
            "SELECT note FROM sources WHERE url='https://ex.com/f.xml'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, "", "clean fetch clears the note");
    assert!(!sources_html(&conn).contains(&note), "cleared note gone");
}

#[test]
fn f17_volatile_feed_reingest_leaves_no_revision_on_disk() {
    // F17 end-to-end (R1 finding 1): a Lemmy-style feed whose vote/comment
    // counts change on every fetch must not churn stored stories. Two
    // fetches with different counts parse to byte-identical bodies, so the
    // second ingest is a metadata refresh: no revision, no snapshot, on a
    // real on-disk database through the actual store pipeline.
    let dir = std::env::temp_dir().join(format!("rainbow-f17-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rainbow.sqlite3");
    let feed = |points: &str, comments: &str| {
        format!(
            "<rss version=\"2.0\"><channel><title>Lemmy</title><link>https://lemmy.world</link><description>d</description>\
<item><title>Reactor trip</title><link>https://lemmy.world/post/1</link><pubDate>Wed, 30 Dec 2026 10:00:00 +0000</pubDate>\
<description>submitted by alice to !c@lemmy.world {points} points | {comments} comments\nThe plant tripped as planned and backup systems performed as designed.</description></item>\
</channel></rss>"
        )
    };
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for (points, comments) in [("5", "3"), ("12", "7"), ("40", "21")] {
        let stories = parse_feed(&feed(points, comments), "Lemmy", "world");
        assert_eq!(stories.len(), 1);
        for s in &stories {
            insert_story(&conn, s).unwrap();
        }
    }
    let (rev, snaps, body): (i64, i64, String) = conn
        .query_row(
            "SELECT s.revision, (SELECT COUNT(*) FROM story_revisions r WHERE r.story_id=s.id), s.body FROM stories s WHERE s.url='https://lemmy.world/post/1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(rev, 1, "three fetches with different counts: one revision");
    assert_eq!(snaps, 0, "no snapshot for volatile-count churn");
    assert!(
        body.starts_with("The plant tripped"),
        "the real text is stored, counts stripped: {body:?}"
    );
    assert!(!body.contains("lemmy.world"), "the bare link drops");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T45/F1: the Unicode lead-in repro that panicked the feed parser before
/// ASCII-only folding. `İ` (2 bytes) lowercases to `i` + combining dot
/// (3 bytes), which shifted the byte offset of the ASCII " comments"
/// marker and sliced `trimmed` mid-character. The parser must stay
/// panic-free and strip the volatile lead-in exactly.
#[test]
fn f17_unicode_lead_in_does_not_panic() {
    let rss = "<rss version=\"2.0\"><channel><title>Lemmy</title><link>https://lemmy.world</link><description>d</description>\
<item><title>Unicode lead-in</title><link>https://lemmy.world/post/2</link><pubDate>Wed, 30 Dec 2026 10:00:00 +0000</pubDate>\
<description>submitted by İ to c 1 points | 2 commentsé rest</description></item>\
</channel></rss>";
    let stories = parse_feed(rss, "Lemmy", "world");
    assert_eq!(stories.len(), 1, "the item parses");
    assert_eq!(stories[0].body, "é rest", "lead-in stripped, text kept");
    // The direct unit path, pinned too: no panic, correct slice.
    assert_eq!(
        rainbow_extract::strip_submitted_by_lead_in(
            "submitted by İ to c 1 points | 2 commentsé rest"
        ),
        "é rest"
    );
    // Shrink case: `ẞ` (3 bytes) folds to `ß` (2), moving offsets earlier.
    assert_eq!(
        rainbow_extract::strip_submitted_by_lead_in(
            "submitted by ẞ to c 1 points | 2 comments tail"
        ),
        "tail"
    );
}

/// T72: `insert_story` reports an honest write outcome so ingest can count
/// new/revised/unchanged instead of calling every successful write "stored".
/// First sight of a URL is New; a changed body is Revised (the revision
/// bumps); an identical or whitespace-only re-ingest is Unchanged (I04
/// metadata refresh). F17 stub degradation keeps the stored substance, so
/// it is honestly Unchanged too.
#[test]
fn t72_insert_story_reports_new_revised_unchanged() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = |body: &str| Story {
        id: 0,
        url: "https://ex.com/t72".into(),
        title: "T72 counts".into(),
        summary: String::new(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1_767_139_200,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    // First time the URL is seen.
    assert_eq!(
        insert_story(&conn, &story("first body with enough words to matter here")).unwrap(),
        StoryWrite::New
    );
    // Identical re-ingest: nothing changed.
    assert_eq!(
        insert_story(&conn, &story("first body with enough words to matter here")).unwrap(),
        StoryWrite::Unchanged
    );
    // Whitespace-only change: same words, the publisher changed nothing.
    assert_eq!(
        insert_story(
            &conn,
            &story("first body  with enough\nwords to matter here")
        )
        .unwrap(),
        StoryWrite::Unchanged
    );
    // A real body change revises.
    assert_eq!(
        insert_story(
            &conn,
            &story("a corrected body with different words entirely here")
        )
        .unwrap(),
        StoryWrite::Revised
    );
    // The revised text is now the stored one: re-ingesting it is Unchanged.
    assert_eq!(
        insert_story(
            &conn,
            &story("a corrected body with different words entirely here")
        )
        .unwrap(),
        StoryWrite::Unchanged
    );
    // F17: a far-thinner incoming body is feed degradation, not a
    // correction. The stored substance wins and the write is Unchanged.
    let fat = Story {
        url: "https://ex.com/t72".into(),
        body: "substance ".repeat(40),
        ..story("")
    };
    assert_eq!(insert_story(&conn, &fat).unwrap(), StoryWrite::Revised);
    assert_eq!(
        insert_story(&conn, &story("thin stub")).unwrap(),
        StoryWrite::Unchanged
    );
    let stored: String = conn
        .query_row(
            "SELECT body FROM stories WHERE url='https://ex.com/t72'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        stored.starts_with("substance substance"),
        "the stored substance survived the stub: {stored:?}"
    );
}
