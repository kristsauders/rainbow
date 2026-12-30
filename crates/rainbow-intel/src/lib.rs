#![allow(clippy::must_use_candidate)]
//! Intelligence: experiment scoring/comparison (M03) and trend detection (L03).

use rainbow_core::Story;
use serde_json::{Value, json};

pub fn recorded_response(case: &Value) -> String {
    // Deterministic stand-in for a recorded candidate output, built
    // from the case annotations so scorers exercise real signals.
    let id = case.get("id").and_then(Value::as_str).unwrap_or("");
    let ann = case.get("annotations");
    if ann
        .and_then(|a| a.get("should_abstain"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        return "abstain".into();
    }
    let mut out = String::from(id);
    for kw in ann
        .and_then(|a| a.get("keywords"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        out.push(' ');
        out.push_str(kw.as_str().unwrap_or(""));
    }
    for cit in ann
        .and_then(|a| a.get("citations"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        {
            use std::fmt::Write as _;
            let _ = write!(out, " [citation: {}]", cit.as_str().unwrap_or(""));
        }
    }
    out
}

/// M02: score one recorded output independently on abstention,
/// meaning preservation and citation validity. Dimensions do not
/// mask each other, so a good answer with a bad citation still
/// fails only the citation dimension.
pub fn score_case(case: &Value, output: &str) -> Value {
    let ann = case.get("annotations").cloned().unwrap_or(json!({}));
    let should_abstain = ann
        .get("should_abstain")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let abstention_ok = should_abstain == output.trim_start().starts_with("abstain");
    let keywords: Vec<&str> = ann
        .get("keywords")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect());
    let meaning_ok = keywords.iter().all(|k| output.contains(k));
    let expected: Vec<&str> = ann
        .get("citations")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect());
    let mut produced = Vec::new();
    let mut rest = output;
    while let Some(start) = rest.find("[citation: ") {
        let tail = &rest[start + "[citation: ".len()..];
        if let Some(end) = tail.find(']') {
            produced.push(&tail[..end]);
            rest = &tail[end + 1..];
        } else {
            break;
        }
    }
    let citation_ok = expected
        .iter()
        .all(|e| output.contains(&format!("[citation: {e}]")))
        && produced.iter().all(|p| expected.contains(p));
    json!({"abstention_ok": abstention_ok, "meaning_ok": meaning_ok, "citation_ok": citation_ok})
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 * q).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

#[allow(clippy::too_many_lines)]
pub fn build_report(suite: &Value, candidates: &Value) -> Value {
    let mut cases: Vec<Value> = suite
        .get("cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    cases.sort_by(|a, b| {
        a.get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(b.get("id").and_then(Value::as_str).unwrap_or(""))
    });
    let cands: Vec<Value> = candidates
        .get("candidates")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut results = Vec::new();
    let mut summaries: Vec<Value> = Vec::new();
    let mut slice_summaries: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    // Resource skip (model-evaluation §1): a candidate marked
    // unavailable or given a skip reason is recorded, not run,
    // and never silently counted as a failure or a pass.
    let runnable: Vec<&Value> = cands.iter().filter(|cand| {
        let reason = if cand.get("available").and_then(Value::as_bool) == Some(false) {
            Some("unavailable")
        } else {
            cand.get("skip_reason").and_then(Value::as_str).filter(|s| !s.is_empty())
        };
        match reason {
            Some(r) => { skipped.push(json!({"candidate": cand.get("model").and_then(Value::as_str).unwrap_or(""), "reason": r})); false }
            None => true,
        }
    }).collect();
    let mut latencies: std::collections::BTreeMap<String, Vec<f64>> =
        std::collections::BTreeMap::new();
    for c in &cases {
        let id = c.get("id").and_then(Value::as_str).unwrap_or("");
        for cand in &runnable {
            let failed = cand
                .get("failures")
                .and_then(Value::as_array)
                .is_some_and(|f| f.iter().any(|x| x.as_str() == Some(id)));
            let output = if failed {
                String::new()
            } else {
                recorded_response(c)
            };
            let score = if failed {
                json!({"abstention_ok": false, "meaning_ok": false, "citation_ok": false})
            } else {
                score_case(c, &output)
            };
            let timing = cand.get("timing").and_then(Value::as_str).unwrap_or("warm");
            let latency_ms = cand
                .get("latencies_ms")
                .and_then(Value::as_object)
                .and_then(|m| m.get(id))
                .and_then(Value::as_f64);
            if let Some(ms) = latency_ms {
                latencies
                    .entry(format!(
                        "{}|{}",
                        cand.get("model").and_then(Value::as_str).unwrap_or(""),
                        timing
                    ))
                    .or_default()
                    .push(ms);
            }
            let key = format!(
                "{}|{}|{}",
                cand.get("model").and_then(Value::as_str).unwrap_or(""),
                c.get("role").and_then(Value::as_str).unwrap_or(""),
                c.get("split").and_then(Value::as_str).unwrap_or("")
            );
            if let Some(s) = summaries
                .iter_mut()
                .find(|s| s.get("key").and_then(Value::as_str) == Some(key.as_str()))
            {
                s["total"] = json!(s["total"].as_u64().unwrap_or(0) + 1);
                for dim in ["abstention_ok", "meaning_ok", "citation_ok"] {
                    if score[dim].as_bool().unwrap_or(false) {
                        s[dim] = json!(s[dim].as_u64().unwrap_or(0) + 1);
                    }
                }
            } else {
                summaries.push(json!({
                    "key": key,
                    "candidate": cand.get("model").and_then(Value::as_str).unwrap_or(""),
                    "role": c.get("role").and_then(Value::as_str).unwrap_or(""),
                    "split": c.get("split").and_then(Value::as_str).unwrap_or(""),
                    "total": 1,
                    "abstention_ok": u64::from(u8::from(score["abstention_ok"].as_bool().unwrap_or(false))),
                    "meaning_ok": u64::from(u8::from(score["meaning_ok"].as_bool().unwrap_or(false))),
                    "citation_ok": u64::from(u8::from(score["citation_ok"].as_bool().unwrap_or(false))),
                }));
            }
            // M02: per-slice breakdown (multilingual, uncertainty, ...).
            // Cases without an explicit slice fall into "general".
            let slice = c.get("slice").and_then(Value::as_str).unwrap_or("general");
            let skey = format!("{key}|{slice}");
            if let Some(s) = slice_summaries
                .iter_mut()
                .find(|s| s.get("key").and_then(Value::as_str) == Some(skey.as_str()))
            {
                s["total"] = json!(s["total"].as_u64().unwrap_or(0) + 1);
                for dim in ["abstention_ok", "meaning_ok", "citation_ok"] {
                    if score[dim].as_bool().unwrap_or(false) {
                        s[dim] = json!(s[dim].as_u64().unwrap_or(0) + 1);
                    }
                }
            } else {
                slice_summaries.push(json!({
                    "key": skey, "candidate": cand.get("model").and_then(Value::as_str).unwrap_or(""),
                    "role": c.get("role").and_then(Value::as_str).unwrap_or(""),
                    "split": c.get("split").and_then(Value::as_str).unwrap_or(""),
                    "slice": slice, "total": 1,
                    "abstention_ok": u64::from(u8::from(score["abstention_ok"].as_bool().unwrap_or(false))),
                    "meaning_ok": u64::from(u8::from(score["meaning_ok"].as_bool().unwrap_or(false))),
                    "citation_ok": u64::from(u8::from(score["citation_ok"].as_bool().unwrap_or(false))),
                }));
            }
            results.push(json!({
                "case": id,
                "role": c.get("role").and_then(Value::as_str).unwrap_or(""),
                "split": c.get("split").and_then(Value::as_str).unwrap_or(""),
                "candidate": cand.get("model").and_then(Value::as_str).unwrap_or(""),
                "provider": cand.get("provider").and_then(Value::as_str).unwrap_or(""),
                "status": if failed { "failed" } else { "ok" },
                "timing": timing,
                "latency_ms": latency_ms,
                "output": output,
                "score": score,
            }));
        }
    }
    json!({
        "suite": suite.get("name").and_then(Value::as_str).unwrap_or(""),
        "prompt_version": suite.get("prompt_version").and_then(Value::as_str).unwrap_or(""),
        "schema_version": suite.get("schema_version").and_then(Value::as_str).unwrap_or(""),
        "scorer_version": suite.get("scorer_version").and_then(Value::as_str).unwrap_or(""),
        "results": results,
        "summaries": summaries,
        "slice_summaries": slice_summaries,
        "skipped": skipped,
        "timing_summaries": latencies.into_iter().map(|(key, mut vals)| {
            vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let (candidate, timing) = key.split_once('|').unwrap_or((&key, "warm"));
            json!({"candidate": candidate, "timing": timing, "n": vals.len(), "p50_ms": percentile(&vals, 0.5), "p95_ms": percentile(&vals, 0.95)})
        }).collect::<Vec<_>>(),
    })
}

