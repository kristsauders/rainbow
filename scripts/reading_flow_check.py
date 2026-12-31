#!/usr/bin/env python3
"""Browser check for the reading flow: infinite scroll, seen tracking, fresh
head ranking, and light/dark desktop/mobile screenshots.

Usage: python3 scripts/reading_flow_check.py
Env: RAINBOW_BIN (default target/release/rainbow then target/debug/rainbow),
     RAINBOW_CHECK_OUT (default /tmp/opencode/reading-flow).
Skips cleanly (exit 0) when Chrome or the Python websockets package is absent.
Uses a throwaway temp home and seeded stories; never touches live data.
"""
import asyncio
import base64
import json
import os
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request

try:
    import websockets
except ImportError:
    print("skip: python websockets package not installed")
    sys.exit(0)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CHROME = shutil.which("google-chrome") or shutil.which("chromium") or shutil.which("chromium-browser")
if not CHROME:
    print("skip: Chrome/Chromium not on PATH")
    sys.exit(0)
BIN = os.environ.get("RAINBOW_BIN") or next(
    (p for p in (os.path.join(ROOT, "target/release/rainbow"), os.path.join(ROOT, "target/debug/rainbow")) if os.path.isfile(p)),
    None,
)
if not BIN:
    print("skip: rainbow binary not built (cargo build --release or cargo build)")
    sys.exit(0)
OUT = os.environ.get("RAINBOW_CHECK_OUT", "/tmp/opencode/reading-flow")


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def wait_http(url, timeout=15):
    end = time.time() + timeout
    while time.time() < end:
        try:
            with urllib.request.urlopen(url, timeout=1) as r:
                return r.read()
        except Exception:
            time.sleep(0.05)
    raise RuntimeError("timeout waiting for " + url)


