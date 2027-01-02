#!/usr/bin/env python3
"""Evaluation: C05 cloud gist call (efficiency, budgets, retries, usage).

Measures how the summary@3 gist prompt behaves on a small fictional
fixture corpus under the C05 call shape (config-driven max_tokens and
temperature, price-sorted providers with data_collection deny, the input
char cap, bounded retries), against the extractive baseline the cloud
build falls back to.

Two modes:

  fixture (default)  offline input preparation + extractive baseline
                     table. Mirrors the C05 input shaping (boilerplate
                     strips, input_max_chars cap, thin-input skip) and
                     shows what the extractive fallback would return.
                     No API, no network.

  --live             one call per fixture against OpenRouter with the
                     owner's token from the OPENROUTER_API_KEY env var
                     (never an argument, never printed). Bounded by
                     --max-calls and --max-spend-usd. Prints tokens,
                     cost, latency and simple quality checks per story.
                     Never writes files and never commits output.

Usage:
    python3 scripts/eval_cloud_gist.py               # fixture mode
    python3 scripts/eval_cloud_gist.py --live        # bounded live eval
    python3 scripts/eval_cloud_gist.py --live --max-calls 4 --max-spend-usd 0.10

Exit code 0 on a completed measurement; 2 when --live lacks a key.
"""

import argparse
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

# Mirrors summary@3 in crates/rainbow-llm/src/lib.rs. Keep in sync.
SYSTEM = """Write a short factual summary (2-4 sentences) of the supplied story text. State only facts present in the text: no opinions, no speculation, no added context. Then decide whether a timeline genuinely helps: add one ONLY if the piece reports a real sequence of two or more distinct dated developments - an unfolding event (including its schedule of upcoming dates), a multi-stage process, or a dated chronology - where the ordered list adds real clarity. A piece that reports today's news inside an ongoing event and also gives that event's dated schedule or history qualifies. Do NOT add a timeline for a single announcement, a one-off event, an opinion, essay, review or list, or any piece with fewer than two distinct dated developments; in those cases set "timeline" to "NONE". When you do add one: 2-5 short entries, each a date (as written in the text) followed by one factual line; every entry must add new information, and no two entries may state the same fact with different wording or dates. Every date, number and name in a timeline entry must appear verbatim in the text. Reply with JSON only: {"summary": "...", "timeline": ["..."]} or {"summary": "...", "timeline": "NONE"}. If the text is too thin to summarize faithfully, reply with exactly INSUFFICIENT."""

# The C05 call shape (cloud-plan.md section 6). C19 live-verified the
# default slug against the OpenRouter model list on 2027-01-01 and ran
# the bounded eval (see docs/decisions.md); --model overrides it to
# compare a cheaper fallback candidate on the same fixture set. The
# unit prices below are conservative estimates used only to bound spend
# when a provider reply omits usage cost.
ENDPOINT = "https://openrouter.ai/api/v1"
MODEL = "deepseek/deepseek-v4.1-flash"
TEMPERATURE = 0.2
MAX_TOKENS = 2048
INPUT_MAX_CHARS = 6000
THIN_FLOOR = 160
PROVIDER = {"sort": "price", "data_collection": "deny", "allow_fallbacks": True}
EST_PROMPT_USD_PER_1K = 0.0004
EST_COMPLETION_USD_PER_1K = 0.0012

# ---- Fictional fixture corpus (synthetic; no real articles) ----
# The repo's seeded fixture bodies are all under the 160-char summary
# floor, so this eval carries its own short fictional corpus. Each case
# exercises one C05 input-shaping or contract behaviour.

_LONG_PROSE = (
    "Researchers describe a fresh analysis of archived lunar samples, "
    "and what the new look at the samples could still teach about the "
    "early solar system. "
)

