#!/usr/bin/env python3
"""R00: end-to-end local release receipt.

Runs the honest gate set (fmt, clippy, tests, build registry, clean
smoke) and records provider/browser gaps separately instead of
claiming them. Writes docs/build/release-receipt.md and .json.
"""
import json
import os
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GATES = [
    ("fmt", ["cargo", "fmt", "--all", "--check"]),
    ("clippy", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
    ("test", ["cargo", "test", "--workspace"]),
    ("build-registry", ["python3", "scripts/validate_build.py"]),
    ("clean-smoke", ["sh", "scripts/smoke_clean.sh", "8283"]),
]


def run(cmd):
    env = dict(os.environ, PATH=f"{Path.home()}/.cargo/bin:" + os.environ.get("PATH", ""))
    proc = subprocess.run(cmd, cwd=ROOT, env=env, capture_output=True, text=True, timeout=600)
    return proc.returncode, (proc.stdout + proc.stderr).strip().splitlines()[-1:] or [""]


def main():
    results = {}
    for name, cmd in GATES:
        code, tail = run(cmd)
        results[name] = {"ok": code == 0, "exit": code, "last_line": tail[0][:200]}
        print(f"{name}: {'ok' if code == 0 else 'FAIL'} ({code})")
    # Provider readiness is reported, not assumed: no llama-swap contact.
    validate = run(["./target/release/rainbow", "validate"])
    gaps = [
        "live model providers not exercised (local release uses extractive fallback)",
        "browser/screenshot and real-phone checks not yet run",
        "real embedding provider not configured (hashed CPU fallback in use)",
        "HTTPS/LAN pairing and licensed video playback not yet exercised end to end",
    ]
    receipt = {
        "generated": datetime.now(timezone.utc).isoformat(),
        "gates": results,
        "all_gates_ok": all(v["ok"] for v in results.values()),
        "validate_exit": validate[0],
        "gaps": gaps,
    }
    out = ROOT / "docs/build"
    (out / "release-receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    md = ["# Release receipt", "", f"Generated: {receipt['generated']}", "",
          "| Gate | Result | Exit |", "|---|---|---|"]
    for name, v in results.items():
        md.append(f"| {name} | {'ok' if v['ok'] else 'FAIL'} | {v['exit']} |")
    md += ["", "## Gaps (separately marked, not blockers for the local release)"]
    md += [f"- {g}" for g in gaps]
    md.append("")
    (out / "release-receipt.md").write_text("\n".join(md))
    return 0 if receipt["all_gates_ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
