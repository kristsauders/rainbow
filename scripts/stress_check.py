#!/usr/bin/env python3
"""Concurrency stress for the Rainbow read path (seam stress-test).

Serves a temp home on a copy of a real corpus while N workers hammer the
read endpoints; reports the status mix, p50/p95 latency and any panic or
error lines from the server. Read-only against the source DB: it copies
first via the SQLite backup API, so a running live service is never
touched. Exit code 1 on any 5xx, connection error or server panic.

Usage:
  python3 scripts/stress_check.py <temp-home> <source-db> <port> [workers] [per-worker]

Example (against a copy of the live corpus):
  python3 scripts/stress_check.py /tmp/rb-stress ~/rainbow/data/rainbow.sqlite3 18303 16 60

The endpoints are the ones the UI actually uses: server-rendered pages
and the JSON story/trends APIs. There is no /api/feed endpoint by design
(the feed pages are the API; infinite scroll fetches /feed?page=N and
lifts the cards out), so it is not probed here.
"""
import http.client
import os
import random
import sqlite3
import subprocess
import sys
import threading
import time

TERMS = ["the", "and", "story", "world", "report", "2026", "new", "city", "game", "water"]


def main() -> int:
    if len(sys.argv) < 4:
        print(__doc__)
        return 2
    home, src_db, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
    workers = int(sys.argv[4]) if len(sys.argv) > 4 else 12
    per_worker = int(sys.argv[5]) if len(sys.argv) > 5 else 40

    os.makedirs(home, exist_ok=True)
    dst = os.path.join(home, "rainbow.sqlite3")
    if not os.path.exists(dst):
        src = sqlite3.connect(f"file:{src_db}?mode=ro", uri=True)
        out = sqlite3.connect(dst)
        src.backup(out)
        out.close()
        src.close()

    proc = subprocess.Popen(
        ["./target/debug/rainbow", "serve", f"127.0.0.1:{port}"],
        env=dict(os.environ, RAINBOW_HOME=home),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    time.sleep(1.5)
    if proc.poll() is not None:
        print("server failed to start:", proc.stderr.read().decode()[-500:])
        return 1

    conn = sqlite3.connect(f"file:{dst}?mode=ro", uri=True)
    ids = [r[0] for r in conn.execute("SELECT id FROM stories ORDER BY RANDOM() LIMIT 200")]
    conn.close()
    if not ids:
        print("corpus copy has no stories; nothing to stress")
        return 1
    random.seed(20261231)

    latencies: list[float] = []
    statuses: dict[tuple[int, str], int] = {}
    errors: list[str] = []
    lock = threading.Lock()

    def worker() -> None:
        for _ in range(per_worker):
            story = str(random.choice(ids))
            path = random.choice(
                [
                    "/feed",
                    f"/feed?page={random.randint(1, 60)}",
                    f"/story/{story}",
                    f"/api/story/{story}",
                    f"/search?q={random.choice(TERMS)}",
                    "/api/trends",
                    "/topics",
                    "/saved",
                    "/what-changed",
                ]
            )
            t0 = time.monotonic()
            try:
                c = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
                c.request("GET", path)
                r = c.getresponse()
                r.read()
                dt = (time.monotonic() - t0) * 1000
                c.close()
                with lock:
                    # group by route shape, not by story id
                    route = path.split("?")[0]
                    if route.startswith("/story/") or route.startswith("/api/story/"):
                        route = route.split("/")[0] + "/<id>" if route.startswith("/story/") else "/api/story/<id>"
                    key = (r.status, route)
                    statuses[key] = statuses.get(key, 0) + 1
                    latencies.append(dt)
                    if r.status >= 500:
                        errors.append(f"{path} -> {r.status}")
            except Exception as e:  # connection-level failure
                with lock:
                    errors.append(f"{path} -> {type(e).__name__}: {e}")

    threads = [threading.Thread(target=worker) for _ in range(workers)]
    t0 = time.monotonic()
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    wall = time.monotonic() - t0

    proc.terminate()
    try:
        err_out = proc.stderr.read().decode()
    except Exception:
        err_out = ""

    def pct(p: float) -> float:
        if not latencies:
            return 0.0
        xs = sorted(latencies)
        return xs[min(len(xs) - 1, int(len(xs) * p))]

    n = sum(statuses.values())
    print(f"requests: {n} in {wall:.1f}s ({n / wall:.0f}/s) workers={workers}")
    print("statuses:")
    for (status, route), count in sorted(statuses.items(), key=lambda kv: (-kv[1])):
        print(f"  {status} {route}: {count}")
    print(f"p50: {pct(0.5):.1f} ms  p95: {pct(0.95):.1f} ms  max: {max(latencies):.1f} ms")
    print(f"errors: {len(errors)}")
    for e in errors[:10]:
        print("  ", e)
    panic = [l for l in err_out.splitlines() if "panic" in l.lower() or "error" in l.lower()]
    print(f"server stderr panic/error lines: {len(panic)}")
    for l in panic[:5]:
        print("  ", l[:200])
    return 1 if errors or panic else 0


if __name__ == "__main__":
    sys.exit(main())