FIXTURES = [
    {
        "name": "normal",
        "case": "single announcement",
        "expect_timeline": "NONE",
        "title": "City opens new all-electric ferry route across the harbour",
        "body": (
            "The harbour authority opened a new all-electric ferry route "
            "on Monday, connecting the east dock with the old town in "
            "eleven minutes. The vessel charges at the dock between "
            "sailings and carries up to 120 passengers. Authority "
            "officials said the route is intended to cut short trips "
            "around the harbour and reduce noise at the quayside. The "
            "first week of crossings is free, after which a single ticket "
            "costs the same as a bus ride. A second route to the northern "
            "piers is planned for next spring, pending navigation surveys."
        ),
    },
    {
        "name": "boilerplate",
        "case": "trailing publisher credit stripped",
        "expect_timeline": "NONE",
        "title": "Observatory reports water ice signature in fresh imagery",
        "body": (
            "The observatory reported a water ice signature in fresh "
            "imagery of a permanently shadowed crater, confirming "
            "earlier orbital readings. The team plans follow-up "
            "observations with the ground array later this year to "
            "estimate the depth of the deposit. Instrument scientists "
            "said the finding narrows the landing-site shortlist for the "
            "next robotic mission. The post Observatory reports water ice "
            "signature in fresh imagery appeared first on Example Site. "
            "Source: Example Site https://example.com/feed"
        ),
    },
    {
        "name": "long",
        "case": "over the input cap",
        "expect_timeline": "NONE",
        "title": "Archive project completes digitisation of regional press",
        "body": (
            "The archive project completed digitisation of the regional "
            "press, adding 1.2 million pages from 40 local titles. "
            + _LONG_PROSE * 60
        ),
    },
    {
        "name": "thin",
        "case": "under the thin floor, skipped",
        "expect_timeline": "SKIP",
        "title": "Notice",
        "body": "A fictional fixture notice with too little text to summarize.",
    },
    {
        "name": "dated",
        "case": "multi-stage dated sequence",
        "expect_timeline": "ENTRIES",
        "title": "Bridge reopening follows staged inspection programme",
        "body": (
            "The bridge reopening follows a staged inspection programme "
            "that began on 3 March, when engineers closed the east span "
            "for sonar surveys. On 18 March the survey found corrosion "
            "on two hangers, and replacement work started on 2 April. "
            "Crews completed the hanger replacement on 21 April and "
            "reopened the east span to pedestrians on 28 April. The "
            "full reopening to traffic is scheduled for 12 May after "
            "load testing. Engineers said the programme will repeat "
            "every five years, with the next inspection due in 2032."
        ),
    },
    {
        "name": "roundup",
        "case": "list piece, timeline stays NONE",
        "expect_timeline": "NONE",
        "title": "Weekend listings: five gallery openings and a lantern walk",
        "body": (
            "Weekend listings include five gallery openings, a lantern "
            "walk along the river and a children's book fair. The "
            "galleries open on Saturday and Sunday, and the lantern walk "
            "starts at dusk from the north bridge. The book fair runs "
            "until Sunday afternoon with author readings each hour. "
            "Organisers said attendance was strong last weekend and "
            "expected similar crowds. Individual events do not form a "
            "single dated sequence, so the piece is a roundup."
        ),
    },
]

_CREDIT_PATTERNS = [
    re.compile(r"The post .* appeared first on [^.]*\.\s*$"),
    re.compile(r"Source: [^\n]*\s*$"),
]


def strip_boilerplate(text: str) -> str:
    """Mirror of the C05 input cleaning: drop trailing publisher credits.

    The full build also strips other boilerplate; this small mirror is
    enough for the fixture corpus and keeps the eval stdlib-only.
    """
    out = text.strip()
    changed = True
    while changed:
        changed = False
        for pat in _CREDIT_PATTERNS:
            new = pat.sub("", out).rstrip()
            if new != out:
                out = new
                changed = True
    return out


def prepare_input(fixture: dict):
    """C05 input shaping: clean, cap, thin-skip. Returns (user, meta)."""
    cleaned = strip_boilerplate(fixture["body"])
    thin = len(cleaned) < THIN_FLOOR
    capped = cleaned[:INPUT_MAX_CHARS]
    user = (
        f"{fixture['title']}\n\nText:\n{capped}"
        if not thin
        else None
    )
    meta = {
        "cleaned_chars": len(cleaned),
        "capped": len(cleaned) > INPUT_MAX_CHARS,
        "thin": thin,
        "sent_chars": len(capped),
    }
    return user, meta


