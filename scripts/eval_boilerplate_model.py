#!/usr/bin/env python3
"""Evaluation: model-assisted boilerplate identification at ingest (2026-12-30).

Candidate from improvements.md ## Open: after the deterministic cleaner
(doubled bylines, signup lines, "(file photo)" captions), can a local
model identify remaining non-prose paragraphs (photo captions, nav
lines) without flagging real prose?

Method: sample articles from the live article_texts store (including
the two known-remainder stories 522 and 812), ask the already-loaded
local model to quote every non-prose paragraph, and compare its flags
with the deterministic cleaner's verdict on the same paragraphs:

  agree      - model flags what the cleaner also drops (or both keep).
  new-flag   - model flags a paragraph the cleaner keeps: a candidate
               pattern the deterministic pass misses.
  false-pos  - model flags a paragraph that is plainly article prose
               (judged by the cleaner keeping it AND a length/punctuation
               sanity check); wiring a model pass on this signal would
               drop real content.

The model runs synchronously (batch, already-loaded model only, no
eviction). Temperature 0, JSON-only answers.

Usage: python3 scripts/eval_boilerplate_model.py [endpoint] [model]
Exit code 0 always; this is a measurement, not a gate.
"""

import json
import sqlite3
import sys
import urllib.request

DEFAULT_ENDPOINT = "http://127.0.0.1:9292/v1"
DEFAULT_MODEL = "strata-qwen4"
SAMPLE = 15

SYSTEM = (
    "You clean news articles for a reading feed. You are given one article "
    "split into numbered paragraphs. List every paragraph that is NOT "
    "article prose: bylines, photo captions, navigation labels, newsletter "
    "or signup lines, publisher credits, image/file credits. Article "
    "prose, leads, quotes and datelines (e.g. 'KYIV (AP) -') ARE prose and "
    "must not be listed. Answer ONLY with JSON: {\"non_prose\": [numbers]}. "
    "An empty list is a valid answer."
)


def chat(endpoint, model, user):
    req = urllib.request.Request(
        endpoint.rstrip("/") + "/chat/completions",
        data=json.dumps(
            {
                "model": model,
                "temperature": 0,
                "messages": [
                    {"role": "system", "content": SYSTEM},
                    {"role": "user", "content": user},
                ],
            }
        ).encode(),
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=120) as r:
        out = json.load(r)
    return out["choices"][0]["message"]["content"]


def parse_flags(reply):
    i = reply.find("{")
    j = reply.rfind("}")
    if i == -1 or j == -1:
        return None
    try:
        obj = json.loads(reply[i : j + 1])
        return [int(x) for x in obj.get("non_prose", [])]
    except (ValueError, TypeError):
        return None


# Mirror of rainbow-extract is_boilerplate_paragraph (keep in sync).
BOILERPLATE_TOKENS = [
    "subscribe",
    "sign up for",
    "cookie policy",
    "newsletter",
    "all rights reserved",
    "update by email",
    ", external for more news",
]


def cleaner_drops(text):
    lower = text.lower()
    if any(b in lower for b in BOILERPLATE_TOKENS):
        return True
    if "(file photo)" in lower:
        return True
    if "follow us on" in lower and any(
        p in lower for p in ("twitter", "facebook", "instagram")
    ):
        return True
    idx = lower.find("video, ")
    if idx != -1:
        rest = lower[idx + len("video, "):]
        if rest[:1].isdigit() and ":" in rest:
            return True
    if lower.startswith("warning: this story contains"):
        return True
    if lower.startswith("additional reporting:"):
        return True
    if lower.startswith("latest ") and lower.endswith("news & headlines"):
        return True
    words = text.split()
    if 6 <= len(words) <= 40:
        half = len(words) // 2
        for k in range(3, half + 1):
            if words[:k] == words[len(words) - k :]:
                return True
    return False


def main():
    endpoint = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_ENDPOINT
    model = sys.argv[2] if len(sys.argv) > 2 else DEFAULT_MODEL
    con = sqlite3.connect("data/rainbow.sqlite3")
    rows = con.execute(
        "SELECT story_id, body FROM article_texts WHERE body != '' "
        "ORDER BY story_id"
    ).fetchall()
    # Known-remainder stories first, then a spread of the rest.
    by_id = dict(rows)
    ordered = [sid for sid in (522, 812) if sid in by_id]
    ordered += [sid for sid in by_id if sid not in ordered][: SAMPLE - len(ordered)]
    agree = new_flag = false_pos = parse_fail = 0
    findings = []
    for sid in ordered:
        paras = [p.strip() for p in by_id[sid].split("\n\n") if p.strip()]
        if not paras:
            continue
        numbered = "\n\n".join(f"[{n}] {p}" for n, p in enumerate(paras))
        try:
            reply = chat(endpoint, model, numbered[:12000])
        except Exception as e:  # network/timeout: count and move on
            parse_fail += 1
            print(f"story {sid}: chat failed: {e}")
            continue
        flags = parse_flags(reply)
        if flags is None:
            parse_fail += 1
            print(f"story {sid}: unparseable reply: {reply[:80]!r}")
            continue
        flagged = set(flags)
        for n, p in enumerate(paras):
            model_says = n in flagged
            cleaner_says = cleaner_drops(p)
            if model_says == cleaner_says:
                agree += 1
            elif model_says and not cleaner_says:
                # New pattern candidate unless it is plainly prose.
                looks_prose = len(p) > 60 and p.rstrip()[-1:] in ".!?…"
                if looks_prose:
                    false_pos += 1
                    findings.append(("false-pos", sid, n, p[:100]))
                else:
                    new_flag += 1
                    findings.append(("new-flag", sid, n, p[:100]))
        print(f"story {sid}: model flagged {sorted(flagged)}")
    print()
    print(f"agree: {agree}  new-flag: {new_flag}  false-pos: {false_pos}  "
          f"parse-fail: {parse_fail}")
    for kind, sid, n, snippet in findings:
        print(f"  {kind}: story {sid} para {n}: {snippet!r}")


if __name__ == "__main__":
    main()
