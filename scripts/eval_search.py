#!/usr/bin/env python3
"""Evaluation: /search FTS ranking on the live store (2026-12-30).

search_fts() joins terms with OR and issues no ORDER BY, so results
come back in index scan order: a story matching one common word ("ai")
outranks the true multi-word answer, and the true answer can fall
outside the LIMIT entirely ("google ai code theft" never returned the
Gemini breach stories at all).

Variants compared (all LIMIT 20, mirroring the handler; terms use the
production keywords() rule, stopwords included — bm25's idf weighting
handles them):

  A current     - OR match, no ORDER BY (production today).
  B bm25        - OR match, ORDER BY bm25(stories_fts). The minimal
                  candidate ship: one clause added, terms unchanged.
  C and-then-bm25 - AND match + bm25 when the AND set is non-empty,
                  otherwise OR + bm25.

Metric: does an expected story (event clusters count) appear top-1 /
top-3 / top-5? Question set and expected stories are the same pinned
set as scripts/eval_ask.py, so the two evaluations stay consistent.

Usage: python3 scripts/eval_search.py [path-to-sqlite3]
Exit code 0 always; this is a measurement, not a gate.
"""

import sqlite3
import sys

# Pinned question set (2026-12-30 live store); expected sets list every
# stored story that legitimately answers the query (clusters).
QUESTIONS = [
    ("what happened with the Google AI model theft", {640, 506, 519, 12}),
    ("Meta AI chief slur apology", {1435, 1444, 808, 1390}),
    ("Times Square ball drop 2027 watch", {1449}),
    ("FBI reward J train stabbing", {1450}),
    ("White House war powers notification Cuba", {1428}),
    ("Pentagon warns China taiwan", {1406}),
    ("Titan organic molecule life", {741}),
    ("Riemann hypothesis proof", {1437, 459, 339}),
    ("nonalcoholic spirits Dry January", {1423}),
    ("stop freezer burn food", {1424}),
    ("Gucci owner milk big spenders cows", {1443, 248}),
    ("most popular baby names New York 2026", {1430}),
    ("Cuban president airstrikes world leaders", {1397}),
    ("ADÉLA fan behavior family", {1454}),
]


def terms(query):
    """Production keywords(): trim punctuation, lowercase, len>2.
    Stopwords stay (bm25 idf weighting suppresses them)."""
    ts = [w.strip(".,!?;:'\"").lower() for w in query.split()]
    return [t for t in ts if len(t) > 2]



def expr(ts, joiner):
    return (" " + joiner + " ").join(f'"{t}"' for t in ts)


def run(con, query, variant, limit=20):
    ts = terms(query)
    if not ts:
        return []
    if variant == "A":
        sql = ("SELECT rowid FROM stories_fts WHERE stories_fts MATCH ? "
               "LIMIT ?")
        rows = con.execute(sql, (expr(ts, "OR"), limit)).fetchall()
        return [r[0] for r in rows]
    if variant == "B":
        sql = ("SELECT rowid FROM stories_fts WHERE stories_fts MATCH ? "
               "ORDER BY bm25(stories_fts) LIMIT ?")
        rows = con.execute(sql, (expr(ts, "OR"), limit)).fetchall()
        return [r[0] for r in rows]
    if variant == "C":
        rows = con.execute(
            "SELECT rowid FROM stories_fts WHERE stories_fts MATCH ? "
            "ORDER BY bm25(stories_fts) LIMIT ?",
            (expr(ts, "AND"), limit),
        ).fetchall()
        ids = [r[0] for r in rows]
        if ids:
            return ids
        rows = con.execute(
            "SELECT rowid FROM stories_fts WHERE stories_fts MATCH ? "
            "ORDER BY bm25(stories_fts) LIMIT ?",
            (expr(ts, "OR"), limit),
        ).fetchall()
        return [r[0] for r in rows]
    raise ValueError(variant)


def main():
    db = sys.argv[1] if len(sys.argv) > 1 else "data/rainbow.sqlite3"
    con = sqlite3.connect(db)
    for label, variant in (
        ("A current (OR, scan order)", "A"),
        ("B bm25-ranked OR", "B"),
        ("C and-then-bm25", "C"),
    ):
        hits = {1: 0, 3: 0, 5: 0}
        misses = []
        for q, exp in QUESTIONS:
            ids = run(con, q, variant)
            if ids and ids[0] in exp:
                hits[1] += 1
            else:
                misses.append((q, ids[0] if ids else None, sorted(exp)))
            if any(i in exp for i in ids[:3]):
                hits[3] += 1
            if any(i in exp for i in ids[:5]):
                hits[5] += 1
        print(
            f"{label}: top1 {hits[1]}/{len(QUESTIONS)}  "
            f"top3 {hits[3]}/{len(QUESTIONS)}  "
            f"top5 {hits[5]}/{len(QUESTIONS)}"
        )
        for m in misses:
            print(f"   miss: {m}")


if __name__ == "__main__":
    main()