class CDP:
    def __init__(self, ws):
        self.ws = ws
        self.i = 0

    async def send(self, method, params=None):
        self.i += 1
        await self.ws.send(json.dumps({"id": self.i, "method": method, "params": params or {}}))
        while True:
            msg = json.loads(await self.ws.recv())
            if msg.get("id") == self.i:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg.get("result", {})

    async def ev(self, expr):
        r = await self.send("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
        if "exceptionDetails" in r:
            raise RuntimeError(r["exceptionDetails"])
        return r.get("result", {}).get("value")

    async def wait_load(self, timeout=10):
        end = time.time() + timeout
        while time.time() < end:
            if await self.ev("document.readyState==='complete'"):
                await asyncio.sleep(0.15)
                return
            await asyncio.sleep(0.05)
        raise AssertionError("page did not load")


async def poll(cdp, expr, timeout=10, pred=lambda v: bool(v)):
    end = time.time() + timeout
    last = None
    while time.time() < end:
        last = await cdp.ev(expr)
        if pred(last):
            return last
        await asyncio.sleep(0.08)
    raise AssertionError(f"poll timeout {expr}: last={last!r}")


async def main():
    os.makedirs(OUT, exist_ok=True)
    home = tempfile.mkdtemp(prefix="rainbow-reading-check-")
    ud = tempfile.mkdtemp(prefix="rainbow-reading-chrome-")
    env = dict(os.environ, RAINBOW_HOME=home, RAINBOW_SCHEDULER_ENABLED="false")
    subprocess.run([BIN, "init"], env=env, check=True, capture_output=True)
    db = os.path.join(home, "rainbow.sqlite3")
    conn = sqlite3.connect(db)
    # T57: spread stories across local days (published ~1 day apart) so the
    # feed carries day dividers and infinite scroll can be checked for them.
    for i in range(55):
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) "
            "VALUES(?,?,?,?,?,?,?,?,0)",
            (
                f"https://check.example/reading/{i}",
                f"Item{i}alpha Item{i}beta Item{i}gamma Item{i}delta",
                f"Short summary for reading flow story {i}, Item{i}alpha.",
                f"Body text long enough for a feed card in the reading flow check, story {i}, Item{i}delta.",
                f"Check Wire {i % 5}",
                "world",
                5000 + i * 100000,
                20,
            ),
        )
    conn.commit()
    conn.close()
    port, dport = free_port(), free_port()
    srv = subprocess.Popen([BIN, "serve", f"127.0.0.1:{port}"], env=env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    chrome = None
    try:
        wait_http(f"http://127.0.0.1:{port}/healthz")
        chrome = subprocess.Popen([
            CHROME, "--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage",
            f"--remote-debugging-port={dport}", f"--user-data-dir={ud}", "--window-size=1280,900", "about:blank",
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        wait_http(f"http://127.0.0.1:{dport}/json/version")
        targets = json.loads(wait_http(f"http://127.0.0.1:{dport}/json/list"))
        page = next(t for t in targets if t.get("type") == "page")
        async with websockets.connect(page["webSocketDebuggerUrl"], max_size=30_000_000) as ws:
            cdp = CDP(ws)
            await cdp.send("Page.enable")
            await cdp.send("Runtime.enable")
            await cdp.send("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/feed"})
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            first_ids = await cdp.ev("JSON.stringify([].slice.call(document.querySelectorAll('main .card')).map(function(c){return parseInt(c.getAttribute('data-id')||c.id.replace('story-',''),10);}))")
            first_ids = json.loads(first_ids)
            initial_count = len(first_ids)
            first_id = first_ids[0]

            async def shot(name):
                r = await cdp.send("Page.captureScreenshot", {"format": "png", "fromSurface": True})
                p = os.path.join(OUT, name + ".png")
                with open(p, "wb") as f:
                    f.write(base64.b64decode(r["data"]))
                return p

            await cdp.ev("window.scrollTo(0,0)")
            await asyncio.sleep(0.2)
            shots = [await shot("desktop-light")]
            markers_before = await cdp.ev("document.querySelectorAll('main .day-marker').length")

            # Infinite scroll: scroll to the bottom until page 2+ appends.
            for _ in range(12):
                await cdp.ev("window.scrollTo(0, document.documentElement.scrollHeight)")
                await asyncio.sleep(0.35)
                n = await cdp.ev("document.querySelectorAll('main .card').length")
                if n >= initial_count + 15:
                    break
            all_ids = await cdp.ev("JSON.stringify([].slice.call(document.querySelectorAll('main .card')).map(function(c){return parseInt(c.getAttribute('data-id')||c.id.replace('story-',''),10);}))")
            all_ids = json.loads(all_ids)
            markers_after = await cdp.ev("document.querySelectorAll('main .day-marker').length")
            assert len(all_ids) > initial_count, f"page 2+ did not append: {len(all_ids)} vs {initial_count}"
            assert markers_after > markers_before, f"day markers did not grow across infinite scroll: {markers_after} vs {markers_before}"
            assert len(all_ids) == len(set(all_ids)), "duplicate story ids after infinite scroll"
            loc = await cdp.ev("location.pathname")
            assert loc == "/feed", f"infinite scroll navigated away: {loc}"
            assert await cdp.ev("history.length") == 2, "infinite scroll must not push history entries"

            # Visible cards POST /api/seen.
            deadline = time.time() + 6
            seen_ids = []
            while time.time() < deadline:
                c = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=2)
                seen_ids = [r[0] for r in c.execute("SELECT story_id FROM seen")]
                c.close()
                if seen_ids:
                    break
                await asyncio.sleep(0.15)
            assert seen_ids, "visible cards were not marked seen"
            assert set(seen_ids) <= set(all_ids), "seen rows contain non-feed stories"

            # Reload: seen stories rank below unseen on a fresh visit head.
            # Clear any saved reading position first so this check isolates
            # the fresh-head rotation (position restore is checked below).
            await cdp.ev("sessionStorage.removeItem('rainbow-feed-pos')")
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/feed"})
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            reloaded_ids = json.loads(await cdp.ev("JSON.stringify([].slice.call(document.querySelectorAll('main .card')).map(function(c){return parseInt(c.getAttribute('data-id')||c.id.replace('story-',''),10);}))"))
            seen = set(seen_ids)
            assert reloaded_ids[0] not in seen, "seen story still leads the fresh head"
            assert reloaded_ids[0] != first_id, "reload head did not rotate after seen marks"
            assert any(i not in seen for i in reloaded_ids), "all reloaded cards seen"

            await cdp.ev("window.scrollTo(0,0)")
            await asyncio.sleep(0.2)
            shots.append(await shot("desktop-light-reloaded"))
            await cdp.ev("localStorage.setItem('rainbow-theme','dark')")
            await cdp.send("Page.reload")
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            shots.append(await shot("desktop-dark"))
            await cdp.send("Emulation.setDeviceMetricsOverride", {"width": 390, "height": 844, "deviceScaleFactor": 2, "mobile": True})
            await asyncio.sleep(0.2)
            shots.append(await shot("mobile-dark"))
            await cdp.ev("localStorage.setItem('rainbow-theme','light')")
            await cdp.send("Page.reload")
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            shots.append(await shot("mobile-light"))

            # G17: reading position restore. Load deep pages, put a known
            # story at the top of the viewport, reload, and assert the same
            # story is visible again (position restored, not reset to top).
            await cdp.send("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/feed"})
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            for _ in range(8):
                await cdp.ev("window.scrollTo(0, document.documentElement.scrollHeight)")
                await asyncio.sleep(0.3)
                if await cdp.ev("document.querySelectorAll('main .card').length") >= 40:
                    break
            target = await cdp.ev("[].slice.call(document.querySelectorAll('main .card')).map(function(c){return c.getAttribute('data-id');})[25]")
            # Instant scrolling so the setup jump settles before we sample it.
            await cdp.ev("document.documentElement.style.scrollBehavior='auto'")
            await cdp.ev("(function(){var el=document.querySelector('.card[data-id=\"'+%s+'\"]');if(el)el.scrollIntoView({block:'start',behavior:'instant'});})()" % json.dumps(target))
            await cdp.ev("window.dispatchEvent(new Event('scroll'))")
            await asyncio.sleep(0.3)
            pos = await cdp.ev("sessionStorage.getItem('rainbow-feed-pos')")
            assert pos == target, f"saved position {pos!r} != target {target!r}"
            await cdp.send("Page.reload")
            await cdp.wait_load()
            # Position restore appends pages until the story is back, then scrolls to it.
            await poll(cdp, "(function(){return !!document.querySelector('.card[data-id=\"'+%s+'\"]');})()" % json.dumps(target), timeout=20)
            vis = await poll(
                cdp,
                "(function(){var el=document.querySelector('.card[data-id=\"'+%s+'\"]');if(!el)return false;var r=el.getBoundingClientRect();return r.top>=-8&&r.top<window.innerHeight;})()" % json.dumps(target),
                pred=bool,
                timeout=10,
            )
            assert vis, f"story {target} not visible after reload: position not restored"
            shots.append(await shot("desktop-position-restored"))

            # G30: hide without opening. Click Read on the first visible
            # card: the card leaves the page immediately, a reads row is
            # written, and a reload's fresh head no longer contains it.
            hide_id = await cdp.ev(
                "[].slice.call(document.querySelectorAll('main .card'))[0].getAttribute('data-id')"
            )
            before = await cdp.ev("document.querySelectorAll('main .card').length")
            await cdp.ev(
                "(function(){var el=document.querySelector('main .card [data-action=\"hide\"]');if(el)el.click();})()"
            )
            await poll(
                cdp,
                "document.querySelectorAll('main .card').length",
                pred=lambda n: n == before - 1,
                timeout=5,
            )
            c = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=2)
            reads = [r[0] for r in c.execute("SELECT story_id FROM reads")]
            c.close()
            assert int(hide_id) in reads, "hide did not write a reads row"
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/feed"})
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            assert await cdp.ev(
                "(function(){return !document.querySelector('.card[data-id=\"'+%s+'\"]');})()" % json.dumps(hide_id)
            ), f"story {hide_id} still in the fresh head after hide"

            # G31: keyboard-only navigation. The first tab stop is the skip
            # link; Enter moves focus to the main landmark. Runs last
            # because fragment navigation pushes history entries.
            await cdp.ev("document.querySelector('a.skip').focus()")
            assert await cdp.ev("document.activeElement.classList.contains('skip')"), "skip link focusable"
            for typ in ("keyDown", "keyUp"):
                await cdp.send("Input.dispatchKeyEvent", {"type": typ, "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13})
            await asyncio.sleep(0.3)
            assert await cdp.ev("location.hash") == "#main", "skip link navigates to #main"
            assert await cdp.ev("(document.activeElement||{}).id") == "main", "focus moves to main"
        print(f"reading-flow check ok: cards {initial_count} -> {len(all_ids)} after scroll, day_markers {markers_before} -> {markers_after}, seen={len(seen_ids)}, dups=0, reload old_head_seen={first_id in seen and 'yes' or 'no'}, new_head_unseen=yes, position_restore=target_visible=yes, hide=read_row+fresh_head_gone=yes, keyboard_skip_to_main=yes")
        print("screenshots: " + ", ".join(shots))
    finally:
        if chrome:
            chrome.terminate()
            try:
                chrome.wait(timeout=3)
            except Exception:
                chrome.kill()
        srv.terminate()
        try:
            srv.wait(timeout=3)
        except Exception:
            srv.kill()
        shutil.rmtree(home, ignore_errors=True)
        shutil.rmtree(ud, ignore_errors=True)


asyncio.run(main())
