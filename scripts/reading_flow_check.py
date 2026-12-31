#!/usr/bin/env python3
"""Browser check for the reading flow: infinite scroll, seen tracking, fresh
head ranking, light/dark desktop/mobile screenshots, (T74) the browser
JS layer: sheet open/close with Escape and focus return, the j/k/s/l/x///?
shortcuts, Ask abort on sheet close, Listen panel render/stop, theme and
layout switches preserving scroll position, and zero console errors, and
(T89) client-side speed metrics (first paint, DOMContentLoaded, JS bundle
bytes, cumulative layout shift, approximate heap) written to metrics.json.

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
        # T74: non-response messages are CDP events (console/exception/
        # log); collect them so the check can assert zero console errors.
        self.events = []

    async def send(self, method, params=None):
        self.i += 1
        await self.ws.send(json.dumps({"id": self.i, "method": method, "params": params or {}}))
        while True:
            msg = json.loads(await self.ws.recv())
            if msg.get("id") == self.i:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg.get("result", {})
            self.events.append(msg)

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


# T74: real key events through the browser input pipeline (trusted events,
# exactly what a keyboard produces), not synthetic KeyboardEvents.
KEY_VK = {
    "j": ("KeyJ", 74),
    "k": ("KeyK", 75),
    "s": ("KeyS", 83),
    "l": ("KeyL", 76),
    "x": ("KeyX", 88),
    "/": ("Slash", 191),
    "?": ("Slash", 191),
    "Escape": ("Escape", 27),
}


async def press(cdp, key, settle=0.12):
    code, vk = KEY_VK[key]
    for typ in ("keyDown", "keyUp"):
        await cdp.send(
            "Input.dispatchKeyEvent",
            {"type": typ, "key": key, "code": code, "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk},
        )
    await asyncio.sleep(settle)


# T89: cumulative-layout-shift collector, injected before every document
# loads (Page.addScriptToEvaluateOnNewDocument) so shifts during load and
# scroll are counted from the start. __rbClsObs says the observer actually
# registered; __rbCls is the CLS sum excluding recent-input shifts.
CLS_INJECT = """
window.__rbCls=0;window.__rbClsObs=false;
try{var po=new PerformanceObserver(function(list){var es=list.getEntries();for(var i=0;i<es.length;i++){if(!es[i].hadRecentInput){window.__rbCls+=es[i].value;}}});po.observe({type:'layout-shift',buffered:true});window.__rbClsObs=true;}catch(err){}
"""


async def collect_speed_metrics(cdp):
    """T89: client-side speed metrics for the current document: first
    paint, DOMContentLoaded, JS bundle bytes, cumulative layout shift, and
    approximate heap. Every field tolerates a missing browser API and comes
    back None (printed as n/a) instead of failing the check; memory falls
    back to CDP Performance.getMetrics when performance.memory is absent."""
    raw = await cdp.ev(
        "(function(){var m={firstPaint:null,domContentLoaded:null,jsBytes:0,layoutShift:null,memory:null};"
        "try{var p=performance.getEntriesByType('paint');for(var i=0;i<p.length;i++){if(p[i].name==='first-paint'){m.firstPaint=p[i].startTime;}}}catch(e){}"
        "try{var n=performance.getEntriesByType('navigation');if(n.length&&n[0].domContentLoadedEventEnd!=null){m.domContentLoaded=n[0].domContentLoadedEventEnd;}}catch(e){}"
        "try{var r=performance.getEntriesByType('resource');for(var j=0;j<r.length;j++){if(/\\.js(\\?|$)/.test(r[j].name)){m.jsBytes+=(r[j].encodedBodySize||r[j].decodedBodySize||0);}}}catch(e){}"
        "if(typeof window.__rbCls==='number'&&window.__rbClsObs===true){m.layoutShift=window.__rbCls;}"
        "try{if(performance.memory&&performance.memory.usedJSHeapSize){m.memory=performance.memory.usedJSHeapSize;}}catch(e){}"
        "return JSON.stringify(m);})()"
    )
    m = json.loads(raw)
    if m.get("memory") is None:
        try:
            pm = await cdp.send("Performance.getMetrics")
            for met in pm.get("metrics", []):
                if met.get("name") in ("JsUsedHeapSize", "JSUsedHeapSize"):
                    m["memory"] = met.get("value")
        except RuntimeError:
            pass
    return m


def fmt_speed(m):
    """T89: one compact human line for the ok: output; n/a per missing API."""
    def f(v, scale=1, digits=1, unit=""):
        return "n/a" if v is None else f"{round(v * scale, digits)}{unit}"

    return (
        f"firstPaint {f(m.get('firstPaint'), unit='ms')}"
        f", dcl {f(m.get('domContentLoaded'), unit='ms')}"
        f", js {f(m.get('jsBytes'), scale=1/1024, unit='KB')}"
        f", cls {f(m.get('layoutShift'), digits=4)}"
        f", mem {f(m.get('memory'), scale=1/(1024*1024), unit='MB')}"
    )


async def main():
    os.makedirs(OUT, exist_ok=True)
    home = tempfile.mkdtemp(prefix="rainbow-reading-check-")
    ud = tempfile.mkdtemp(prefix="rainbow-reading-chrome-")
    env = dict(os.environ, RAINBOW_HOME=home, RAINBOW_SCHEDULER_ENABLED="false")
    subprocess.run([BIN, "init"], env=env, check=True, capture_output=True)
    # T83: run the check with the two-voices feature on so the computed
    # font split (serif publisher vs sans generated) can be measured.
    # T90: content_visibility on too, so the flow (position restore,
    # infinite scroll, screenshots) exercises the offscreen-draw skip.
    # T91: prefetch on, so the head prefetch link and its loadMore update
    # are exercised by the scroll and position-restore steps.
    # T92: header_autohide on, so the scroll hide/show behavior is
    # exercised by the infinite-scroll and screenshot steps.
    # T96: mobile_headlines on, so the 390px screenshots exercise the
    # natural headline wrap the owner asked for.
    with open(os.path.join(home, "config.toml"), "a") as f:
        f.write('\n[feature]\nvoices = "on"\ncontent_visibility = "on"\nprefetch = "on"\nheader_autohide = "on"\nmobile_headlines = "on"\n')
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
    # T83: give story 1 a stored gist so the story page renders a
    # system-voice paragraph to compare against the publisher headline.
    conn.execute(
        "INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,sentence_citations,created) "
        "VALUES(1,1,'A grounded gist sentence for the reading flow check.','check-extractive','[]','[]','[]',0)"
    )
    conn.commit()
    conn.close()
    port, dport = free_port(), free_port()
    srv = subprocess.Popen([BIN, "serve", f"127.0.0.1:{port}"], env=env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    chrome = None
    voices_font_split = "no"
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
            await cdp.send("Log.enable")  # T74: console + network log entries
            await cdp.send("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            # T89: the CLS collector must exist before the first document
            # paints, so it is injected for every new document up front.
            await cdp.send("Page.addScriptToEvaluateOnNewDocument", {"source": CLS_INJECT})
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/feed"})
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)
            # T89: desktop speed metrics for this fresh load (before any
            # scrolling or further navigation disturbs them).
            metrics_desktop = await collect_speed_metrics(cdp)
            # T91: page 1 carries the next-page prefetch link in the head.
            pf0 = await cdp.ev(
                "(function(){var l=document.head.querySelector('link[rel=prefetch]');return l?l.getAttribute('href'):null;})()"
            )
            assert pf0 == "/feed?page=2", f"page 1 prefetch link missing or wrong: {pf0!r}"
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
            # T92: back at the top the header is restored on its own.
            ah_up = await cdp.ev(
                "(function(){var h=document.querySelector('header');return h?h.classList.contains('rb-hidden'):null;})()"
            )
            assert ah_up is False, f"header not restored at top: {ah_up!r}"
            # T92: the shipped CSS carries the autohide rules and drops the
            # transition under prefers-reduced-motion.
            css = urllib.request.urlopen(
                f"http://127.0.0.1:{port}/assets/ui.css", timeout=5
            ).read().decode()
            assert ".rb-autohide header" in css and "prefers-reduced-motion:reduce" in css, (
                "autohide CSS or reduced-motion rule missing from the bundle"
            )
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
            # T91: after loading page 2 the prefetch link must not still
            # point at page 2 (stale); it points one page ahead or is gone
            # on the last page. The same URL may have been prefetched
            # earlier, and the data-id dedupe above proves no duplicate
            # cards resulted.
            pf1 = await cdp.ev(
                "(function(){var l=document.head.querySelector('link[rel=prefetch]');return l?l.getAttribute('href'):null;})()"
            )
            pf_page = None if pf1 is None else int(pf1.split("=")[-1])
            assert pf_page is None or pf_page >= 3, (
                f"prefetch link stale after loadMore: {pf1!r}"
            )
            # T92: at the bottom after scrolling down the sticky header is
            # hidden; keyboard focus inside it forces it back (no focus
            # trap), and scrolling up brings it back on its own.
            ah = await cdp.ev(
                "(function(){var h=document.querySelector('header');return h?h.classList.contains('rb-hidden'):null;})()"
            )
            assert ah is True, f"header not hidden while scrolled down: {ah!r}"
            await cdp.ev(
                "(function(){var h=document.querySelector('header');var a=h.querySelector('a');a.focus();return 1;})()"
            )
            # let the .18s transition settle before reading the transform
            await asyncio.sleep(0.35)
            ah_focus = await cdp.ev(
                "(function(){var h=document.querySelector('header');var t=getComputedStyle(h).transform;var a=h.querySelector('a');a.blur();return t;})()"
            )
            assert ah_focus in ("none", "matrix(1, 0, 0, 1, 0, 0)"), (
                f"focused header not forced visible: {ah_focus!r}"
            )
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
            # T89: mobile speed metrics for this fresh load under the
            # 390x844 emulation (the reload reset the CLS collector too).
            metrics_mobile = await collect_speed_metrics(cdp)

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

            # ---- T74: browser-JS e2e coverage ------------------------------
            # All of the following run on the live /feed document with real
            # key events, checking the page's own handlers (sheet, shortcuts,
            # ask abort, listen panel, theme/layout switches) end to end.

            # T74: the sheet opens over the feed as an aria-modal dialog that
            # takes focus and locks the body, and Escape closes it: sheet
            # gone, body unlocked, URL back on /feed, focus returned to the
            # opener link.
            opener_id = await cdp.ev(
                "[].slice.call(document.querySelectorAll('main .card'))[0].getAttribute('data-id')"
            )
            await cdp.ev(
                "(function(){var a=document.querySelectorAll('main .card')[0].querySelector('h2 a');if(a)a.click();})()"
            )
            await poll(cdp, "!!document.getElementById('sheet')", timeout=5)
            assert await cdp.ev(
                "(function(){var s=document.getElementById('sheet');return s.getAttribute('role')==='dialog'&&s.getAttribute('aria-modal')==='true';})()"
            ), "sheet is not an aria-modal dialog"
            assert await cdp.ev(
                "(function(){var s=document.getElementById('sheet');var c=s.querySelector('.close');return !!(c&&document.activeElement===c);})()"
            ), "sheet open did not focus the close button"
            assert await cdp.ev("document.body.style.overflow") == "hidden", "sheet open did not lock the body"
            assert (
                await cdp.ev("location.pathname")
            ) == "/story/" + opener_id, "sheet open did not push the story URL"
            assert await cdp.ev(
                "(function(){return !!(history.state&&String(history.state.sheet)=== %s);})()" % json.dumps(opener_id)
            ), "sheet pushState did not carry the story id"
            await press(cdp, "Escape")
            await poll(cdp, "!document.getElementById('sheet')", timeout=5)
            assert await cdp.ev("document.body.style.overflow") == "", "sheet close did not unlock the body"
            await poll(cdp, "location.pathname==='/feed'", timeout=5)
            assert await poll(
                cdp,
                "(function(){var a=document.querySelectorAll('main .card')[0].querySelector('h2 a');return document.activeElement===a;})()",
                timeout=5,
            ), "focus did not return to the opener link after Escape"

            # T74: Ask aborts on close. Wrap fetch to watch the /api/ask
            # request's abort signal, submit a question inside the sheet,
            # then Escape: the in-flight ask must be aborted and the
            # controller cleared, so a stale answer can never land after
            # the reader moved on.
            await cdp.ev(
                "(function(){var a=document.querySelectorAll('main .card')[0].querySelector('h2 a');if(a)a.click();})()"
            )
            await poll(cdp, "!!document.getElementById('sheet')", timeout=5)
            await cdp.ev(
                "(function(){if(window.__fetchWrapped)return;window.__of=window.fetch;window.__hold=null;"
                "window.fetch=function(u,o){var p=window.__of.apply(this,arguments);"
                "if(String(u).indexOf('/api/ask')===0&&o&&o.signal){var s=o.signal;window.__hold={aborted:false};"
                "var note=function(){if(window.__hold)window.__hold.aborted=true;};"
                "if(s.aborted)note();else s.addEventListener('abort',note);return p;}return p;};"
                "window.__fetchWrapped=1;})()"
            )
            await cdp.ev(
                "(function(){var q=document.getElementById('sheet-q');q.value='What should I know about this story?';"
                "var f=q.closest('form');f.dispatchEvent(new Event('submit',{bubbles:true,cancelable:true}));})()"
            )
            await poll(cdp, "!!window.__hold", timeout=5)
            await press(cdp, "Escape")
            await poll(cdp, "(window.__hold&&window.__hold.aborted===true)", timeout=5)
            assert await cdp.ev("!document.getElementById('sheet')"), "sheet still open after ask abort"
            # The ask controller itself lives inside the bundle's IIFE, so
            # the observable contract is what is asserted here: closing the
            # sheet aborted the in-flight ask (above), and the page stayed
            # clean (zero-console-errors check at the end catches any
            # "Could not ask" rendering or uncaught rejection).
            await cdp.ev("(function(){window.fetch=window.__of;window.__fetchWrapped=0;})()")

            # T74: "?" opens the keyboard help sheet (focus on its close
            # button) and Escape closes it with focus returning to the opener.
            await cdp.ev(
                "(function(){var a=document.querySelectorAll('main .card')[0].querySelector('h2 a');if(a)a.focus();})()"
            )
            await press(cdp, "?")
            await poll(cdp, "!!document.getElementById('sheet-help')", timeout=5)
            assert await cdp.ev(
                "(function(){var h=document.getElementById('sheet-help');var b=h&&h.querySelector('button');return !!(b&&document.activeElement===b);})()"
            ), "help sheet did not focus its close button"
            await press(cdp, "Escape")
            await poll(cdp, "!document.getElementById('sheet-help')", timeout=5)
            assert await poll(
                cdp,
                "(function(){var a=document.querySelectorAll('main .card')[0].querySelector('h2 a');return document.activeElement===a;})()",
                timeout=5,
            ), "focus did not return after the help sheet closed"

            # T74: j/k move the selection between cards and keep focus on
            # the selected card's title link.
            await cdp.ev(
                "(function(){var a=document.querySelectorAll('main .card')[0].querySelector('h2 a');if(a)a.focus();})()"
            )
            await press(cdp, "j")
            assert await cdp.ev(
                "(function(){var cs=document.querySelectorAll('.card');var c=cs[1];return !!(c&&c.classList.contains('selected')&&document.activeElement===c.querySelector('h2 a'));})()"
            ), "j did not select and focus the second card"
            await press(cdp, "j")
            assert await cdp.ev(
                "(function(){var cs=document.querySelectorAll('.card');var c=cs[2];return !!(c&&c.classList.contains('selected')&&document.activeElement===c.querySelector('h2 a'));})()"
            ), "the second j did not advance the selection"
            await press(cdp, "k")
            assert await cdp.ev(
                "(function(){var cs=document.querySelectorAll('.card');var c=cs[1];return !!(c&&c.classList.contains('selected')&&document.activeElement===c.querySelector('h2 a'));})()"
            ), "k did not move the selection back"

            # T74: s saves the selected card: the button flips to Saved and
            # a saved row lands, keyboard-only.
            await press(cdp, "k")
            saved_id = await cdp.ev("[].slice.call(document.querySelectorAll('.card'))[0].getAttribute('data-id')")
            await press(cdp, "s")
            await poll(
                cdp,
                "(function(){var c=document.querySelectorAll('.card')[0];var b=c.querySelector('button[data-action=\"save\"]');return !!(b&&b.textContent==='Saved'&&b.disabled);})()",
                timeout=5,
            )
            c = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=2)
            saved_rows = [r[0] for r in c.execute("SELECT story_id FROM saved")]
            c.close()
            assert int(saved_id) in saved_rows, "s did not write a saved row"

            # T74: l starts the listen panel for the selected card. Headless
            # Chrome has no speech engine, so the synthesis boundary is a
            # deterministic stub; the panel lifecycle under test (render,
            # segments, stop, resume position) is the real page code.
            stub = await cdp.ev(
                "(function(){try{Object.defineProperty(window,'speechSynthesis',{configurable:true,writable:true,"
                "value:{__stub:1,speaking:false,cancel:function(){this.speaking=false;},speak:function(){window.__spoke=(window.__spoke||0)+1;this.speaking=true;}}});"
                "return window.speechSynthesis.__stub===1?'stubbed':'not-stubbed';}catch(e){return 'error:'+e;}})()"
            )
            assert stub == "stubbed", f"could not stub speechSynthesis: {stub}"
            listen_id = int(
                await cdp.ev("[].slice.call(document.querySelectorAll('.card'))[0].getAttribute('data-id')")
            )
            await press(cdp, "l")
            await poll(
                cdp,
                "(function(){var p=document.getElementById('listen-panel');return !!(p&&p.querySelectorAll('.listen-seg').length>0);})()",
                timeout=5,
            )
            assert await cdp.ev("(window.__spoke||0)>=1"), "listen did not speak the first segment"
            assert await cdp.ev(
                "(function(){var p=document.getElementById('listen-panel');return !!(p&&p.querySelector('[data-action=\"listen-stop\"]'));})()"
            ), "listen panel has no stop control"
            await cdp.ev(
                "(function(){var b=document.querySelector('#listen-panel [data-action=\"listen-stop\"]');if(b)b.click();})()"
            )
            await poll(cdp, "!document.getElementById('listen-panel')", timeout=5)
            assert await cdp.ev(
                "(localStorage.getItem('rb-listen-'+%s)!==null)" % json.dumps(listen_id)
            ), "stop did not persist the listen resume position"

            # T74: x marks the selected card as read: the card leaves the
            # page and a reads row lands (keyboard path to the same invariant
            # the hide button was checked for above).
            await press(cdp, "j")
            hidden_id = int(
                await cdp.ev("[].slice.call(document.querySelectorAll('.card'))[1].getAttribute('data-id')")
            )
            before = await cdp.ev("document.querySelectorAll('.card').length")
            await press(cdp, "x")
            await poll(
                cdp,
                "document.querySelectorAll('.card').length",
                pred=lambda n: n == before - 1,
                timeout=5,
            )
            c = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=2)
            reads = [r[0] for r in c.execute("SELECT story_id FROM reads")]
            c.close()
            assert hidden_id in reads, "x did not write a reads row"

            # T74: / jumps to the search page; the feed stays one navigation
            # away.
            await press(cdp, "/")
            await poll(cdp, "location.pathname==='/search'", timeout=5)
            assert await cdp.ev("!!document.querySelector('main')"), "search page did not render"
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/feed"})
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 20)

            # T74: theme and layout switches restyle in place and keep the
            # reader's scroll position.
            await cdp.ev("document.documentElement.style.scrollBehavior='auto'")
            await cdp.ev("window.scrollTo(0,600)")
            await asyncio.sleep(0.15)
            y0 = await cdp.ev("window.scrollY")
            assert y0 > 0, "could not scroll for the switch check"
            await cdp.ev(
                "(function(){var s=document.getElementById('theme');s.value='dark';s.dispatchEvent(new Event('change',{bubbles:true}));})()"
            )
            await poll(cdp, "document.documentElement.dataset.theme==='dark'", timeout=5)
            assert await cdp.ev("window.scrollY") == y0, "theme switch moved the scroll position"
            await cdp.ev(
                "(function(){var s=document.getElementById('layout');s.value='index';s.dispatchEvent(new Event('change',{bubbles:true}));})()"
            )
            await poll(cdp, "document.documentElement.dataset.layout==='index'", timeout=5)
            assert await cdp.ev("window.scrollY") == y0, "layout switch moved the scroll position"
            assert (
                await cdp.ev("location.search.indexOf('layout=index')>=0")
            ), "layout switch did not record the URL"
            await cdp.ev(
                "(function(){var s=document.getElementById('layout');s.value='reading';s.dispatchEvent(new Event('change',{bubbles:true}));"
                "var t=document.getElementById('theme');t.value='light';t.dispatchEvent(new Event('change',{bubbles:true}));})()"
            )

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

            # T83: two-voices computed-font split. On the story page the
            # publisher headline (data-voice=source) reads the serif token
            # and the gist paragraph (data-voice=system) reads the sans
            # token; the computed font families must differ, and the flag
            # is the only difference. Runs after the keyboard check so the
            # full navigation does not disturb the fragment-navigation
            # history assertions above.
            await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}/story/1"})
            await cdp.wait_load()
            src_font = await cdp.ev(
                "(function(){var e=document.querySelector('h1[data-voice=source]');"
                "return e?getComputedStyle(e).fontFamily:'';})()"
            )
            sys_font = await cdp.ev(
                "(function(){var e=document.querySelector('.gist-body[data-voice=system]');"
                "return e?getComputedStyle(e).fontFamily:'';})()"
            )
            assert src_font and sys_font, (
                f"story page lacks a voice-marked headline or gist paragraph: "
                f"source={src_font!r} system={sys_font!r}"
            )
            assert src_font != sys_font, (
                f"two-voice font split missing: source={src_font!r} system={sys_font!r}"
            )
            voices_font_split = "yes"

            # T74: zero console errors across the whole run (uncaught
            # exceptions, console.error, and error-level log entries
            # including failed resource loads).
            await cdp.ev("1")  # drain any events still in flight
            bad = []
            for m in cdp.events:
                meth = m.get("method")
                if meth == "Runtime.exceptionThrown":
                    bad.append("exceptionThrown")
                elif meth == "Runtime.consoleAPICalled" and m.get("params", {}).get("type") == "error":
                    bad.append("console.error")
                elif meth == "Log.entryAdded" and m.get("params", {}).get("entry", {}).get("level") == "error":
                    bad.append("log-entry:" + str(m["params"]["entry"].get("url", "")))
            assert not bad, f"console errors during the check: {bad[:5]}"
            # T89: metrics.json beside the screenshots; sample size is one
            # fresh /feed load per viewport (desktop first load, mobile
            # reload), loopback server, no throttling, warm cache.
            with open(os.path.join(OUT, "metrics.json"), "w") as f:
                json.dump(
                    {
                        "desktop": metrics_desktop,
                        "mobile": metrics_mobile,
                        "sampleSize": {"desktop": 1, "mobile": 1},
                        "conditions": "headless Chrome, loopback server, no throttling, fresh load per viewport",
                    },
                    f,
                    indent=2,
                )
        print(f"reading-flow check ok: cards {initial_count} -> {len(all_ids)} after scroll, day_markers {markers_before} -> {markers_after}, seen={len(seen_ids)}, dups=0, reload old_head_seen={first_id in seen and 'yes' or 'no'}, new_head_unseen=yes, position_restore=target_visible=yes, hide=read_row+fresh_head_gone=yes, keyboard_skip_to_main=yes, sheet_open_escape+focus_return=yes, ask_abort_on_close=yes, help_question+escape=yes, jk_selection+focus=yes, s_save_row+button=yes, l_listen_panel+stop+resume=yes, x_hide_read_row=yes, slash_search_nav=yes, theme_switch_scroll_preserved=yes, layout_switch_scroll_preserved=yes, console_errors=0, voices_font_split={voices_font_split}, speed_desktop[{fmt_speed(metrics_desktop)}], speed_mobile[{fmt_speed(metrics_mobile)}]")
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
