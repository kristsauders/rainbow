#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
//! SSRF-guarded HTTP fetching via curl subprocess.

pub mod robots;
pub mod tdm;

use std::net::ToSocketAddrs;
use std::process::Command;

/// Typed fetch failures instead of opaque strings.
#[derive(Debug)]
pub enum FetchError {
    Blocked(String),
    Curl(String),
    /// The curl process itself failed (DNS, TLS, size cap, ...): `c` is its
    /// exit code, not an HTTP status.
    CurlExit(i32),
    /// The server answered with a non-success HTTP status.
    Http(i32),
    Empty,
}
impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::Blocked(m) => write!(f, "blocked: {m}"),
            FetchError::Curl(m) => write!(f, "curl: {m}"),
            FetchError::CurlExit(c) => write!(f, "curl exit {c}"),
            FetchError::Http(c) => write!(f, "HTTP {c}"),
            FetchError::Empty => write!(f, "empty response"),
        }
    }
}

pub fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                || o[0] == 0
                || (o[0] == 100 && (64..=127).contains(&o[1]))
        }
        std::net::IpAddr::V6(v6) => {
            let seg = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg[0] & 0xffc0) == 0xfe80
                || (seg[0] & 0xfe00) == 0xfc00
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| is_private_ip(std::net::IpAddr::V4(v4)))
        }
    }
}

/// T01: canonical authority parser for http(s) URLs. Rejects userinfo
/// (`user@host` tricks hide the real host from naive splitting), handles
/// bracketed IPv6 literals and returns the host without brackets plus the
/// effective port. No DNS work happens here so it stays pure and offline.
pub fn parse_http_target(url: &str) -> Result<(String, u16), String> {
    let u = url.trim();
    let (scheme, rest) = if let Some(r) = u.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = u.strip_prefix("http://") {
        ("http", r)
    } else {
        return Err("only http/https URLs".into());
    };
    if rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL contains whitespace or control characters".into());
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Err("missing host".into());
    }
    if authority.contains('@') {
        return Err("URL userinfo is not allowed".into());
    }
    let (host, port_part) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some(close) = after_open.find(']') else {
            return Err("unterminated IPv6 host".into());
        };
        let inside = &after_open[..close];
        if inside.is_empty() || inside.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("invalid IPv6 host".into());
        }
        let tail = &after_open[close + 1..];
        let port_part = if tail.is_empty() {
            None
        } else if let Some(port) = tail.strip_prefix(':') {
            Some(port)
        } else {
            return Err("invalid host suffix".into());
        };
        (inside.to_string(), port_part)
    } else {
        if authority.contains('[') || authority.contains(']') {
            return Err("invalid host brackets".into());
        }
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (authority.to_string(), None),
        }
    };
    if host.is_empty() {
        return Err("missing host".into());
    }
    let port = match port_part {
        Some(p) => p
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or("invalid port")?,
        None => {
            if scheme == "https" {
                443
            } else {
                80
            }
        }
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return Err("localhost/private hosts are blocked".into());
    }
    Ok((lower, port))
}

pub fn check_url(url: &str) -> Result<(), String> {
    let (host, port) = parse_http_target(url)?;
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        if is_private_ip(ip) {
            return Err("private IP blocked".into());
        }
        return Ok(());
    }
    // Best effort at check time (unit tests may run offline). The fetch
    // path fails closed in resolve_public_target.
    if let Ok(addrs) = (host.as_str(), port).to_socket_addrs() {
        for a in addrs {
            if is_private_ip(a.ip()) {
                return Err("resolves to private IP".into());
            }
        }
    }
    Ok(())
}

/// Resolve a URL's authority and return a public IP to pin with curl
/// `--resolve`. Fails closed when resolution fails or any answer is private.
pub fn resolve_public_target(url: &str) -> Result<(String, u16, std::net::IpAddr), String> {
    let (host, port) = parse_http_target(url)?;
    let addrs: Vec<std::net::SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve host: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err("host resolved to no addresses".into());
    }
    if let Some(bad) = addrs.iter().find(|a| is_private_ip(a.ip())) {
        return Err(format!("resolves to private IP {}", bad.ip()));
    }
    Ok((host, port, addrs[0].ip()))
}

pub static TEMP_HEADER_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn unique_temp_header(tag: &str, hop: usize) -> std::path::PathBuf {
    let seq = TEMP_HEADER_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!(
        "rainbow-{tag}-{}-{seq}-{hop}-{nanos}.txt",
        std::process::id()
    ))
}

pub fn curl_once(
    url: &str,
    extra_headers: &[(String, String)],
    pin: Option<(&str, u16, std::net::IpAddr)>,
    timeout_secs: u64,
) -> Result<(i32, String, Vec<u8>), FetchError> {
    curl_once_max(url, extra_headers, pin, timeout_secs, 1_048_576)
}

