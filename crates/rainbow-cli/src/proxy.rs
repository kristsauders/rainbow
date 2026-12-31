//! R01 child packet: the rules-enforcing loopback proxy the anonymous browser
//! adapter must go through (architecture §6).
//!
//! The browser does its own DNS resolution and follows redirects, so checking
//! the target URL once before launch is not enough: a page can redirect or load
//! a subresource from a host that is not allow-listed, or from a private
//! address. Every request the browser makes passes through this proxy, which
//! re-applies the allow-list and the shared SSRF guard per request, pins the
//! resolved public IP, and refuses everything else. The listener binds to
//! `127.0.0.1` only, so nothing off this machine can reach it, and it is a pure
//! policy/relay component: it never touches the database. Refusals are recorded
//! in a bounded in-memory sink the caller drains into `browser_log`, so the
//! owner can see what the browser tried to reach and was denied.

use rainbow_fetch::{parse_http_target, resolve_public_target};
use std::io::{self, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::read_limited_line;

/// Longest request line or header line the proxy reads, in bytes.
const MAX_LINE: usize = 8192;
/// Idle bound on a proxied connection so a stuck tunnel cannot pin a thread.
const IO_TIMEOUT: Duration = Duration::from_secs(15);
/// Most denials one proxy records. A page that keeps hammering off-list hosts
/// cannot inflate memory or the audit log past this; the buffer simply stops
/// growing and the navigation still fails on the first denial it meets.
pub(crate) const MAX_DENIALS: usize = 32;

/// Shared, bounded denial sink: connection threads append the target they
/// refused; the caller drains it once the browser exits and persists it.
/// In-memory on purpose — the proxy itself stays database-free.
pub(crate) type Denials = Arc<Mutex<Vec<String>>>;

fn record_denial(denials: &Denials, target: &str) {
    if let Ok(mut g) = denials.lock()
        && g.len() < MAX_DENIALS
    {
        g.push(target.to_string());
    }
}

/// True when `host` is the allow entry itself or a subdomain of it.
pub(crate) fn host_allowed(allow: &str, host: &str) -> bool {
    allow.split(',').any(|a| {
        let a = a.trim().trim_start_matches('.');
        !a.is_empty() && (host == a || host.ends_with(&format!(".{a}")))
    })
}

/// The rules every browser request must pass (architecture §6), extracted so
/// tests can drive them without a socket. `target` is a full URL or a
/// `CONNECT` authority (`host[:port]`). Returns the host, port and the public
/// IP to pin.
///
/// Order matters: the allow-list is checked before any lookup, so a denied host
/// is refused without DNS (and the denial is testable offline); the SSRF guard
/// then fails closed on a private, loopback or link-local answer and pins the
/// resolved IP, exactly as every other fetch path does.
pub(crate) fn browser_request_ok(
    entries: &[(String, String)],
    target: &str,
) -> Result<(String, u16, IpAddr), String> {
    let url = if target.contains("://") {
        target.to_string()
    } else {
        format!("https://{target}")
    };
    // Scheme, credentials, userinfo, localhost and host:port, without DNS.
    let (host, _port) = parse_http_target(&url)?;
    let allow = entries
        .iter()
        .find(|(k, _)| k == "fetch.browser.allow")
        .map_or_default(|(_, v)| v.clone());
    if !host_allowed(&allow, &host) {
        return Err(format!("{host} is not in fetch.browser.allow"));
    }
    // Shared SSRF guard, fail-closed: resolve, reject private answers, pin.
    let (host, port, ip) = resolve_public_target(&url)?;
    Ok((host, port, ip))
}

/// A loopback-only proxy that enforces [`browser_request_ok`] on every request
/// the browser makes. [`crate::ingest::browser_fetch`] starts it, points the
/// browser at it, drains [`Self::denials`] when the navigation finishes, and
/// stops it.
pub(crate) struct BrowserProxy {
    port: u16,
    stop: Arc<AtomicBool>,
    denials: Denials,
}

impl BrowserProxy {
    /// Bind a `127.0.0.1` listener on an ephemeral port and serve until
    /// [`Self::stop`]. The entries are moved into the accept loop and shared
    /// with each connection thread, along with the denial sink.
    pub(crate) fn start(entries: Vec<(String, String)>) -> Result<Self, String> {
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|e| format!("browser proxy bind: {e}"))?;
        let port = listener
            .local_addr()
            .map(|a| a.port())
            .map_err(|e| format!("browser proxy addr: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("browser proxy nonblocking: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let loop_stop = Arc::clone(&stop);
        let entries = Arc::new(entries);
        let denials: Denials = Arc::new(Mutex::new(Vec::new()));
        let loop_denials = Arc::clone(&denials);
        // The accept loop lives in the spawn closure so the listener and the
        // shared entries are moved (consumed) into the thread instead of being
        // cloned-and-dropped function parameters.
        thread::spawn(move || {
            loop {
                if loop_stop.load(Ordering::SeqCst) {
                    break;
                }
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                        let _ = stream.set_nodelay(true);
                        let entries = Arc::clone(&entries);
                        let denials = Arc::clone(&loop_denials);
                        thread::spawn(move || handle_conn(stream, entries.as_slice(), &denials));
                    }
                    Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            port,
            stop,
            denials,
        })
    }

    /// The port the browser should use: `--proxy-server=http://127.0.0.1:{port}`.
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// End the accept loop; in-flight connections drain within their IO timeout.
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Drain everything the proxy refused during this navigation (off-list or
    /// private targets, mutating methods). The caller persists it; calling
    /// twice yields nothing the second time.
    pub(crate) fn denials(&self) -> Vec<String> {
        self.denials
            .lock()
            .map_or_default(|mut g| std::mem::take(&mut *g))
    }
}

/// Read one bounded request line and dispatch it. `CONNECT` tunnels; an
/// absolute-form `GET`/`HEAD` over `http://` is forwarded. Anything else (other
/// methods, `https` absolute-form, origin-form) is refused by closing, which the
/// browser treats as a failed navigation. Harvesting is read-only, so mutating
/// methods never leave the proxy; every refusal is recorded for the audit.
fn handle_conn(stream: TcpStream, entries: &[(String, String)], denials: &Denials) {
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = io::BufReader::new(clone);
    let Ok(Some(line)) = read_limited_line(&mut reader, MAX_LINE) else {
        return;
    };
    let mut parts = line.splitn(3, ' ');
    let method = parts.next().unwrap_or("").trim().to_string();
    let target = parts.next().unwrap_or("").trim().to_string();
    if method.eq_ignore_ascii_case("CONNECT") {
        tunnel(stream, &target, entries, denials);
    } else if (method.eq_ignore_ascii_case("GET") || method.eq_ignore_ascii_case("HEAD"))
        && target.starts_with("http://")
    {
        forward(stream, &mut reader, &method, &target, entries, denials);
    } else {
        // Refused by closing: record what was attempted so the audit shows it.
        record_denial(denials, if target.is_empty() { &method } else { &target });
    }
}

/// HTTPS tunneling: policy-check the `CONNECT` authority, connect to the pinned
/// public IP, answer `200`, then relay bytes until either side closes.
fn tunnel(mut stream: TcpStream, target: &str, entries: &[(String, String)], denials: &Denials) {
    let Ok((_host, port, ip)) = browser_request_ok(entries, target) else {
        record_denial(denials, target);
        deny(stream);
        return;
    };
    let Ok(up) = TcpStream::connect((ip, port)) else {
        refuse(stream);
        return;
    };
    if stream
        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
        .is_err()
    {
        return;
    }
    pump(stream, up);
}

/// Forward an absolute-form `http://` `GET`/`HEAD`: policy-check, connect to the
/// pinned IP, rewrite the request line to origin-form, forward the headers, then
/// relay the response. Only `GET`/`HEAD` reach here, so there is no request body
/// to lose to the header reader's buffer.
fn forward(
    stream: TcpStream,
    reader: &mut io::BufReader<TcpStream>,
    method: &str,
    target: &str,
    entries: &[(String, String)],
    denials: &Denials,
) {
    let Ok((_host, port, ip)) = browser_request_ok(entries, target) else {
        record_denial(denials, target);
        deny(stream);
        return;
    };
    let Ok(mut up) = TcpStream::connect((ip, port)) else {
        refuse(stream);
        return;
    };
    let mut headers = String::new();
    loop {
        match read_limited_line(reader, MAX_LINE) {
            Ok(Some(h)) if h.trim().is_empty() => break,
            Ok(Some(h)) => headers.push_str(&h),
            // EOF or an oversized line: nothing sane to forward.
            _ => return,
        }
    }
    let req = format!("{method} {} HTTP/1.1\r\n{headers}\r\n", origin_form(target));
    if up.write_all(req.as_bytes()).is_err() {
        return;
    }
    pump(stream, up);
}

/// `http://host/path?q` -> `/path?q` (or `/` when there is no path).
fn origin_form(url: &str) -> String {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    match rest.find('/') {
        Some(i) => rest[i..].to_string(),
        None => "/".to_string(),
    }
}

/// Relay bytes in both directions until either side closes, then tear both down
/// so a half-open tunnel cannot pin a thread. Each direction copies on its own
/// cloned handle and shuts its destination down when it finishes, unblocking the
/// other direction.
fn pump(mut a: TcpStream, mut b: TcpStream) {
    let Ok(a_w) = a.try_clone() else {
        return;
    };
    let Ok(b_r) = b.try_clone() else {
        return;
    };
    let relay = thread::spawn(move || {
        let mut r = b_r;
        let mut w = a_w;
        let _ = io::copy(&mut r, &mut w);
        let _ = w.shutdown(Shutdown::Both);
        let _ = r.shutdown(Shutdown::Both);
    });
    let _ = io::copy(&mut a, &mut b);
    let _ = a.shutdown(Shutdown::Both);
    let _ = b.shutdown(Shutdown::Both);
    let _ = relay.join();
}

/// A request that failed the allow-list or SSRF rules: refuse and close.
fn deny(mut stream: TcpStream) {
    let _ = stream
        .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}

/// The rules passed but the pinned upstream would not connect: say so honestly.
fn refuse(mut stream: TcpStream) {
    let _ = stream
        .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
}
