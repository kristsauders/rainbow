#!/usr/bin/env python3
"""Evaluation: LLM-assisted event clustering vs the title-token rule.

The feed clusters versions of one event with same_event() in
crates/rainbow-cli (title tokens, shared >= 3, shared/union >= 0.6,
different sources). This script asks the local model whether candidate
pairs describe the same real-world event, in two buckets:

  baseline-true  pairs same_event() already merges (precision check)
  near-miss      pairs just below the rule: shared == 2, or ratio in
                 [0.4, 0.6) (recall check: duplicates the rule misses)

Evaluation only. No production code path changes; the result goes into
docs/eval-clustering-*.md and, if wiring ever follows, a decision entry.

Usage: scripts/eval_clustering.py [db_path] [--days 14] [--cap 40]
"""
import argparse
import itertools
import json
import re
import sqlite3
import sys
import time
import urllib.request

STOP = {
    "the", "a", "an", "of", "in", "on", "to", "for", "and", "with", "at", "by", "from", "is",
    "are", "was", "were", "be", "been", "after", "before", "over", "under", "says", "say",
    "new", "live", "updates", "update", "as", "its", "it", "that", "this", "will", "has",
    "have", "had", "not", "but", "or", "into", "out", "about", "more", "than", "amid", "what",
    "why", "how", "who", "when", "where", "could", "would", "should",
}


def tokens(title: str):
    seen = []
    for w in re.split(r"[^a-z0-9]+", title.lower()):
        if len(w) >= 2 and w not in STOP and w not in seen:
            seen.append(w)
    return seen


def bucket(a, b):
    """Classify a pair relative to same_event(): 'true', 'near', or None."""
    ta, tb = tokens(a[1]), tokens(b[1])
    if len(ta) < 3 or len(tb) < 3:
        return None
    sa, sb = set(ta), set(tb)
    shared, union = len(sa & sb), len(sa | sb)
    if shared * 10 >= union * 6:
        return "true"
    if shared == 2 or (union and shared * 10 >= union * 4):
        return "near"
    return None


def ask_model(pairs, endpoint, model, cap):
    out = []
    sysmsg = (
        "You judge news equivalence. You are told two headlines from different "
        "outlets. Answer whether both describe the same real-world event (same "
        "incident/decision/development, not merely a similar topic). Reply with "
        'JSON only: {"same": true} or {"same": false}.'
    )
    for i, (a, b) in enumerate(itertools.islice(pairs, cap)):
        user = f"Headline A ({a[2]}): {a[1]}\nHeadline B ({b[2]}): {b[1]}"
        req = urllib.request.Request(
            endpoint.rstrip("/") + "/chat/completions",
            data=json.dumps({
                "model": model,
                "temperature": 0,
                "messages": [
                    {"role": "system", "content": sysmsg},
                    {"role": "user", "content": user},
                ],
            }).encode(),
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(req, timeout=120) as r:
                body = json.load(r)
            content = body["choices"][0]["message"]["content"]
            m = re.search(r"\{.*\}", content, re.S)
            same = json.loads(m.group(0))["same"] if m else None
        except Exception as e:  # provider trouble is part of the evidence
            same = f"error: {e}"
        out.append((a, b, same))
        print(f"[{i + 1}/{min(cap, len(pairs))}] same={same} :: {a[1][:60]} | {b[1][:60]}")
        time.sleep(0.2)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("db", nargs="?", default="data/rainbow.sqlite3")
    ap.add_argument("--days", type=int, default=14)
    ap.add_argument("--cap", type=int, default=40)
    ap.add_argument("--endpoint", default="http://127.0.0.1:9292/v1")
    ap.add_argument("--model", default="strata-qwen4")
    args = ap.parse_args()

    conn = sqlite3.connect(args.db)
    cutoff = int(time.time()) - args.days * 86400
    rows = conn.execute(
        "SELECT id,title,source,published FROM stories WHERE published>=? ORDER BY published DESC",
        (cutoff,),
    ).fetchall()
    # Cap the window so the pair scan stays sane.
    rows = rows[:1000]
    base_true, near = [], []
    for a, b in itertools.combinations(rows, 2):
        if a[2].lower() == b[2].lower():
            continue
        k = bucket(a, b)
        if k == "true":
            base_true.append((a, b))
        elif k == "near":
            ta, tb = set(tokens(a[1])), set(tokens(b[1]))
            shared, union = len(ta & tb), len(ta | tb)
            # Rank the near bucket by overlap so the capped sample tests
            # the pairs closest to the rule, not the noisiest.
            near.append((-shared, -(shared * 10 / union if union else 0), a, b))
    near.sort(key=lambda t: (t[0], t[1]))
    near = [(a, b) for (_, _, a, b) in near]
    print(f"stories={len(rows)} baseline-true={len(base_true)} near-miss={len(near)}")
    results = {"true": ask_model(base_true, args.endpoint, args.model, args.cap),
               "near": ask_model(near, args.endpoint, args.model, args.cap)}
    print(json.dumps(results, default=str, indent=1)[:4000])


if __name__ == "__main__":
    main()