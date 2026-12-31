//! G27: deterministic (fixed seed) fuzz loops feeding hostile input
//! into the parsers: truncated XML, nested CDATA, huge attributes, bad
//! entities, odd encodings and random byte strings. No panic, bounded
//! output, every loop well under a second.
use super::*;

/// splitmix64: deterministic, cheap, no rand dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

fn fuzz_text(rng: &mut Rng, pool: &[u8], max_len: usize) -> String {
    let len = usize::try_from(rng.next() % (max_len as u64 + 1)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(len);
    for _ in 0..len {
        let idx = usize::try_from(rng.next() % pool.len() as u64).unwrap_or(0);
        bytes.push(pool[idx]);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn g27_parsers_survive_deterministic_fuzz() {
    let mut rng = Rng(0x2026_1230);
    // Markup punctuation, digits, time/date chars, robots wildcards and
    // invalid UTF-8 bytes.
    let pool: Vec<u8> =
        b"<>&%\"'=/.*$ \\ \t\n\r0123456789:-+TZWabcdefgmoprstuvx\0\x7f\x80\xfe".to_vec();
    for i in 0..400 {
        let s = fuzz_text(&mut rng, &pool, 240);
        // Parsers must not panic on anything.
        let decoded = url_decode(&s);
        assert!(
            decoded.len() <= s.len() * 3 + 1,
            "url_decode bounded by 3x input (percent escapes)"
        );
        let stripped = rainbow_core::strip_tags(&s);
        assert!(stripped.len() <= s.len(), "strip_tags never grows");
        let _ = rainbow_core::parse_date(&s);
        // parse_opml parses untrusted owner-imported markup; one entry at
        // most per <outline marker, and split_sentences must stay disjoint.
        let outlines = parse_opml(&s);
        assert!(
            outlines.len() <= s.matches("<outline").count(),
            "parse_opml yields at most one entry per <outline marker"
        );
        let sent_len: usize = split_sentences(&s).iter().map(|x| x.len()).sum();
        assert!(
            sent_len <= s.len(),
            "split_sentences returns disjoint substrings"
        );
        // The robots parser reads publisher-controlled text; one rule at
        // most per line, and the matcher (byte slicing on find/split
        // offsets) must stay panic-free on any input.
        let rules = rainbow_fetch::robots::parse_robots(&s);
        assert!(
            rules.len() <= s.lines().count(),
            "parse_robots yields at most one rule per line"
        );
        let _ = rainbow_fetch::robots::path_allowed(&rules, &s);
        if i % 3 == 0 {
            let stories = rainbow_extract::parse_feed(&s, "Fuzz", "world");
            assert!(stories.len() <= 100, "parse_feed item cap holds");
        }
    }
    // Hostile fixtures, each through all four parsers.
    let hostile = [
        "<rss><channel><item><title>trunc",
        "<![CDATA[<![CDATA[nested]]>]]>",
        &format!("<item title=\"{}\">", "a".repeat(20_000)),
        "&#xZZ; &amp &notanentity; &#0; &#",
        "<feed><entry><title>a</title><link href=",
        "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><item>",
        "%ZZ%41% %",
        "<item><title><![CDATA[]]></title><link>u</link></item>",
        "<rss><channel><item><title>x</title><pubDate>999999999999999999 Dec 1</pubDate></item></channel></rss>",
    ];
    for h in hostile {
        let _ = rainbow_core::parse_date(h);
        let _ = url_decode(h);
        let _ = rainbow_core::strip_tags(h);
        let _ = rainbow_extract::parse_feed(h, "Fuzz", "world");
    }
    // Hostile robots shapes: glob anchors, unicode patterns, rule floods,
    // empty values, typos and colon-less lines. Each decision path must be
    // panic-free on a multibyte path too.
    let hostile_robots = [
        "User-agent: *\nDisallow: /a*b$c*d\n",
        "User-agent: rainbow\nAllow: /公開/*$\nDisallow: /公開/\n",
        &format!("User-agent: *\n{}", "Disallow: /x\n".repeat(500)),
        "User-agent: *\nDisallow:\nAllow:\nDisallow: /$\nAllow: /x*\n",
        "garbage without colon\n::\nUser-agent:\nDisallow: \n",
        "User-agent: *\nDisallowed: /typo\nDISALLOW: /upper\n",
    ];
    for h in hostile_robots {
        let rules = rainbow_fetch::robots::parse_robots(h);
        for path in ["/a漢b*c$d", "", "/", "/公開/x"] {
            let _ = rainbow_fetch::robots::path_allowed(&rules, path);
        }
    }
    // Malformed dates that overflowed i64 before the range guard.
    for bad in [
        "999999999999999999-01-01T00:00:00Z",
        "999999999999999999 Dec 1",
        "-999999999999999999 Jan 1 0:0",
        "0000-00-00T00:0",
        "9999-13-40T99:99:99",
        "9999-00-05T0:0",
    ] {
        assert!(
            rainbow_core::parse_date(bad).is_none(),
            "out-of-range date refused: {bad}"
        );
    }
    // Sanity: real dates still parse after the guard.
    assert!(rainbow_core::parse_date("2026-12-30T10:30:00Z").is_some());
    assert!(rainbow_core::parse_date("Wed, 02 Dec 2026 10:30:00 GMT").is_some());
    assert!(rainbow_core::parse_date("Dec 2, 2026").is_some());
}

/// Coherent multi-byte UTF-8 stress: case-folding length changes
/// (ẞ<->ß, İ<->i+combining dot, Œ<->œ), fullwidth and CJK characters,
/// and quote/bracket terminators. The byte-into-a-lowercased-copy offsets
/// are what panicked str-boundary code before the char-boundary clamps;
/// these inputs keep every parser panic-free and bounded.
#[test]
fn g27_unicode_fuzz_stays_panic_free_and_bounded() {
    let mut rng = Rng(0x2026_1231);
    let chars: Vec<char> = vec![
        'ẞ', 'İ', 'ß', 'Œ', 'œ', 'é', '日', '本', '語', '漢', '！', '。', 'a', 'b', 'c', '.', '!',
        '?', ' ', '\n', '\t', '\'', '"', '<', '>', '&', '%', '=', '/', '\\', '(', ')', '*', '$',
        ':',
    ];
    // The empty term forces the mark path at offset 0; the rest exercise
    // term search and the case-fold boundary clamp when one is found.
    let terms: Vec<String> = ["", "a", "ẞ", "漢", "."]
        .iter()
        .map(ToString::to_string)
        .collect();
    for i in 0..300 {
        let len = usize::try_from(rng.next() % 201).unwrap_or(0);
        let s: String = (0..len)
            .map(|_| chars[usize::try_from(rng.next() % chars.len() as u64).unwrap_or(0)])
            .collect();
        let stripped = rainbow_core::strip_tags(&s);
        assert!(
            stripped.chars().count() <= s.chars().count(),
            "strip_tags never grows in chars"
        );
        let _ = rainbow_core::parse_date(&s);
        let sent_len: usize = split_sentences(&s).iter().map(|x| x.len()).sum();
        assert!(
            sent_len <= s.len(),
            "split_sentences returns disjoint substrings"
        );
        let outlines = parse_opml(&s);
        assert!(
            outlines.len() <= s.matches("<outline").count(),
            "parse_opml is bounded by <outline markers"
        );
        // Multibyte robots text and paths: the matcher slices on
        // find/split offsets, which must stay char-aligned.
        let rules = rainbow_fetch::robots::parse_robots(&s);
        let _ = rainbow_fetch::robots::path_allowed(&rules, &s);
        // esc() expands at most 6x ('"' -> "&quot;"); <mark></mark> adds 13.
        let snip = safe_snippet(&s, &terms, 40);
        assert!(
            snip.len() <= s.len() * 6 + 32,
            "snippet bounded by esc's 6x worst case plus the mark tags"
        );
        if i % 3 == 0 {
            let stories = rainbow_extract::parse_feed(&s, "Fuzz", "world");
            assert!(stories.len() <= 100, "parse_feed item cap holds");
        }
    }
    // Fixed hostile case-folding shapes — the class that panicked the
    // request thread before the char-boundary clamp. Random pools above
    // rarely line up a term that matches in the lowercased copy at an
    // offset that is mid-character in the original, so pin the known
    // shapes: ẞ (3 bytes) -> ß (2 bytes) shrinks the folded text, and
    // the marked span must stay char-aligned.
    let hostile: [(&str, &[&str]); 2] = [
        ("grüße ẞẞx straße", &["ßx"]),
        ("İstanbul Ankara", &["istanbul"]),
    ];
    for (text, ts) in hostile {
        let hterms: Vec<String> = ts.iter().map(ToString::to_string).collect();
        let snip = safe_snippet(text, &hterms, 60);
        assert!(
            snip.len() <= text.len() * 6 + 32,
            "hostile case-fold snippet bounded: {snip}"
        );
    }
    // T45/F1: the exact lead-in repro that panicked the feed parser: `İ`
    // folds to `i` + combining dot and shifts the ASCII " comments"
    // marker offsets. ASCII-only folding keeps the slice char-aligned.
    let lead_in = "submitted by İ to c 1 points | 2 commentsé rest";
    assert_eq!(
        rainbow_extract::strip_submitted_by_lead_in(lead_in),
        "é rest"
    );
    // Same class through tag_attr: Unicode bytes in the tag must not
    // desynchronize the ASCII `name=` search offsets.
    assert_eq!(
        tag_attr(
            "<a title=\"İstanbul ẞ\" href=\"https://x.example/a\">",
            "href"
        ),
        Some("https://x.example/a".to_string())
    );
    assert_eq!(tag_attr("<a title=\"İstanbul ẞ\">", "href"), None);
}

#[test]
fn g27_url_and_proxy_policy_survive_deterministic_fuzz() {
    // The proxy's allow-list/SSRF gate is the last line of defence for
    // browser harvesting, so its parsers get the same hostile treatment as
    // the feed parsers: nothing may panic, and a target that does not match
    // the allow-list must be refused before any DNS (hermetic). The allow
    // entry uses letters the fuzz pool cannot spell, so no target can match
    // it and no lookup is ever attempted.
    let mut rng = Rng(0x2026_1231);
    let pool: Vec<u8> = b"http:///[].:@:?#%0123456789abcdefgABCD:- \t\n\r\x00\x7f\x80\xfe".to_vec();
    let entries = vec![(
        "fetch.browser.allow".to_string(),
        "fuzz.invalid.never.matches".to_string(),
    )];
    for _ in 0..400 {
        let s = fuzz_text(&mut rng, &pool, 240);
        // The URL parser never panics and its invariants hold.
        if let Ok((host, port)) = rainbow_fetch::parse_http_target(&s) {
            assert!(!host.is_empty(), "parsed host is never empty: {s:?}");
            assert!(port > 0, "parsed port is never zero: {s:?}");
            assert!(!host.contains('@'), "userinfo never survives: {s:?}");
        }
        // The allow-list matcher never panics.
        let _ = crate::proxy::host_allowed("Example.com, sub.example.org", &s);
        // A non-matching target is refused before any lookup.
        let res = crate::proxy::browser_request_ok(&entries, &s);
        assert!(
            res.is_err(),
            "fuzz target must not match the allow-list: {s:?}"
        );
    }
}

#[test]
fn g27_attr_residue_stripping_is_panic_free_on_multibyte_junk() {
    // strip_attr_residue runs over untrusted story bodies and slices at
    // computed byte offsets, so multibyte UTF-8 next to attribute-like runs
    // must never panic (char boundaries) and the output stays bounded. The
    // pool mixes attribute punctuation with 2-, 3- and 4-byte UTF-8 sequences
    // whose continuation bytes could be mistaken for ASCII if an offset were
    // ever computed wrong.
    let mut rng = Rng(0x2026_1232);
    let mut pool: Vec<u8> =
        b"src=\" alt= class= width= height= data-x= \" />[]\t\n 0123456789abc".to_vec();
    pool.extend_from_slice(&[0xC3, 0xA9, 0xE2, 0x82, 0xAC, 0xF0, 0x9F, 0x98, 0x80]);
    for _ in 0..400 {
        let s = fuzz_text(&mut rng, &pool, 200);
        let out = strip_attr_residue(&s);
        assert!(out.len() <= s.len(), "stripping never grows the text");
        // The full readable path (which chains this) must also be panic-free.
        let _ = readable_body(&s, "title");
    }
}

#[test]
fn g27_request_parser_survive_raw_byte_fuzz() {
    // parse_request is the first code that touches network bytes: request
    // line, headers, body. The parse_request_from seam lets the suite feed
    // it arbitrary bytes without a socket. The pool mixes line terminators,
    // colons, digits, header names and NUL/high bytes.
    let mut rng = Rng(0x2026_1233);
    let pool: Vec<u8> = b"GETPOSTHEAD /?=&\r\n:0123456789abcXYZ-Content-LengthTransfer-EncodingHTTP/1.1\0\x7f\x80\xfe"
        .to_vec();
    for _ in 0..400 {
        let len = usize::try_from(rng.next() % 600).unwrap_or(0);
        let bytes: Vec<u8> = (0..len)
            .map(|_| pool[usize::try_from(rng.next() % pool.len() as u64).unwrap_or(0)])
            .collect();
        let mut cur = std::io::Cursor::new(&bytes);
        if let Ok(Some((method, target, body, headers))) = parse_request_from(&mut cur) {
            assert!(
                !method.is_empty() && !target.is_empty(),
                "method and target present"
            );
            assert!(headers.len() <= MAX_HEADERS, "header cap holds");
            assert!(body.len() <= 1_000_000, "body cap holds");
        }
    }
    let parse = |b: &[u8]| {
        let mut cur = std::io::Cursor::new(b);
        parse_request_from(&mut cur)
    };
    // Empty input: the connection closed without a request.
    assert!(parse(b"").unwrap().is_none());
    // Valid minimal request.
    let v = parse(b"GET / HTTP/1.1\r\n\r\n").unwrap().unwrap();
    assert_eq!((v.0.as_str(), v.1.as_str()), ("GET", "/"));
    // Method without a target: refused.
    assert!(parse(b"GET\r\n\r\n").is_err());
    // Header line without a colon: refused.
    assert!(parse(b"GET / HTTP/1.1\r\nbadheader\r\n\r\n").is_err());
    // Header flood past the cap: refused; exactly at the cap: accepted.
    let mut flood = b"GET / HTTP/1.1\r\n".to_vec();
    for i in 0..=MAX_HEADERS {
        flood.extend_from_slice(format!("X-H{i}: v\r\n").as_bytes());
    }
    flood.extend_from_slice(b"\r\n");
    assert!(parse(&flood).is_err());
    let mut ok_flood = b"GET / HTTP/1.1\r\n".to_vec();
    for i in 0..MAX_HEADERS {
        ok_flood.extend_from_slice(format!("X-H{i}: v\r\n").as_bytes());
    }
    ok_flood.extend_from_slice(b"\r\n");
    assert!(parse(&ok_flood).unwrap().is_some());
    // Request line over MAX_LINE_BYTES: refused.
    let mut long = b"GET /".to_vec();
    long.extend_from_slice(&[b'a'; MAX_LINE_BYTES + 1]);
    long.extend_from_slice(b" HTTP/1.1\r\n\r\n");
    assert!(parse(&long).is_err());
    // Content-Length over the cap, with a real body behind it: refused
    // (without the cap this would allocate and read it).
    let mut big = b"POST / HTTP/1.1\r\nContent-Length: 1500000\r\n\r\n".to_vec();
    big.extend_from_slice(&vec![b'x'; 1_500_000]);
    assert!(parse(&big).is_err());
    // Garbage Content-Length: treated as no body, the request proceeds.
    let v = parse(b"POST / HTTP/1.1\r\nContent-Length: abc\r\n\r\nbody")
        .unwrap()
        .unwrap();
    assert_eq!(v.2, "", "garbage Content-Length means no body");
    // Transfer-Encoding: refused outright (no smuggling ambiguity).
    assert!(parse(b"GET / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").is_err());
    // EOF mid-header (no trailing newline): refused.
    assert!(parse(b"GET / HTTP/1.1\r\nHost: x").is_err());
    // EOF mid-body: refused.
    assert!(parse(b"POST / HTTP/1.1\r\nContent-Length: 10\r\n\r\nabc").is_err());
}
