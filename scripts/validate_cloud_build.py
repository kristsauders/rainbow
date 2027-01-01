#!/usr/bin/env python3
"""Validate the cloud build registry (docs/build/cloud-work.md + cloud-status.tsv).

Checks:
- every `### C<NN> — ` heading in cloud-work.md has a tracker row and vice versa
- tracker ids are unique
- status is one of queued|doing|done|blocked
- done rows carry evidence
- prerequisites exist and form no cycle

Usage:
  python3 scripts/validate_cloud_build.py            # validate the real registry
  python3 scripts/validate_cloud_build.py --self-test  # mutation tests in a temp dir
"""
import csv
import re
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
WORK_DOC = REPO / "docs/build/cloud-work.md"
STATUS_TSV = REPO / "docs/build/cloud-status.tsv"

VALID_STATUSES = {"queued", "doing", "done", "blocked"}


def validate(work_text: str, tsv_text: str) -> int:
    rows = list(csv.DictReader(tsv_text.splitlines(), delimiter="\t"))
    ids = [r["id"] for r in rows]
    assert len(ids) == len(set(ids)), "duplicate ids"
    headings = set(re.findall(r"^### ([A-Z]\d\d) — ", work_text, re.M))
    assert set(ids) == headings, f"doc/tracker mismatch {set(ids) ^ headings}"
    deps = {r["id"]: set(r["prerequisites"].split(",")) - {"-"} for r in rows}
    assert all(d <= set(ids) for d in deps.values()), "unknown prerequisite"
    for r in rows:
        assert r["status"] in VALID_STATUSES, f"{r['id']}: bad status {r['status']!r}"
        if r["status"] == "done":
            assert r["evidence"] not in ("", "-"), f"{r['id']} done without evidence"
    seen: set = set()
    while len(seen) < len(ids):
        nxt = seen | {k for k, v in deps.items() if v <= seen}
        assert nxt != seen, "cycle"
        seen = nxt
    return len(rows)


def self_test() -> None:
    good_work = "### C00 — a\n### C01 — b\n"
    good_tsv = "id\tprerequisites\tstatus\tclaim\tevidence\nC00\t-\tqueued\t-\t-\nC01\tC00\tqueued\t-\t-\n"
    assert validate(good_work, good_tsv) == 2, "baseline must pass"
    cases = [
        ("duplicate id", good_work, good_tsv + "C01\tC00\tqueued\t-\t-\n"),
        ("missing card", good_work, "id\tprerequisites\tstatus\tclaim\tevidence\nC00\t-\tqueued\t-\t-\n"),
        ("unknown prerequisite", good_work, good_tsv.replace("C01\tC00", "C01\tC99")),
        ("done without evidence", good_work, good_tsv.replace("C00\t-\tqueued\t-\t-", "C00\t-\tdone\t-\t-")),
        ("bad status", good_work, good_tsv.replace("queued", "pending", 1)),
        ("cycle", "### C00 — a\n### C01 — b\n", "id\tprerequisites\tstatus\tclaim\tevidence\nC00\tC01\tqueued\t-\t-\nC01\tC00\tqueued\t-\t-\n"),
    ]
    for name, work, tsv in cases:
        try:
            validate(work, tsv)
        except AssertionError:
            continue
        raise SystemExit(f"self-test failed: {name} was accepted")
    print("cloud registry self-test ok: 6 mutations rejected")


def main() -> None:
    if "--self-test" in sys.argv:
        self_test()
        return
    n = validate(WORK_DOC.read_text(), STATUS_TSV.read_text())
    print(f"cloud build registry ok: {n} packets")


if __name__ == "__main__":
    main()