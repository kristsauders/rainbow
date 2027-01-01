//! robots.txt honoring (RFC 9309), the etiquette layer next to the SSRF
//! guard. The guard decides *where* we may connect; this decides *which
//! paths the publisher asked us not to crawl*. Feeds the owner subscribed to
//! are an explicit offer and skip this; opt-in article fetch and source
//! discovery go through it.
//!
//! Behaviour choices, all deliberate:
//! - Fail open. If robots.txt cannot be fetched (network error, non-200,
//!   unresolvable/private host) the target is allowed, matching RFC 9309 and
//!   every reputable crawler. robots.txt is publisher preference, not a
//!   security boundary; the SSRF guard is the boundary and it fails closed.
//! - One request per host, cached for [`ROBOTS_TTL_SECS`], keyed by lowercase
//!   host (scheme/port folded; robots.txt is conventionally per-host).
//! - Malformed lines are skipped, not fatal. An empty `Disallow` allows all.
//! - Longest matching pattern wins; on a tie `Allow` beats `Disallow`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// How long a fetched robots.txt is trusted.
pub const ROBOTS_TTL_SECS: u64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub pattern: String,
    pub allow: bool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Parse robots.txt into the rules that apply to a generic crawler: groups
/// whose User-agent is `*` or names `rainbow`. Groups, comments and blank
/// lines follow RFC 9309; anything unparseable is skipped.
pub fn parse_robots(text: &str) -> Vec<Rule> {
    let mut rules = Vec::new();
    let mut agents: Vec<String> = Vec::new();
    let mut seen_rule = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((field, value)) = line.split_once(':') else {
            continue; // no colon: not a rule line
        };
        let field = field.trim().to_ascii_lowercase();
        let value = value.trim();
        match field.as_str() {
            "user-agent" => {
                if seen_rule {
                    agents.clear(); // a rule closed the previous group
                    seen_rule = false;
                }
                agents.push(value.to_ascii_lowercase());
            }
            "disallow" | "allow" => {
                seen_rule = true;
                let relevant = agents.iter().any(|a| a == "*" || a.contains("rainbow"));
                // An empty Disallow means "allow everything": record nothing.
                if relevant && !value.is_empty() {
                    rules.push(Rule {
                        pattern: value.to_string(),
                        allow: field == "allow",
                    });
                }
            }
            _ => {} // unknown field: skip
        }
    }
    rules
}

/// Does one pattern match a path? Supports the two RFC 9309 wildcards: `*`
/// (any run of characters) and a trailing `$` (end anchor). Without `*` the
/// pattern is a prefix (exact when anchored).
fn pattern_matches(pattern: &str, path: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    let anchored = pattern.ends_with('$');
    let pat = pattern.strip_suffix('$').unwrap_or(pattern);
    if pat.is_empty() {
        return anchored && path.is_empty();
    }
    if !pat.contains('*') {
        return if anchored {
            path == pat
        } else {
            path.starts_with(pat)
        };
    }
    let parts: Vec<&str> = pat.split('*').collect();
    if !path.starts_with(parts[0]) {
        return false;
    }
    let mut rest = &path[parts[0].len()..];
    for mid in &parts[1..parts.len() - 1] {
        if mid.is_empty() {
            continue;
        }
        match rest.find(mid) {
            Some(pos) => rest = &rest[pos + mid.len()..],
            None => return false,
        }
    }
    let last = parts[parts.len() - 1];
    if last.is_empty() {
        return true; // pattern ends in '*': the rest matches
    }
    if anchored {
        rest.ends_with(last)
    } else {
        rest.find(last).is_some()
    }
}

/// Pure decision: is `path` allowed under `rules`? No matching rule, or an
/// `Allow` match, allows it; the longest matching pattern wins, `Allow` wins
/// ties.
pub fn path_allowed(rules: &[Rule], path: &str) -> bool {
    let mut best: Option<(usize, bool)> = None;
    for r in rules {
        if pattern_matches(&r.pattern, path) {
            let len = r.pattern.len();
            let better = match best {
                None => true,
                Some((blen, ballow)) => len > blen || (len == blen && r.allow && !ballow),
            };
            if better {
                best = Some((len, r.allow));
            }
        }
    }
    match best {
        None => true,
        Some((_, allow)) => allow,
    }
}