def extractive_baseline(fixture: dict) -> str:
    """The offline fallback shape: first two sentences of the clean text."""
    cleaned = strip_boilerplate(fixture["body"])
    parts = re.split(r"(?<=[.!?])\s+", cleaned.strip())
    return " ".join(parts[:2])


def live_call(user: str, api_key: str, model: str, timeout: float = 120.0):
    """One OpenRouter chat completion. Returns (reply_dict, error_str)."""
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": SYSTEM},
            {"role": "user", "content": user},
        ],
        "temperature": TEMPERATURE,
        "max_tokens": MAX_TOKENS,
        "provider": PROVIDER,
    }
    req = urllib.request.Request(
        ENDPOINT.rstrip("/") + "/chat/completions",
        data=json.dumps(payload).encode(),
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
    )
    started = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            v = json.load(resp)
    except urllib.error.HTTPError as e:
        return None, f"http_{e.code}"
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        return None, f"transport:{type(e).__name__}"
    latency = time.monotonic() - started
    try:
        text = v["choices"][0]["message"]["content"]
    except (KeyError, IndexError, TypeError):
        return None, "bad_reply"
    usage = v.get("usage") or {}
    return {
        "text": text,
        "latency": latency,
        "prompt_tokens": usage.get("prompt_tokens", 0),
        "completion_tokens": usage.get("completion_tokens", 0),
        "cost": usage.get("cost"),
    }, None


def estimate_cost(result: dict) -> float:
    """Reported cost wins; otherwise the placeholder unit-price estimate."""
    if result.get("cost") is not None:
        return float(result["cost"])
    return (
        result["prompt_tokens"] / 1000.0 * EST_PROMPT_USD_PER_1K
        + result["completion_tokens"] / 1000.0 * EST_COMPLETION_USD_PER_1K
    )


def quality_checks(fixture: dict, result: dict):
    """parse_ok, sentence count, grounding heuristic, timeline contract."""
    text = (result.get("text") or "").strip()
    if not text:
        # A reasoning model can reply with null/empty content (all tokens
        # spent on reasoning). That is a quality failure, not a crash.
        return {"parse_ok": False, "sentences": 0, "grounded": False,
                "timeline_ok": False, "note": "empty content"}
    if text == "INSUFFICIENT":
        return {"parse_ok": True, "sentences": 0, "grounded": True,
                "timeline_ok": False, "note": "INSUFFICIENT"}
    try:
        v = json.loads(text)
        summary = v.get("summary", "")
        timeline = v.get("timeline")
    except json.JSONDecodeError:
        return {"parse_ok": False, "sentences": 0, "grounded": False,
                "timeline_ok": False, "note": "unparseable"}
    sentences = [s for s in re.split(r"(?<=[.!?])\s+", summary.strip()) if s]
    # Grounding: numbers and capitalised words in the summary must appear
    # in the source (title + cleaned body).
    source = fixture["title"] + " " + strip_boilerplate(fixture["body"])
    numbers = re.findall(r"\b\d[\d.,]*\b", summary)
    caps = re.findall(r"\b[A-Z][a-z]{3,}\b", summary)
    grounded = all(n in source for n in numbers) and all(
        w in source for w in caps
    )
    expect = fixture["expect_timeline"]
    if expect == "NONE":
        timeline_ok = timeline == "NONE"
    elif expect == "ENTRIES":
        timeline_ok = isinstance(timeline, list) and len(timeline) >= 2
    else:
        timeline_ok = True
    return {
        "parse_ok": isinstance(summary, str) and bool(summary),
        "sentences": len(sentences),
        "grounded": grounded,
        "timeline_ok": timeline_ok,
        "note": "",
    }


