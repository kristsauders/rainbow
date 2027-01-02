#!/usr/bin/env python3
"""C21 bounded load test for the cloud origin (loopback only, never a
third-party host).

Threads hammer the public read surface with a fixed request budget
(default mode) or a paced duration (soak mode, run by
cloud_perf_check.sh only under --soak). Every request carries a distinct
X-Forwarded-For entry from a TEST-NET-3 pool (203.0.113.0/24, reserved
for documentation), so the origin's per-client token buckets (C09) see
distinct visitors and never throttle the run: the limiter stays fully
on, exactly as the production topology intends (trust_forwarded_for on,
origin reachable only through the edge). The pool is fake and local -
no packet leaves the box.

Bounded by construction: a fixed request count, or a fixed duration.
The worker count stays under the server's MAX_CONNECTIONS (64).

Usage:
  python3 scripts/cloud_perf_load.py --port P [--requests 3000]
      [--clients 150] [--story-ids 1,2,3]
  python3 scripts/cloud_perf_load.py --port P --seconds 300 --rps 5

Prints one JSON object (request count, RPS, p50/p95/p99 latency, status
mix, errors) and exits 1 on any non-200 response or connection error.
"""
import argparse
import http.client
import itertools
import json
import random
import sys
import threading
import time

# Weighted read-surface mix (the pages a visitor actually loads; /search
# keeps its own tighter bucket and is drilled in cloud_check C09, not
# here). Story ids come from the seeded corpus.
def build_mix(story_ids):
    mix = [("/feed", 30), ("/feed?page=2", 10), ("/topics", 10), ("/about", 5)]
    mix += [(f"/story/{sid}", 5) for sid in story_ids]
    mix += [("/assets/ui.css", 5), ("/assets/ui.js", 5), ("/assets/boot.js", 3)]
    total = sum(w for _, w in mix)
    return mix, total


class Loader:
    def __init__(self, port, clients, mix, mix_total):
        self.port = port
        self.clients = clients
        self.mix = mix
        self.mix_total = mix_total
        self.latencies = []
        self.statuses = {}
        self.errors = []
        self.lock = threading.Lock()
        self.stop = threading.Event()
        self.deadline = None
        self.interval = None  # soak mode: seconds between requests per worker

    def pick(self, rnd):
        r = rnd.random() * self.mix_total
        acc = 0
        for path, weight in self.mix:
            acc += weight
            if r <= acc:
                return path
        return self.mix[-1][0]

    def run_one(self, client_ip):
        path = self.pick(random)
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        t0 = time.perf_counter()
        try:
            conn.request(
                "GET",
                path,
                headers={
                    "X-Forwarded-For": client_ip,
                    "User-Agent": "rainbow-c21-load/1.0",
                },
            )
            resp = conn.getresponse()
            resp.read()
            ms = (time.perf_counter() - t0) * 1000
            with self.lock:
                self.latencies.append(ms)
                self.statuses[resp.status] = self.statuses.get(resp.status, 0) + 1
                if resp.status != 200:
                    self.errors.append(f"{path} -> {resp.status}")
        except Exception as e:  # connection refused/reset/timeout are findings
            with self.lock:
                self.errors.append(f"{path} -> {type(e).__name__}")
        finally:
            conn.close()

    def worker(self, indices):
        for i in indices:
            if self.stop.is_set():
                return
            if self.deadline is not None and time.perf_counter() > self.deadline:
                return
            # Round-robin over the fake visitor pool: every XFF entry gets
            # an even share, so no per-client bucket ever drains.
            self.run_one(f"203.0.113.{(i % self.clients) + 1}")
            if self.interval is not None:
                # Pace per worker; the aggregate is workers/interval rps.
                self.stop.wait(self.interval)

    def run_fixed(self, total, workers):
        # Split the bounded request budget across the worker threads; the
        # request index (not the thread) picks the fake visitor.
        chunks = [range(w, total, workers) for w in range(workers)]
        threads = []
        for w, chunk in enumerate(chunks):
            t = threading.Thread(target=self.worker, args=(chunk,), daemon=True)
            t.start()
            threads.append(t)
        for t in threads:
            t.join()

    def run_duration(self, seconds, rps, workers):
        self.deadline = time.perf_counter() + seconds
        self.interval = workers / max(rps, 0.1)
        counter = itertools.count()
        threads = []
        for w in range(workers):
            t = threading.Thread(
                target=self.duration_worker, args=(next(counter),), daemon=True
            )
            t.start()
            threads.append(t)
        for t in threads:
            t.join(timeout=seconds + 30)
        self.stop.set()

    def duration_worker(self, start):
        i = start
        while not self.stop.is_set():
            if self.deadline is not None and time.perf_counter() > self.deadline:
                return
            self.run_one(f"203.0.113.{(i % self.clients) + 1}")
            i += 1
            self.stop.wait(self.interval)


def percentile(sorted_ms, q):
    if not sorted_ms:
        return None
    idx = min(len(sorted_ms) - 1, int(len(sorted_ms) * q))
    return round(sorted_ms[idx], 2)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--clients", type=int, default=150, help="fake XFF visitor count")
    ap.add_argument("--requests", type=int, default=3000, help="fixed-mode total request budget")
    ap.add_argument("--story-ids", default="1,2,3,4,5,6,7,8,9,10,11")
    ap.add_argument("--seconds", type=int, default=0, help="soak mode duration")
    ap.add_argument("--rps", type=float, default=0, help="soak mode target rate")
    ap.add_argument("--workers", type=int, default=32)
    args = ap.parse_args()

    if args.workers > 64:
        print("load: workers must stay under the server's MAX_CONNECTIONS (64)")
        return 2
    story_ids = [int(s) for s in args.story_ids.split(",") if s.strip()]
    mix, mix_total = build_mix(story_ids)

    loader = Loader(args.port, args.clients, mix, mix_total)
    t0 = time.perf_counter()
    if args.seconds:
        loader.run_duration(args.seconds, args.rps or 5.0, args.workers)
        mode = f"{args.seconds}s @ ~{args.rps or 5.0} rps"
    else:
        loader.run_fixed(args.requests, args.workers)
        mode = f"{args.requests} requests over {args.clients} fake visitors"
    elapsed = time.perf_counter() - t0

    lat = sorted(loader.latencies)
    out = {
        "mode": mode,
        "requests": len(lat),
        "seconds": round(elapsed, 2),
        "rps": round(len(lat) / elapsed, 1) if elapsed > 0 else None,
        "p50_ms": percentile(lat, 0.50),
        "p95_ms": percentile(lat, 0.95),
        "p99_ms": percentile(lat, 0.99),
        "statuses": loader.statuses,
        "errors": loader.errors[:10],
        "error_count": len(loader.errors),
    }
    print(json.dumps(out))
    if loader.errors:
        print(f"load: {len(loader.errors)} error(s): {loader.errors[:5]}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())