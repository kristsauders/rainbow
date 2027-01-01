#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
//! Config-driven local provider adapters and strategy resolution (E04/E06).
//! C04 adds the cloud-only remote provider adapter (`rainbow_llm::remote`),
//! compiled only under the `cloud` feature; the local path below is
//! untouched and stays loopback-only.

#[cfg(feature = "cloud")]
pub mod remote;

use serde_json::{Value, json};
use std::net::IpAddr;
use std::process::Command;

/// E04: provider adapters are config-driven; no default remote endpoint.
/// Prompts are versioned and built in; a model result is only used when
/// a loopback/local provider is configured, otherwise extractive fallback.
#[derive(Debug, Clone, PartialEq)]
pub struct Provider {
    pub task: String,
    pub endpoint: String,
    pub policy: String,
    pub model: String,
}
pub fn provider_for(entries: &[(String, String)], task: &str) -> Option<Provider> {
    providers_from_config(entries)
        .into_iter()
        .find(|pr| pr.task == task && is_local_endpoint(&pr.endpoint))
}
pub fn providers_from_config(entries: &[(String, String)]) -> Vec<Provider> {
    let mut out = Vec::new();
    for (k, v) in entries {
        if let Some(rest) = k.strip_prefix("model.")
            && let Some((task, field)) = rest.rsplit_once('.')
        {
            match field {
                "endpoint" => out.push(Provider {
                    task: task.to_string(),
                    endpoint: v.clone(),
                    policy: "loaded-only".into(),
                    model: String::new(),
                }),
                "policy" => {
                    if let Some(pr) = out.iter_mut().find(|pr| pr.task == task) {
                        pr.policy.clone_from(v);
                    }
                }
                "model" => {
                    if let Some(pr) = out.iter_mut().find(|pr| pr.task == task) {
                        pr.model.clone_from(v);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// E04/E06: local OpenAI-compatible chat completion via curl (no extra
/// crates). Loopback/LAN endpoints only (checked by callers via
/// `provider_for`). `model` is resolved from config or by asking the
/// endpoint's `/models` for its first loaded model. Returns the reply
/// text, or None on any transport/parse failure so callers fall back.
pub fn chat_completion(endpoint: &str, model: &str, system: &str, user: &str) -> Option<String> {
    let base = endpoint.trim_end_matches('/');
    let url = chat_url(base);
    let model = resolve_model(base, model)?;
    let payload = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "temperature": 0.2,
        // Generous: reasoning models spend tokens thinking before the
        // visible answer; 512 returned empty content live on 2026-12-30.
        "max_tokens": 2048
    });
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "120",
            "-H",
            "Content-Type: application/json",
            "-d",
            &payload.to_string(),
            &url,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let text = v
        .get("choices")?
        .as_array()?
        .first()?
        .get("message")?
        .get("content")?
        .as_str()?;
    if text.trim().is_empty() {
        None
    } else {
        Some(text.trim().to_string())
    }
}

/// T87: the chat/completions URL for a base endpoint.
fn chat_url(base: &str) -> String {
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

/// T87: resolve the model name from config, or ask the endpoint's
/// `/models` for its first loaded model when none is configured.
fn resolve_model(base: &str, model: &str) -> Option<String> {
    if !model.is_empty() {
        return Some(model.to_string());
    }
    let out = Command::new("curl")
        .args(["-sS", "--max-time", "10", &format!("{base}/models")])
        .output()
        .ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let id = v
        .get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_str()?
        .to_string();
    Some(id)
}

/// T87: streaming variant of `chat_completion`. Calls the local
/// OpenAI-compatible endpoint with `stream: true` via `curl -N --no-buffer`,
/// reads the SSE lines incrementally, and invokes `on_delta` for each
/// content fragment as it arrives (so the caller can forward tokens as they
/// land). `on_delta` returns false to stop early (the client went away):
/// the child curl is killed and None is returned. Otherwise returns the
/// full accumulated text, or None when nothing usable arrived, so callers
/// fall back to the extractive answer. Grounding is the caller's job
/// (validated excerpts only); this never invents text.
pub fn chat_completion_stream(
    endpoint: &str,
    model: &str,
    system: &str,
    user: &str,
    mut on_delta: impl FnMut(&str) -> bool,
) -> Option<String> {
    use std::io::BufRead as _;
    let base = endpoint.trim_end_matches('/');
    let url = chat_url(base);
    let model = resolve_model(base, model)?;
    let payload = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "temperature": 0.2,
        "max_tokens": 2048,
        "stream": true
    });
    let mut child = Command::new("curl")
        .args([
            "-sS",
            "-N",
            "--no-buffer",
            "--max-time",
            "120",
            "-H",
            "Content-Type: application/json",
            "-d",
            &payload.to_string(),
            &url,
        ])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let reader = std::io::BufReader::new(child.stdout.take()?);
    let mut full = String::new();
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let Some(rest) = line.trim().strip_prefix("data:") else {
            continue;
        };
        let rest = rest.trim();
        if rest == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(rest) else {
            continue;
        };
        let delta = v
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(Value::as_str);
        if let Some(d) = delta
            && !d.is_empty()
        {
            if !on_delta(d) {
                // The client is gone: kill the model call instead of
                // reading (and billing for) the rest of the answer.
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            full.push_str(d);
        }
    }
    let _ = child.wait();
    if full.trim().is_empty() {
        None
    } else {
        Some(full.trim().to_string())
    }
}
/// T50/F6: canonical loopback-only endpoint check. The old string-prefix
/// test accepted lookalike hosts (`127.attacker.example`,
/// `localhost.attacker.example`) and the LAN ranges. This parses the URL:
/// http scheme only, no userinfo/whitespace/control/percent characters, the
/// host must be 127.0.0.0/8, `::1`, or exactly "localhost", and the port must
/// be 1-65535 (80 when omitted). LAN model servers would be a separate
/// owner decision (docs/architecture.md §8).
pub fn is_local_endpoint(ep: &str) -> bool {
    let Some(rest) = ep.strip_prefix("http://") else {
        return false;
    };
    // The authority runs to the end of the URL; anything that could smuggle
    // credentials, whitespace, or control characters past the check fails.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty()
        || authority.contains('@')
        || authority
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '%')
    {
        return false;
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(without_bracket) => {
            let Some((h, tail)) = without_bracket.split_once(']') else {
                return false;
            };
            if !tail.is_empty() && !tail.starts_with(':') {
                return false;
            }
            (h, tail.strip_prefix(':').unwrap_or(""))
        }
        None => match authority.rsplit_once(':') {
            Some((h, p)) => (h, p),
            None => (authority, ""),
        },
    };
    let port_ok = if port.is_empty() {
        true
    } else {
        port.parse::<u16>().is_ok_and(|p| p >= 1)
    };
    if !port_ok {
        return false;
    }
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}
/// G18: (host, port) from an http endpoint URL; port 80 when omitted.
/// Bracketed IPv6 hosts are accepted; anything unparseable is None so
/// callers report "unknown" instead of guessing.
pub fn endpoint_host_port(ep: &str) -> Option<(String, u16)> {
    let rest = ep.strip_prefix("http://")?;
    let hostport = rest.split('/').next()?.trim_end_matches('/');
    let (host, port) = match hostport.strip_prefix('[') {
        Some(without_bracket) => {
            let (h, tail) = without_bracket.split_once(']')?;
            let tail = tail.strip_prefix(':').unwrap_or("");
            (
                format!("[{h}]"),
                if tail.is_empty() {
                    80
                } else {
                    tail.parse().ok()?
                },
            )
        }
        None => match hostport.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse().ok()?),
            None => (hostport.to_string(), 80),
        },
    };
    if host.is_empty() {
        return None;
    }
    Some((host, port))
}
pub fn prompt_for(task: &str) -> Option<(&'static str, &'static str)> {
    match task {
        "ask" => Some((
            "ask@1",
            "Answer only from the supplied evidence. Cite story id and revision. If evidence is insufficient, abstain.",
        )),
        "research" => Some((
            "research@1",
            "Gather evidence first, then write. Every claim needs a validated passage. Stop within step and token limits.",
        )),
        "figures" => Some((
            "figures@1",
            "List sentences from the supplied text that contain a number and a unit, one per line, copied verbatim. Add nothing that is not in the text.",
        )),
        // F2: timeline contract. summary@1 asked for plain text only;
        // @2 added the grounded timeline contract (evaluated in
        // docs/eval-timeline-2026-12-30.md). @3 (owner 2027-01-01):
        // timelines only when they genuinely earn their place - a real
        // sequence of dated developments, including an unfolding event's
        // schedule - never for a single event or one-off announcement,
        // and no entry may restate another. Two eval rounds same day:
        // round 1 over-suppressed ceasefire/tariff timelines; round 2
        // (this wording) adds the unfolding-event inclusion clause.
        "summary" => Some((
            "summary@3",
            "Write a short factual summary (2-4 sentences) of the supplied story text. State only facts present in the text: no opinions, no speculation, no added context. Then decide whether a timeline genuinely helps: add one ONLY if the piece reports a real sequence of two or more distinct dated developments - an unfolding event (including its schedule of upcoming dates), a multi-stage process, or a dated chronology - where the ordered list adds real clarity. A piece that reports today's news inside an ongoing event and also gives that event's dated schedule or history qualifies. Do NOT add a timeline for a single announcement, a one-off event, an opinion, essay, review or list, or any piece with fewer than two distinct dated developments; in those cases set \"timeline\" to \"NONE\". When you do add one: 2-5 short entries, each a date (as written in the text) followed by one factual line; every entry must add new information, and no two entries may state the same fact with different wording or dates. Every date, number and name in a timeline entry must appear verbatim in the text. Reply with JSON only: {\"summary\": \"...\", \"timeline\": [\"...\"]} or {\"summary\": \"...\", \"timeline\": \"NONE\"}. If the text is too thin to summarize faithfully, reply with exactly INSUFFICIENT.",
        )),
        "comparison" => Some((
            "comparison@1",
            "You are comparing how different news sources cover the same event. The stored text of each source is given, labelled with its name. Write one short line per source saying what it emphasizes or how it frames the event. Then, only where the texts support it, list claims the sources agree on, claims they dispute, and facts only one source reports. Ground everything strictly in the supplied texts: no outside knowledge, no invented claims, no ideology or political labels, no false balance. If the texts are too thin or do not actually overlap, reply with exactly INSUFFICIENT.",
        )),
        // S05: identical wording to the evaluated prompt in
        // scripts/eval_clustering.py (docs/eval-clustering-2026-12-30.md).
        "cluster" => Some((
            "cluster@1",
            "You judge news equivalence. You are told two headlines from different outlets. Answer whether both describe the same real-world event (same incident/decision/development, not merely a similar topic). Reply with JSON only: {\"same\": true} or {\"same\": false}.",
        )),
        _ => None,
    }
}
/// E06: Ask and Research strategies are switched independently of the
/// model endpoint. `model` only takes effect with a local provider;
/// otherwise the extractive strategy runs, with the same read-only
/// contract and response shape.
pub fn strategy_for(entries: &[(String, String)], task: &str) -> &'static str {
    match entries
        .iter()
        .find(|(k, _)| k == &format!("agent.{task}.strategy"))
        .map(|(_, v)| v.as_str())
    {
        Some("model") => "model",
        _ => "extractive",
    }
}
/// E06: bounded retries for model-backed calls. At most 2 retries
/// (3 attempts total); cancellation is checked before each attempt
/// via the `cancelled` predicate. Extractive fallback never retries.
/// Seam until live model execution lands; exercised by tests.
#[allow(dead_code)]
pub fn call_with_retries<T, E>(
    cancelled: impl Fn() -> Option<E>,
    mut call: impl FnMut() -> Result<T, E>,
) -> Result<T, E> {
    for attempt in 0..3 {
        if let Some(e) = cancelled() {
            return Err(e);
        }
        match call() {
            Ok(v) => return Ok(v),
            Err(e) if attempt >= 2 => return Err(e),
            Err(_) => {}
        }
    }
    // Attempt 2 (the third and last) always returns from the match above.
    unreachable!("retry loop always returns by the third attempt")
}

