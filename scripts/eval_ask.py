#!/usr/bin/env python3
"""Evaluation: ask() story selection on the live store (2026-12-30).

Compares three variants of the ask candidate pipeline against a pinned
question set with expected stories:

  A current      - load_stories() pool (feed_order drops significance-0
                   filler when >= 5 substantive stories exist) + raw
                   keywords() terms (stopwords included).
  B full-pool    - load_stories_sorted() pool (every stored story),
                   raw keywords.
  C full+stop    - full pool + content keywords (small English stopword
                   list removed).

Metric: does the expected story win top-1 / appear top-3? Expected sets
allow cluster duplicates (same event reported by several stories).

Usage: python3 scripts/eval_ask.py [path-to-sqlite3]
Exit code 0 always; this is a measurement, not a gate.
"""

import sqlite3
import sys

# Pinned question set (2026-12-30 live store). Expected sets list every
# stored story that legitimately answers the question (event clusters).
QUESTIONS = [
    ("what happened with the Google AI model theft", {640, 506, 519, 12}),
    ("Meta AI chief slur apology", {1435, 1444, 808}),
    ("Times Square ball drop 2027 watch", {1449}),
    ("FBI reward J train stabbing", {1450}),
    ("White House war powers notification Cuba", {1428}),
    ("Pentagon warns China taiwan", {1406}),
    ("Titan organic molecule life", {741}),
    ("Riemann hypothesis proof", {1437, 459}),
    ("nonalcoholic spirits Dry January", {1423}),
    ("stop freezer burn food", {1424}),
    ("Gucci owner milk big spenders cows", {1443, 248}),
    ("most popular baby names New York 2026", {1430}),
    ("Cuban president airstrikes world leaders", {1397}),
    ("ADÉLA fan behavior family", {1454}),
]

STOPWORDS = {
    "what", "happened", "with", "the", "that", "this", "for", "from",
    "are", "was", "were", "how", "why", "when", "where", "which", "who",
    "did", "does", "do", "had", "has", "have", "could", "would", "should",
    "there", "their", "about", "into", "over", "after", "before", "out",
    "than", "then", "them", "they", "some", "such", "only", "other",
    "more", "most", "much", "many", "very", "just", "now", "here", "also",
    "been", "being", "and", "but", "not", "you", "your", "yours", "own",
    "same", "too", "can", "will", "one", "all", "any", "each", "per",
    "via", "gets", "gives", "says", "said", "tell", "told", "becomes",
}


def terms(query, filtered):
    ts = [w.strip(".,!?;:'\"").lower() for w in query.split()]
    ts = [t for t in ts if len(t) > 2]
    return [t for t in ts if t not in STOPWORDS] if filtered else ts


def score(ts, story):
    hay = f"{story[1]} {story[2]} {story[3]}".lower()
    return sum(1 for t in ts if t in hay)


def top(query, stories, filtered, full_pool, n=3):
    ts = terms(query, filtered)
    if not full_pool:
        # mirror feed_order's filler drop
        substantive = sum(1 for s in stories if s[4] > 0)
        if substantive >= 5:
            stories = [s for s in stories if s[4] > 0]
    scored = sorted(
        ((score(ts, s), s[4], s[0], s[1]) for s in stories if score(ts, s) > 0),
        key=lambda x: (-x[0], -x[1]),
    )
    return scored[:n]


def main():
    db = sys.argv[1] if len(sys.argv) > 1 else "data/rainbow.sqlite3"
    con = sqlite3.connect(db)
    stories = con.execute(
        "SELECT id, title, summary, body, significance FROM stories"
    ).fetchall()
    for label, (filtered, full) in {
        "A current": (False, False),
        "B full-pool": (False, True),
        "C full+stop": (True, True),
    }.items():
        hits1 = hits3 = 0
        misses = []
        for q, exp in QUESTIONS:
            t = top(q, stories, filtered, full)
            if t and t[0][2] in exp:
                hits1 += 1
            else:
                misses.append((q, t[0][2] if t else None, sorted(exp)))
            if any(x[2] in exp for x in t):
                hits3 += 1
        print(f"{label}: top1 {hits1}/{len(QUESTIONS)}  top3 {hits3}/{len(QUESTIONS)}")
        for m in misses:
            print(f"   miss: {m}")


if __name__ == "__main__":
    main()