def print_table(headers, rows):
    widths = [max(len(h), *(len(str(r[i])) for r in rows)) for i, h in enumerate(headers)] if rows else [len(h) for h in headers]
    line = "  ".join(h.ljust(w) for h, w in zip(headers, widths))
    print(line)
    print("  ".join("-" * w for w in widths))
    for r in rows:
        print("  ".join(str(c).ljust(w) for c, w in zip(r, widths)))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--live", action="store_true",
                    help="call OpenRouter (needs OPENROUTER_API_KEY in env)")
    ap.add_argument("--model", default=MODEL,
                    help="OpenRouter model slug for the live eval "
                         "(default: the pinned summary model)")
    ap.add_argument("--max-calls", type=int, default=6,
                    help="cap on live calls (default 6)")
    ap.add_argument("--max-spend-usd", type=float, default=0.25,
                    help="cap on live spend in USD (default 0.25)")
    args = ap.parse_args()
    model = args.model

    api_key = None
    if args.live:
        api_key = os.environ.get("OPENROUTER_API_KEY")
        if not api_key:
            print("eval: --live needs OPENROUTER_API_KEY in the environment "
                  "(never pass it as an argument)", file=sys.stderr)
            return 2

    # ---- Fixture mode: offline input prep + extractive baseline ----
    rows = []
    skipped = []
    for fx in FIXTURES:
        user, meta = prepare_input(fx)
        if meta["thin"]:
            skipped.append(fx["name"])
            rows.append([fx["name"], fx["case"], meta["cleaned_chars"],
                         "-", "skip (thin)", extractive_baseline(fx)[:60]])
            continue
        rows.append([
            fx["name"], fx["case"], meta["cleaned_chars"],
            "cap" if meta["capped"] else "-",
            "ready", extractive_baseline(fx)[:60],
        ])
    print("== fixture mode (offline): C05 input prep + extractive baseline ==")
    print_table(["fixture", "case", "cleaned", "cap", "state", "baseline (first 60)"], rows)
    if skipped:
        print(f"thin-skipped (no model spend): {', '.join(skipped)}")

    if not args.live:
        print("\nfixture mode only; pass --live for the bounded live eval "
              "(OPENROUTER_API_KEY required).")
        return 0

    # ---- Live mode: bounded calls, tokens/cost/latency/quality ----
    print(f"\n== live mode: {model} via {ENDPOINT} (bounded) ==")
    live_rows = []
    calls = 0
    spend = 0.0
    for fx in FIXTURES:
        user, meta = prepare_input(fx)
        if meta["thin"]:
            continue
        if calls >= args.max_calls or spend >= args.max_spend_usd:
            live_rows.append([fx["name"], "-", "-", "-", "-", "-", "-",
                              f"budget stop (calls={calls}, spend={spend:.4f})"])
            continue
        result, err = live_call(user, api_key, model)
        calls += 1
        if err:
            live_rows.append([fx["name"], "ERR", "-", "-", "-", "-", "-", err])
            continue
        cost = estimate_cost(result)
        estimated = result.get("cost") is None
        spend += cost
        q = quality_checks(fx, result)
        live_rows.append([
            fx["name"],
            f"{result['latency']:.1f}s",
            result["prompt_tokens"],
            result["completion_tokens"],
            f"{cost:.4f}{'*' if estimated else ''}",
            "ok" if q["parse_ok"] else "FAIL",
            f"{q['sentences']}s {'+' if q['grounded'] else '-'}g "
            f"{'+' if q['timeline_ok'] else '-'}t",
            q["note"],
        ])
    print_table(["fixture", "latency", "prompt", "compl", "cost_usd",
                 "parse", "quality", "note"], live_rows)
    print(f"\nmodel={model} calls={calls} spend_usd={spend:.4f} "
          f"(caps: {args.max_calls} calls, {args.max_spend_usd:.2f} USD; "
          "* = unit-price estimate where the provider reply omitted usage "
          "cost)")
    print("No files written; this output is a measurement, not a gate.")
    return 0


if __name__ == "__main__":
    sys.exit(main())