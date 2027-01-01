#!/usr/bin/env python3
"""Evaluation: summary@3 timeline contract on the live store (2027-01-01).

Owner direction: one-line timelines are not useful; timelines should only
appear where they genuinely add value. This measures how the summary@3
prompt (mirrored below from crates/rainbow-llm/src/lib.rs) behaves on ten
live stories spanning the three cases that matter:

  - single-entry timelines stored under summary@2 (should become NONE),
  - restated/near-duplicate entries (should lose the restatement),
  - genuine multi-entry event sequences (should be kept).

The script is read-only on the store and on the model; it prints the
stored (summary@2) timeline next to the new model answer. Usage:

    python3 scripts/eval_timeline_v3.py [path-to-sqlite3]

Exit code 0 always; this is a measurement, not a gate.
"""

import json
import sqlite3
import sys
import urllib.request

DEFAULT_ENDPOINT = "http://127.0.0.1:9292/v1"
DEFAULT_MODEL = "strata-qwen4"

# Mirrors summary@3 in crates/rainbow-llm/src/lib.rs. Keep in sync.
SYSTEM = """Write a short factual summary (2-4 sentences) of the supplied story text. State only facts present in the text: no opinions, no speculation, no added context. Then decide whether a timeline genuinely helps: add one ONLY if the piece reports a real sequence of two or more distinct dated developments - an unfolding event (including its schedule of upcoming dates), a multi-stage process, or a dated chronology - where the ordered list adds real clarity. A piece that reports today's news inside an ongoing event and also gives that event's dated schedule or history qualifies. Do NOT add a timeline for a single announcement, a one-off event, an opinion, essay, review or list, or any piece with fewer than two distinct dated developments; in those cases set "timeline" to "NONE". When you do add one: 2-5 short entries, each a date (as written in the text) followed by one factual line; every entry must add new information, and no two entries may state the same fact with different wording or dates. Every date, number and name in a timeline entry must appear verbatim in the text. Reply with JSON only: {"summary": "...", "timeline": ["..."]} or {"summary": "...", "timeline": "NONE"}. If the text is too thin to summarize faithfully, reply with exactly INSUFFICIENT."""

# (story_id, category) - pinned 2027-01-01 live store.
SAMPLE = [
    (743, "single-entry"),
    (1643, "single-entry"),
    (3256, "single-entry"),
    (3298, "single-entry"),
    (2677, "restated"),
    (208, "restated"),
    (1598, "genuine"),
    (2419, "genuine"),
    (3140, "genuine"),
    (906, "genuine"),
    (1673, "roundup-must-stay-NONE"),
    (1485, "roundup-must-stay-NONE"),
]


def chat(endpoint: str, model: str, user: str) -> str:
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
    with urllib.request.urlopen(req, timeout=180) as resp:
        v = json.load(resp)
    return v["choices"][0]["message"]["content"]


def main() -> None:
    db = sys.argv[1] if len(sys.argv) > 1 else "data/rainbow.sqlite3"
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    for sid, kind in SAMPLE:
        row = conn.execute(
            "SELECT title, body FROM stories WHERE id=?", (sid,)
        ).fetchone()
        if row is None:
            print(f"== {sid} [{kind}]: GONE from store, skipped")
            continue
        title, body = row
        stored = conn.execute(
            "SELECT timeline FROM story_summaries WHERE story_id=? "
            "AND revision=(SELECT revision FROM stories WHERE id=?)",
            (sid, sid),
        ).fetchone()
        old = json.loads(stored[0]) if stored else []
        user = f"Story {sid} (revision live): {title}\n\nText:\n{body[:6000]}"
        print(f"== {sid} [{kind}]: {title[:70]}")
        print(f"   stored (@2): {len(old)} entries")
        for e in old:
            print(f"     - {e[:100]}")
        try:
            reply = chat(DEFAULT_ENDPOINT, DEFAULT_MODEL, user).strip()
        except Exception as exc:  # model unreachable: measurement stops
            print(f"   NEW: model call failed: {exc}")
            continue
        if reply == "INSUFFICIENT":
            print("   NEW (@3): INSUFFICIENT")
            continue
        try:
            start, end = reply.find("{"), reply.rfind("}")
            v = json.loads(reply[start : end + 1])
            tl = v.get("timeline")
        except Exception:
            print(f"   NEW (@3): unparseable reply: {reply[:120]}")
            continue
        if tl == "NONE" or not tl:
            print("   NEW (@3): NONE")
        else:
            print(f"   NEW (@3): {len(tl)} entries")
            for e in tl:
                print(f"     - {e[:100]}")
    conn.close()


if __name__ == "__main__":
    main()
