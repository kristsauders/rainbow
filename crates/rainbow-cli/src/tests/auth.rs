//! auth area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::*;
use rainbow_store::SCHEMA;

#[test]
fn i07_status_reasons_and_local_host_gate() {
    assert_eq!(status_reason(200), "OK");
    assert_eq!(status_reason(400), "Bad Request");
    assert_eq!(status_reason(403), "Forbidden");
    assert_eq!(status_reason(405), "Method Not Allowed");
    assert_eq!(status_reason(500), "Internal Server Error");
    assert!(is_local_host("127.0.0.1"));
    assert!(is_local_host("localhost"));
    assert!(is_local_host("192.168.1.50"));
    assert!(is_local_host("172.16.5.4"));
    assert!(!is_local_host("172.32.5.4"));
    assert!(!is_local_host("8.8.8.8"));
    assert!(!is_local_host("example.com"));
    assert!(SECURITY_HEADERS.contains("Content-Security-Policy"));
    assert!(SECURITY_HEADERS.contains("object-src 'none'"));
    assert!(SECURITY_HEADERS.contains("Referrer-Policy: no-referrer"));
    assert!(SECURITY_HEADERS.contains("Permissions-Policy:"));
}

#[test]
fn t12_pair_issues_session_cookie_and_session_validates() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let (_, code) = issue_pairing(&conn, "phone").expect("urandom available in tests");
    assert_eq!(
        code.len(),
        16,
        "pairing code is 8 CSPRNG bytes, hex-encoded"
    );
    assert!(code.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(pairing_valid(&conn, &code));
    // A pairing code is one-time: redeeming it revokes it immediately.
    assert!(consume_pairing(&conn, &code));
    assert!(!consume_pairing(&conn, &code));
    assert!(!pairing_valid(&conn, &code));
    let token = issue_session(&conn).expect("urandom available in tests");
    assert_eq!(token.len(), 32);
    assert!(pairing_valid(&conn, &token));
    assert!(pair_page_html().contains("pair-code"));
    assert!(JS.contains("function pairDevice") && JS.contains("'/api/pair'"));
    // Revoking the session row invalidates the cookie token.
    let hash = sha256_hex(&token);
    conn.execute("UPDATE pairings SET revoked=1 WHERE code_hash=?1", [&hash])
        .unwrap();
    assert!(!pairing_valid(&conn, &token));
    // Expired rows are rejected too.
    assert!(!pairing_valid(&conn, "0000000000000000"));
}

#[test]
fn g10_session_token_fails_closed_without_randomness() {
    struct Failing;
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("no entropy"))
        }
    }
    // Injected failure: a source that cannot supply 16 bytes yields no
    // token, so pairing refuses instead of minting a guessable session.
    let mut empty = std::io::empty();
    assert!(
        session_token_from(&mut empty).is_none(),
        "empty source refuses"
    );
    assert!(
        session_token_from(&mut Failing).is_none(),
        "error source refuses"
    );
    // Success: exactly 16 bytes become a 32-char hex token.
    let mut source: &[u8] = &[0xab; 16];
    let token = session_token_from(&mut source).unwrap();
    assert_eq!(token.len(), 32);
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(token, "ab".repeat(16));
    // The live path works when urandom is present.
    assert!(random_session_token().is_some());
}

#[test]
fn t71_pairing_code_fails_closed_without_randomness() {
    // T71: the pairing code is 8 CSPRNG bytes (16 hex chars) and fails
    // closed. issue_pairing draws its entropy through pairing_code_from; a
    // source that cannot supply 8 bytes yields no code, so pairing refuses
    // instead of minting a guessable one.
    struct Failing;
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("no entropy"))
        }
    }
    let mut empty = std::io::empty();
    assert!(
        pairing_code_from(&mut empty).is_none(),
        "empty source refuses"
    );
    assert!(
        pairing_code_from(&mut Failing).is_none(),
        "error source refuses"
    );
    // A source shorter than 8 bytes also refuses (read_exact needs all 8).
    let mut short: &[u8] = &[0x01, 0x02];
    assert!(
        pairing_code_from(&mut short).is_none(),
        "short source refuses"
    );
    // Success: exactly 8 bytes become a 16-char hex code.
    let mut source: &[u8] = &[0xcd; 8];
    let code = pairing_code_from(&mut source).unwrap();
    assert_eq!(code.len(), 16);
    assert!(code.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(code, "cd".repeat(8));
}