/// Pure composition used by tests and callers that already hold the text:
/// `None` (robots could not be fetched) allows; otherwise match the path.
pub fn robots_block(url: &str, robots: Option<&str>) -> bool {
    let Some(text) = robots else {
        return false;
    };
    !path_allowed(&parse_robots(text), &path_query_of(url))
}

/// Split a URL into scheme, host (no brackets), effective port and the
/// path+query to match against. Mirrors `parse_http_target`'s acceptance.
fn split_target(url: &str) -> Option<(String, String, u16, String)> {
    let (scheme, rest) = url
        .strip_prefix("https://")
        .map(|r| ("https", r))
        .or_else(|| url.strip_prefix("http://").map(|r| ("http", r)))?;
    let (host, port) = crate::parse_http_target(url).ok()?;
    let authority_len = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let mut path_query = rest[authority_len..].split('#').next().unwrap_or("");
    if path_query.is_empty() {
        path_query = "/";
    }
    Some((scheme.to_string(), host, port, path_query.to_string()))
}

fn path_query_of(url: &str) -> String {
    split_target(url).map_or_else(|| "/".to_string(), |(_, _, _, pq)| pq)
}

type RobotsCache = HashMap<String, (u64, Option<String>)>;
static CACHE: OnceLock<Mutex<RobotsCache>> = OnceLock::new();

fn cache() -> &'static Mutex<RobotsCache> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Fetch (or reuse a cached) robots.txt for a URL's host. `None` means it
/// could not be fetched, which the caller treats as "allow everything".
fn robots_text(url: &str, timeout_secs: u64) -> Option<String> {
    let (scheme, host, port, _) = split_target(url)?;
    let key = host.clone();
    if let Some((ts, text)) = cache()
        .lock()
        .ok()
        .and_then(|c| c.get(&key).map(|(ts, text)| (*ts, text.clone())))
        && now_secs().saturating_sub(ts) < ROBOTS_TTL_SECS
    {
        return text;
    }
    let host_field = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let robots_url = format!("{scheme}://{host_field}:{port}/robots.txt");
    let fetched = crate::resolve_public_target(&robots_url)
        .ok()
        .and_then(|(h, p, ip)| {
            crate::curl_once(&robots_url, &[], Some((&h, p, ip)), timeout_secs).ok()
        })
        .filter(|(status, _, _)| *status == 200)
        .map(|(_, _, body)| String::from_utf8_lossy(&body).into_owned());
    if let Ok(mut c) = cache().lock() {
        c.insert(key, (now_secs(), fetched.clone()));
    }
    fetched
}

/// Should we fetch `url`? True when allowed (including the fail-open cases).
pub fn robots_allows(url: &str, timeout_secs: u64) -> bool {
    !robots_block(url, robots_text(url, timeout_secs).as_deref())
}

/// C06: the cached robots.txt text for a URL's host, without applying the
/// crawl rules. The TDM layer reads AI/TDM reservation directives from it;
/// `None` means it could not be fetched (the caller's documented fail-open
/// applies - this is not a security boundary, the SSRF guard is).
pub fn robots_text_for(url: &str, timeout_secs: u64) -> Option<String> {
    robots_text(url, timeout_secs)
}

/// Test seam: pre-seed a host's robots.txt so the disallow path can be
/// proven offline (the fetch path is SSRF-guarded, so a local server can
/// never serve robots.txt). Key is the lowercase host.
pub fn robots_cache_seed(host: &str, text: Option<&str>) {
    if let Ok(mut c) = cache().lock() {
        c.insert(
            host.to_ascii_lowercase(),
            (now_secs(), text.map(String::from)),
        );
    }
}