/// `curl_once` with an explicit download ceiling. Owner 2027-01-01:
/// lead-image fetches allow more bytes than the 1 MB HTML default while
/// staying bounded; callers re-encode before anything is served.
fn curl_once_max(
    url: &str,
    extra_headers: &[(String, String)],
    pin: Option<(&str, u16, std::net::IpAddr)>,
    timeout_secs: u64,
    max_filesize: u64,
) -> Result<(i32, String, Vec<u8>), FetchError> {
    let header_path = unique_temp_header("headers", 0);
    let mut args: Vec<String> = vec![
        "-sS".into(),
        "--max-time".into(),
        timeout_secs.to_string(),
        "--max-filesize".into(),
        max_filesize.to_string(),
        "-A".into(),
        "Rainbow/0.1 (+local news reader)".into(),
        "-H".into(),
        "Accept-Encoding: identity".into(),
        "-D".into(),
        header_path.to_string_lossy().into_owned(),
        "-w".into(),
        "\n%{http_code}".into(),
        "--proto".into(),
        "=http,https".into(),
        "--proto-redir".into(),
        "=http,https".into(),
    ];
    if let Some((host, port, ip)) = pin {
        let addr = if ip.is_ipv6() {
            format!("[{ip}]")
        } else {
            ip.to_string()
        };
        args.extend(["--resolve".into(), format!("{host}:{port}:{addr}")]);
    }
    for (k, v) in extra_headers {
        args.extend(["-H".into(), format!("{k}: {v}")]);
    }
    args.push(url.into());
    let out = Command::new("curl")
        .args(&args)
        .output()
        .map_err(|e| FetchError::Curl(format!("curl unavailable: {e}")))?;
    let headers = std::fs::read_to_string(&header_path).unwrap_or_default();
    let _ = std::fs::remove_file(&header_path);
    if !out.status.success() {
        return Err(FetchError::CurlExit(out.status.code().unwrap_or(-1)));
    }
    // Split the appended "\n%{http_code}" off the raw stdout. The body can
    // be binary (lead images), so it must not pass through a UTF-8
    // conversion or the bytes get mangled; the status code is ASCII and
    // follows the last newline. Callers that want text convert here.
    let (body, status) = split_body_and_status(&out.stdout);
    Ok((status, headers, body))
}

/// Splits `curl`'s stdout (body + the appended newline-and-status-code
/// suffix) into raw body bytes and the parsed status code. Binary-safe:
/// the body never goes through a UTF-8 conversion (a lossy pass once
/// replaced every non-UTF-8 byte of a lead image with U+FFFD, so
/// `image_magic` rejected all downloads). A body that itself ends in
/// newlines is fine: the status code has no newline, so the last newline
/// is always the separator.
fn split_body_and_status(stdout: &[u8]) -> (Vec<u8>, i32) {
    let Some(pos) = stdout.iter().rposition(|&b| b == b'\n') else {
        return (stdout.to_vec(), -1);
    };
    let body = stdout[..pos].to_vec();
    let code = String::from_utf8_lossy(&stdout[pos + 1..]).into_owned();
    let status: i32 = code.trim().parse().unwrap_or(-1);
    (body, status)
}

pub fn header_value<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        if k.eq_ignore_ascii_case(name) {
            Some(v.trim())
        } else {
            None
        }
    })
}

/// Resolve a (possibly relative) redirect target against the current URL.
pub fn resolve_location(current: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_string();
    }
    let Some(scheme_end) = current.find("://") else {
        return location.to_string();
    };
    let after = &current[scheme_end + 3..];
    let host_end = after.find('/').unwrap_or(after.len());
    let origin = &current[..scheme_end + 3 + host_end];
    if location.starts_with('/') {
        format!("{origin}{location}")
    } else {
        // Relative to the directory of the current path.
        let dir = current[..current.rfind('/').unwrap_or(scheme_end + 2)].to_string();
        format!("{dir}/{location}")
    }
}

pub const MAX_REDIRECTS: usize = 3;

/// Fetch following redirects hop-by-hop: every `Location` is re-checked
/// with `check_url` before the next request, so a public URL cannot
/// bounce the fetch into a private address. Returns final headers + body.
pub fn fetch_hop_by_hop(
    url: &str,
    extra_headers: &[(String, String)],
    timeout_secs: u64,
) -> Result<(i32, String, Vec<u8>), FetchError> {
    fetch_hop_by_hop_max(url, extra_headers, timeout_secs, 1_048_576)
}