/// M03: pair baseline and candidate report results by
/// (case, role, split) and verdict per role. Fewer than 3
/// held-out pairs, missing pairs, or any dimension regression
/// yields inconclusive/keep-baseline: never promote on thin
/// or unpaired evidence.
#[allow(clippy::cast_possible_wrap, clippy::cast_precision_loss)]
#[allow(clippy::too_many_lines)]
pub fn compare_reports(baseline: &Value, candidate: &Value) -> Value {
    fn pair<'a>(r: &'a Value, case: &str, role: &str, split: &str) -> Option<&'a Value> {
        r.get("results")
            .and_then(Value::as_array)?
            .iter()
            .find(|x| {
                x.get("case").and_then(Value::as_str) == Some(case)
                    && x.get("role").and_then(Value::as_str) == Some(role)
                    && x.get("split").and_then(Value::as_str) == Some(split)
            })
    }
    let mut roles: Vec<String> = Vec::new();
    for r in ["results"].into_iter().flat_map(|k| {
        candidate
            .get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|x| {
                x.get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            })
    }) {
        if !roles.contains(&r) {
            roles.push(r);
        }
    }
    let mut verdicts = Vec::new();
    for role in &roles {
        let mut heldout = 0u64;
        let mut missing = 0u64;
        let mut baseline_ok = 0u64;
        let mut candidate_ok = 0u64;
        let mut paired = 0u64;
        for c in candidate
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            if c.get("role").and_then(Value::as_str) != Some(role.as_str()) {
                continue;
            }
            let (case, split) = (
                c.get("case").and_then(Value::as_str).unwrap_or(""),
                c.get("split").and_then(Value::as_str).unwrap_or(""),
            );
            if split == "heldout" {
                heldout += 1;
            }
            let Some(b) = pair(baseline, case, role, split) else {
                missing += 1;
                continue;
            };
            paired += 1;
            let dims_ok = |r: &Value| {
                ["abstention_ok", "meaning_ok", "citation_ok"]
                    .iter()
                    .filter(|d| {
                        r.get("score")
                            .and_then(|s| s.get(**d))
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                    })
                    .count()
            };
            baseline_ok += u64::from(dims_ok(b) == 3);
            candidate_ok += u64::from(dims_ok(&c) == 3);
        }
        // Paired uncertainty: promote only when the paired win
        // exceeds twice the worst-case standard error of the
        // paired difference; a small lead on few pairs is noise.
        let diff = candidate_ok as i64 - baseline_ok as i64;
        let narrow = if paired == 0 {
            false
        } else {
            (diff as f64 / paired as f64) > 2.0 * (0.25f64 / paired as f64).sqrt()
        };
        let skipped_any = candidate
            .get("skipped")
            .and_then(Value::as_array)
            .is_some_and(|s| !s.is_empty());
        let verdict = if heldout < 3 || missing > 0 || paired == 0 || skipped_any {
            "inconclusive"
        } else if candidate_ok > baseline_ok && narrow {
            "promote-candidate"
        } else if candidate_ok > baseline_ok {
            "inconclusive"
        } else {
            "keep-baseline"
        };
        verdicts.push(json!({
            "role": role, "paired": paired, "heldout": heldout, "missing": missing,
            "baseline_all_ok": baseline_ok, "candidate_all_ok": candidate_ok, "verdict": verdict,
            "paired_diff": diff, "uncertainty": if narrow { "narrow" } else { "wide" },
            "suite": candidate.get("suite").and_then(Value::as_str).unwrap_or(""),
            "prompt_version": candidate.get("prompt_version").and_then(Value::as_str).unwrap_or(""),
            "schema_version": candidate.get("schema_version").and_then(Value::as_str).unwrap_or(""),
            "scorer_version": candidate.get("scorer_version").and_then(Value::as_str).unwrap_or(""),
            "candidate": candidate.get("results").and_then(Value::as_array).and_then(|a| a.iter().find(|x| x.get("role").and_then(Value::as_str) == Some(role.as_str())).and_then(|x| x.get("candidate").and_then(Value::as_str)).map(str::to_string)).unwrap_or_default(),
        }));
    }
    json!({"baseline_suite": baseline.get("suite").and_then(Value::as_str).unwrap_or(""), "candidate_suite": candidate.get("suite").and_then(Value::as_str).unwrap_or(""), "verdicts": verdicts})
}

/// L03: a trend needs corroboration: >= 3 stories from >= 2
/// distinct sources in the same topic. One noisy platform
/// spiking alone never becomes a trend.
pub fn detect_trends(stories: &[Story]) -> Vec<(String, usize, usize)> {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, (usize, std::collections::HashSet<&str>)> = HashMap::new();
    for s in stories {
        let e = counts.entry(s.topic.as_str()).or_default();
        e.0 += 1;
        e.1.insert(s.source.as_str());
    }
    let mut out: Vec<(String, usize, usize)> = counts
        .into_iter()
        .filter(|(_, (n, srcs))| *n >= 3 && srcs.len() >= 2)
        .map(|(t, (n, srcs))| (t.to_string(), n, srcs.len()))
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.1));
    out
}