pub fn effective_strategy(entries: &[(String, String)], task: &str) -> &'static str {
    if strategy_for(entries, task) == "model" && provider_available(entries, task) {
        "model"
    } else {
        "extractive"
    }
}

pub fn provider_available(entries: &[(String, String)], task: &str) -> bool {
    providers_from_config(entries)
        .iter()
        .any(|pr| pr.task == task && is_local_endpoint(&pr.endpoint))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g18_endpoint_host_port_parses_hosts_and_ports() {
        assert_eq!(
            endpoint_host_port("http://127.0.0.1:9292/v1"),
            Some(("127.0.0.1".into(), 9292))
        );
        assert_eq!(
            endpoint_host_port("http://localhost/v1"),
            Some(("localhost".into(), 80))
        );
        assert_eq!(
            endpoint_host_port("http://[::1]:9292/v1"),
            Some(("[::1]".into(), 9292))
        );
        assert_eq!(
            endpoint_host_port("http://[::1]"),
            Some(("[::1]".into(), 80))
        );
        // Non-http schemes and malformed ports are not guessable.
        assert_eq!(endpoint_host_port("https://127.0.0.1:9292/v1"), None);
        assert_eq!(endpoint_host_port("http://127.0.0.1:port/v1"), None);
        assert_eq!(endpoint_host_port("not a url"), None);
    }
}
