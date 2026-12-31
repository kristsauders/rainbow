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
    // Markup punctuation, digits, time/date chars and invalid UTF-8 bytes.
    let pool: Vec<u8> =
        b"<>&%\"'=/ \\ \t\n\r0123456789:-+TZWabcdefgmoprstuvx\0\x7f\x80\xfe".to_vec();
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