fn fetch_hop_by_hop_max(
    url: &str,
    extra_headers: &[(String, String)],
    timeout_secs: u64,
    max_filesize: u64,
) -> Result<(i32, String, Vec<u8>), FetchError> {
    let mut current = url.to_string();
    for hop in 0..=MAX_REDIRECTS {
        let (host, port, ip) = resolve_public_target(&current).map_err(FetchError::Blocked)?;
        let (status, headers, body) = curl_once_max(
            &current,
            extra_headers,
            Some((&host, port, ip)),
            timeout_secs,
            max_filesize,
        )?;
        if (300..400).contains(&status)
            && let Some(loc) = header_value(&headers, "location")
        {
            if hop == MAX_REDIRECTS {
                return Err(FetchError::Http(status));
            }
            current = resolve_location(&current, loc);
            continue;
        }
        return Ok((status, headers, body));
    }
    Err(FetchError::Http(-1))
}

/// Fetch following redirects hop-by-hop: every `Location` is re-checked
/// with `check_url` before the next request, so a public URL cannot
/// bounce the fetch into a private address. Returns final headers + body.
#[allow(dead_code)]
pub fn fetch_url(url: &str, timeout_secs: u64) -> Result<String, FetchError> {
    let (status, _headers, body) = fetch_hop_by_hop(url, &[], timeout_secs)?;
    if !status.to_string().starts_with('2') {
        return Err(FetchError::Http(status));
    }
    if body.is_empty() {
        return Err(FetchError::Empty);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// Lead-image fetch (owner 2027-01-01): the same SSRF-pinned hop-by-hop
/// discipline as article fetches, with an 8 MB ceiling instead of 1 MB.
/// Returns the raw bytes; callers sniff the format and re-encode before
/// anything is served.
pub fn fetch_image(url: &str, timeout_secs: u64) -> Result<Vec<u8>, FetchError> {
    const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
    let (status, _headers, body) = fetch_hop_by_hop_max(url, &[], timeout_secs, MAX_IMAGE_BYTES)?;
    if !status.to_string().starts_with('2') {
        return Err(FetchError::Http(status));
    }
    if body.is_empty() {
        return Err(FetchError::Empty);
    }
    Ok(body)
}

/// I03: conditional fetch. Sends stored validators, returns Fresh body with
/// fresh validators, `NotModified` on `304`, or a typed error. One bad source
/// never affects the others: callers record status per source and continue.
pub enum FetchOutcome {
    Fresh(String, String, String),
    NotModified,
}

pub fn fetch_conditional(
    url: &str,
    etag: &str,
    last_modified: &str,
    timeout_secs: u64,
) -> Result<FetchOutcome, FetchError> {
    let mut extra: Vec<(String, String)> = Vec::new();
    if !etag.is_empty() {
        extra.push(("If-None-Match".into(), etag.to_string()));
    }
    if !last_modified.is_empty() {
        extra.push(("If-Modified-Since".into(), last_modified.to_string()));
    }
    let (status, headers, body) = fetch_hop_by_hop(url, &extra, timeout_secs)?;
    decide_conditional(status, &headers, &body)
}

/// Pure decision for a conditional-fetch response, kept separate so the
/// 304 / error / empty-body rules are unit-testable without network.
pub fn decide_conditional(
    status: i32,
    headers: &str,
    body: &[u8],
) -> Result<FetchOutcome, FetchError> {
    if status == 304 {
        return Ok(FetchOutcome::NotModified);
    }
    if !status.to_string().starts_with('2') {
        return Err(FetchError::Http(status));
    }
    if body.is_empty() {
        return Err(FetchError::Empty);
    }
    Ok(FetchOutcome::Fresh(
        String::from_utf8_lossy(body).into_owned(),
        header_value(headers, "etag").unwrap_or("").to_string(),
        header_value(headers, "last-modified")
            .unwrap_or("")
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::split_body_and_status;

    #[test]
    fn split_body_and_status_keeps_binary_body_bytes_intact() {
        // A JPEG body: FFD8FF... E0 + "\n200". The old lossy-UTF-8 pass
        // replaced every byte here with U+FFFD and image_magic rejected
        // the download; the split must return the exact bytes.
        let mut stdout = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x66];
        stdout.extend_from_slice(b"\n200");
        let (body, status) = split_body_and_status(&stdout);
        assert_eq!(status, 200);
        assert_eq!(body, vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x66]);
    }

    #[test]
    fn split_body_and_status_handles_text_and_newline_edges() {
        // Plain text body.
        let (body, status) = split_body_and_status(b"<html>hi</html>\n200");
        assert_eq!(status, 200);
        assert_eq!(body, b"<html>hi</html>");
        // Body that itself ends with newlines: the last newline is still
        // the separator (the status code carries none).
        let (body, status) = split_body_and_status(b"line\n\n\n404");
        assert_eq!(status, 404);
        assert_eq!(body, b"line\n\n");
        // Empty body with a status.
        let (body, status) = split_body_and_status(b"\n304");
        assert_eq!(status, 304);
        assert_eq!(body.len(), 0);
        // No newline at all: status -1, body preserved as-is.
        let (body, status) = split_body_and_status(b"no-status-here");
        assert_eq!(status, -1);
        assert_eq!(body, b"no-status-here");
    }
}