/// Test seam: drop every cached robots.txt.
pub fn robots_cache_clear() {
    if let Ok(mut c) = cache().lock() {
        c.clear();
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str) -> Vec<Rule> {
        parse_robots(text)
    }

    #[test]
    fn parses_star_group_and_skips_noise() {
        let r = rules(
            "# comment\n\nUser-agent: *\nDisallow: /private\n   \nAllow: /private/public\nUnknown: x\nnocolon\n",
        );
        assert_eq!(r.len(), 2);
        assert!(!r[0].allow && r[0].pattern == "/private");
        assert!(r[1].allow && r[1].pattern == "/private/public");
    }

    #[test]
    fn empty_disallow_records_nothing() {
        // An empty Disallow means "allow everything": no rule is recorded.
        assert_eq!(rules("User-agent: *\nDisallow:\n"), [] as [Rule; 0]);
    }

    #[test]
    fn only_star_and_rainbow_groups_count() {
        let r = rules("User-agent: somebot\nDisallow: /other\nUser-agent: *\nDisallow: /mine\n");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].pattern, "/mine");
        let r2 = rules("User-agent: rainbow\nDisallow: /r\n");
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].pattern, "/r");
    }

    #[test]
    fn multi_agent_group_shares_rules() {
        let r = rules("User-agent: googlebot\nUser-agent: Rainbow/0.1\nDisallow: /multi\n");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].pattern, "/multi");
    }

    #[test]
    fn matching_is_prefix_anchored_and_wildcard() {
        let r = rules(
            "User-agent: *\nDisallow: /private\nAllow: /private/public\nDisallow: /tmp/*.log$\nDisallow: /old/*\n",
        );
        // Plain prefix.
        assert!(!path_allowed(&r, "/private/x"));
        assert!(path_allowed(&r, "/public"));
        // Longer Allow wins over the shorter Disallow.
        assert!(path_allowed(&r, "/private/public/x"));
        // Trailing-$ wildcard anchored to the end.
        assert!(!path_allowed(&r, "/tmp/a.log"));
        assert!(path_allowed(&r, "/tmp/a.log.txt"));
        // Trailing-* prefix wildcard.
        assert!(!path_allowed(&r, "/old/thing"));
        assert!(path_allowed(&r, "/new/thing"));
    }

    #[test]
    fn no_matching_rule_allows() {
        let r = rules("User-agent: *\nDisallow: /x\n");
        assert!(path_allowed(&r, "/anything/else"));
    }

    #[test]
    fn allow_wins_equal_length_tie() {
        let r = rules("User-agent: *\nDisallow: /a\nAllow: /a\n");
        assert!(path_allowed(&r, "/a"));
    }

    #[test]
    fn robots_block_fails_open_without_text() {
        // No robots.txt could be fetched: allow.
        assert!(!robots_block("https://example.com/x", None));
    }

    #[test]
    fn robots_block_matches_path_and_query() {
        let text = "User-agent: *\nDisallow: /search\n";
        assert!(robots_block("https://example.com/search?q=x", Some(text)));
        assert!(!robots_block("https://example.com/news/1", Some(text)));
    }

    #[test]
    fn robots_allows_fails_open_on_unresolvable_host() {
        // .invalid never resolves (RFC 2606); the fetch fails and we allow.
        // Hermetic: no network, no cache dependence.
        assert!(robots_allows("https://rainbow-robots-test.invalid/x", 1));
    }

    #[test]
    fn robots_allows_fails_open_on_private_host() {
        // The SSRF guard refuses to fetch robots.txt from a private host, so
        // the fail-open path allows (the guard still blocks the real fetch).
        assert!(robots_allows("http://127.0.0.1/x", 1));
    }

    #[test]
    fn seeded_cache_drives_the_disallow_path() {
        // The fetch path is SSRF-guarded, so a local server can never serve
        // robots.txt; seeding the cache is how the disallow path is proven.
        robots_cache_seed(
            "robots-seeded.example",
            Some("User-agent: *\nDisallow: /secret\n"),
        );
        assert!(!robots_allows(
            "https://robots-seeded.example/secret/page",
            1
        ));
        assert!(robots_allows("https://robots-seeded.example/public", 1));
        // Seeded None text fails open.
        robots_cache_seed("robots-seeded-none.example", None);
        assert!(robots_allows(
            "https://robots-seeded-none.example/anything",
            1
        ));
    }
}
