//! auth seam (G19, moved verbatim out of main.rs).

use crate::{issue_pairing, now, open_db, random_session_token};
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;

/// X01 seam: expiring, revocable LAN pairing. Only the hash of a
/// short code is stored; validation checks expiry and revocation.
/// HTTPS is required for LAN pairing (architecture §5); this seam
/// does not change host networking.
/// T27: compact SHA-256 for pairing/session hashes (std-only).
#[allow(
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::cast_possible_truncation
)]
pub(crate) fn sha256_hex(input: &str) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut data = input.as_bytes().to_vec();
    let bit_len = (data.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{word:08x}"));
    }
    out
}

/// Fixed 60 s window rate limiter for endpoints that are expensive or have
/// external side effects (pairing codes, ask, research, feed discovery).
/// `state` holds `(window_start, count)` and is process-global: at home-LAN
/// scale that is the honest granularity - it holds across reconnects, which
/// per-connection state cannot. `limit` is the per-window allowance; the
/// request that would exceed it is refused (not counted).
pub(crate) fn window_rate_allowed(state: &mut Option<(i64, u32)>, now_ts: i64, limit: u32) -> bool {
    if limit == 0 {
        return false; // an explicit "off" switch refuses everything
    }
    match *state {
        Some((start, count)) if now_ts - start < 60 => {
            if count >= limit {
                false
            } else {
                *state = Some((start, count + 1));
                true
            }
        }
        _ => {
            *state = Some((now_ts, 1));
            true
        }
    }
}

/// Upper bound on tracked peers before the oldest window is evicted (T70).
pub(crate) const RATE_LIMITER_CAP: usize = 256;

/// T70: fixed-window rate limiter keyed by peer IP, bounded to
/// `RATE_LIMITER_CAP` windows. It wraps the pure `window_rate_allowed` so the
/// per-window logic (and its unit test) stays in one place; the map only
/// selects which peer's window to consult. Different peers get independent
/// quotas, so one busy client can no longer exhaust another's allowance. At
/// the cap a new peer evicts the oldest window, keeping memory bounded on a
/// long-running serve process.
pub(crate) struct RateLimiter {
    windows: HashMap<IpAddr, Option<(i64, u32)>>,
}

impl RateLimiter {
    pub(crate) fn new() -> Self {
        Self {
            windows: HashMap::new(),
        }
    }

    /// Consume one unit of `peer`'s window. Returns false (without counting)
    /// when the peer has reached `limit` in the current 60 s window.
    pub(crate) fn allow(&mut self, peer: IpAddr, now_ts: i64, limit: u32) -> bool {
        if limit == 0 {
            return false; // an explicit "off" switch refuses everything
        }
        if self.windows.len() >= RATE_LIMITER_CAP && !self.windows.contains_key(&peer) {
            // Bound memory: drop the peer whose window started earliest.
            let mut oldest_key: Option<IpAddr> = None;
            let mut oldest_start = i64::MAX;
            for (&k, w) in &self.windows {
                if let Some((s, _)) = w.as_ref()
                    && *s < oldest_start
                {
                    oldest_start = *s;
                    oldest_key = Some(k);
                }
            }
            if let Some(ok) = oldest_key {
                self.windows.remove(&ok);
            }
        }
        let state = self.windows.entry(peer).or_insert(None);
        window_rate_allowed(state, now_ts, limit)
    }
}

/// T12: after a short pairing code is accepted, issue a browser session
/// token (32 hex chars from /dev/urandom) as its own expiring pairing row.
/// G10: read 16 random bytes from `src` and hex-encode them. Split out from
/// the urandom open so the failure path is injectable in tests.
pub(crate) fn session_token_from<R: Read>(src: &mut R) -> Option<String> {
    let mut bytes = [0u8; 16];
    src.read_exact(&mut bytes).ok()?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{b:02x}"));
    }
    Some(out)
}

/// T71: read 8 random bytes from `src` and hex-encode them (16 chars) as a
/// pairing code. The `session_token_from`-style seam for pairing: split out
/// from the urandom open so the failure path is injectable in tests (a
/// `Failing` reader yields None, and `issue_pairing` must then fail closed
/// rather than mint a guessable code).
pub(crate) fn pairing_code_from<R: Read>(src: &mut R) -> Option<String> {
    let mut bytes = [0u8; 8];
    src.read_exact(&mut bytes).ok()?;
    let mut out = String::with_capacity(16);
    for b in bytes {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{b:02x}"));
    }
    Some(out)
}

pub(crate) fn issue_session(conn: &Connection) -> Option<String> {
    let token = random_session_token()?;
    let hash = sha256_hex(&token);
    // T71: check the insert; a session whose row could not be written would
    // hand out a cookie that never validates, so fail closed instead.
    conn.execute(
        "INSERT INTO pairings(code_hash,label,created,expires) VALUES(?1,'browser session',?2,?3)",
        params![hash, now(), now() + 30 * 86_400],
    )
    .ok()?;
    Some(token)
}

pub(crate) fn pairing_valid(conn: &Connection, code: &str) -> bool {
    let hash = sha256_hex(code);
    conn.query_row(
        "SELECT expires,revoked FROM pairings WHERE code_hash=?1",
        [&hash],
        |r| Ok(r.get::<_, i64>(0)? < now() || r.get::<_, i64>(1)? != 0),
    )
    .is_ok_and(|bad| !bad)
}

/// One-time pairing code: a valid code is revoked when it is redeemed, so
/// observing the code later cannot mint another 30-day session.
pub(crate) fn consume_pairing(conn: &Connection, code: &str) -> bool {
    let hash = sha256_hex(code);
    conn.execute(
        "UPDATE pairings SET revoked=1 WHERE code_hash=?1 AND revoked=0 AND expires>=?2",
        params![hash, now()],
    )
    .is_ok_and(|n| n == 1)
}

pub(crate) fn cmd_pair(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("revoke") => {
            let Ok(id) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
                eprintln!("usage: rainbow pair revoke <id>");
                std::process::exit(2);
            };
            conn.execute("UPDATE pairings SET revoked=1 WHERE id=?1", [id])
                .ok();
            println!("pairing {id} revoked");
        }
        Some("list") => {
            if let Ok(mut st) =
                conn.prepare("SELECT id,label,expires,revoked FROM pairings ORDER BY id")
                && let Ok(rows) = st.query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                })
            {
                for r in rows.flatten() {
                    println!("{} | {} | expires={} revoked={}", r.0, r.1, r.2, r.3);
                }
            }
        }
        _ => match issue_pairing(&conn, args.first().map_or("device", String::as_str)) {
            Ok((id, code)) => {
                println!("pairing {id} code {code} (expires in 15 minutes; pair over HTTPS only)");
            }
            Err(e) => {
                eprintln!("pairing failed: {e}");
                std::process::exit(1);
            }
        },
    }
}

pub(crate) fn pair_page_html() -> String {
    "<div class=\"page-head\"><h1 class=\"page-title\">Pair this device</h1><p>LAN media access</p></div>\
<div class=\"panel panel-flush\"><p class=\"note\">Run <code>rainbow pair phone</code> on the server, then enter the 15-minute code here. Pairing enables media on this device for 30 days. Use HTTPS for pairing on networks you do not fully trust.</p><form class=\"inline-form\" data-action=\"pair\"><input id=\"pair-code\" placeholder=\"Pairing code\" aria-label=\"Pairing code\" autocomplete=\"off\" required><button>Pair device</button></form><div id=\"pair-ans\"></div></div>".to_string()
}
