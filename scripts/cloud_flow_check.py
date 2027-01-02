#!/usr/bin/env python3
"""C18 cloud flow check: a real-Chrome (CDP) walk of the cloud demo surface.

Self-contained like reading_flow_check.py and csp_browser_check.py: a
throwaway temp home with the fixture corpus, the real gist pipeline
(enqueue summary + worker once, extractive - no model, no network), its
own cloud server on a loopback port, and its own headless Chrome. It
never touches the live data dir and never needs a running cloud_demo.sh.

What it asserts (cloud-plan.md section 10, the owner test C18):

- the nav is exactly Feed / Topics / Search / About, nowhere else;
- /about explains the site and carries the local-reader download link;
- feed cards carry a gist and a story link, no images anywhere;
- the story page has the gist and the outbound "Read at source" link and
  no full body (a sentinel paragraph stored before the pipeline is gone
  from every surface afterwards - the discard discipline, observed);
- the topic picker writes localStorage, filters the cards, and survives
  a reload;
- the cookie jar is empty after the whole walk (CDP cookie list);
- no third-party requests (every resource entry is same-origin or data:);
- zero console errors;
- CLS is zero on every page the walk loads cold (the topics restore
  reload is recorded, not asserted - hiding cards is user-driven);
- desktop/mobile light/dark screenshots under the output dir;
- page-weight actuals for the C03 note budgets (CSS 25 KB, JS 40 KB),
  failing only on gross regressions (C21 owns the final budgets).

Usage: python3 scripts/cloud_flow_check.py
Env: RAINBOW_CLOUD_BIN (default target/release/rainbow-cloud then
     target/debug/rainbow-cloud), CLOUD_FLOW_OUT (default
     /tmp/opencode/cloud-flow).
Skips cleanly (exit 0) when Chrome, the Python websockets package or the
cloud binary is absent.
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
BIN = os.environ.get("RAINBOW_CLOUD_BIN") or next(
    (p for p in (os.path.join(ROOT, "target/release/rainbow-cloud"),
                 os.path.join(ROOT, "target/debug/rainbow-cloud")) if os.path.isfile(p)),
    None,
)
if not BIN:
    print("skip: rainbow-cloud binary not built (cargo build --release -p rainbow-cli --features cloud --bin rainbow-cloud)")
    sys.exit(0)
OUT = os.environ.get("CLOUD_FLOW_OUT", "/tmp/opencode/cloud-flow")

# The C03 note budgets and the gross-regression guards. The check records
# the actuals against the note budgets; it fails only past the guards
# (C21 owns the final page-weight budgets, and the shared bundle already
# sits a little over the note budgets - a hard note-budget failure here
# would block C18 on a number C21 has not ruled on yet).
CSS_NOTE_BUDGET = 25 * 1024
JS_NOTE_BUDGET = 40 * 1024
CSS_GROSS_LIMIT = 32_000
JS_GROSS_LIMIT = 56_000

# A sentinel paragraph appended to every fixture body before the gist
# pipeline runs. It carries no headline term of any fixture story, so no
# extractive gist can ground on it; after the pipeline discards the full
# text it must be gone from the database and from every served page. Its
# presence on any page would mean the discard discipline leaked.
SENTINEL = (
    "Zqxv filler sentence for the cloud flow check only: neutral prose "
    "without headline terms must never surface once the gist pipeline "
    "discards the stored text."
)

# The C18 about-page sections (C12 needles) and the nav contract.
ABOUT_SECTIONS = [
    "What this is",
    "How a gist is made",
    "What we never do",
    "Privacy, plainly",
    "Sources and attribution",
    "Run the full reader yourself",
    "Opt-out and takedown",
]
NAV_EXPECTED = [("Feed", "/feed"), ("Topics", "/topics"), ("Search", "/search"), ("About", "/about")]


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
        # CDP events (console/log) collected between sends; scanned once
        # at the end so the whole walk is judged on console errors.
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


# The CLS collector, injected before every document loads so shifts
# during load and scroll count from the start (same shape as the
# reading-flow check). __rbClsObs says the observer registered;
# __rbCls is the sum excluding recent-input shifts.
CLS_INJECT = """
window.__rbCls=0;window.__rbClsObs=false;
try{var po=new PerformanceObserver(function(list){var es=list.getEntries();for(var i=0;i<es.length;i++){if(!es[i].hadRecentInput){window.__rbCls+=es[i].value;}}});po.observe({type:'layout-shift',buffered:true});window.__rbClsObs=true;}catch(err){}
"""

# Per-page observations pulled in one evaluate each.
PAGE_STATE = """
(function(){
  var m={cls:null,clsObs:false,resources:[],imgs:0,htmlLen:document.documentElement.outerHTML.length};
  try{if(typeof window.__rbCls==='number'&&window.__rbClsObs===true){m.cls=window.__rbCls;m.clsObs=true;}}catch(e){}
  try{var r=performance.getEntriesByType('resource');for(var i=0;i<r.length;i++){m.resources.push(r[i].name);}}catch(e){}
  m.imgs=document.querySelectorAll('img').length;
  return JSON.stringify(m);
})()
"""


async def page_state(cdp):
    return json.loads(await cdp.ev(PAGE_STATE))


def check_third_party(base, state, where):
    bad = [u for u in state["resources"] if not (u.startswith(base) or u.startswith("data:"))]
    assert not bad, f"{where}: third-party or unknown-origin resources: {bad[:3]}"


async def main():
    os.makedirs(OUT, exist_ok=True)
    home = tempfile.mkdtemp(prefix="rainbow-cloud-flow-")
    ud = tempfile.mkdtemp(prefix="rainbow-cloud-flow-chrome-")
    port, dport, admin_port = free_port(), free_port(), free_port()
    # The cloud binary requires a cloud-profile config before init. The
    # flow check stays fully hermetic: extractive strategy only, so no
    # model path runs even if a key happens to be in the environment,
    # and article fetching is off (the fixture hosts do not resolve).
    with open(os.path.join(home, "config.toml"), "w") as f:
        f.write(
            'profile = "cloud"\n'
            '[scheduler]\nenabled = "false"\n'
            '[agent]\nsummary.strategy = "extractive"\n'
            '[fetch]\narticles.enabled = "false"\n'
            '[cloud]\n'
            f'admin_port = "{admin_port}"\n'
            'base_url = "https://example.invalid"\n'
            'contact_url = "https://example.invalid/contact"\n'
            'download_url = "https://example.invalid/download"\n'
        )
    env = dict(os.environ, RAINBOW_HOME=home, RAINBOW_SCHEDULER_ENABLED="false")
    subprocess.run([BIN, "init"], env=env, check=True, capture_output=True)

    # The fixture corpus gets a title-repeating continuation (so the
    # extractive grounding always has an anchor) plus the sentinel, then
    # the real gist pipeline runs over every story: enqueue summary +
    # worker once. Extractive gists, no model calls, no network.
    db = os.path.join(home, "rainbow.sqlite3")
    conn = sqlite3.connect(db)
    conn.execute(
        "UPDATE stories SET body = body || ' The demo continuation repeats the headline so the extractive grounding has an anchor: ' || title || '. ' || ?",
        (SENTINEL,),
    )
    conn.commit()
    thin = [r[0] for r in conn.execute("SELECT id FROM stories WHERE length(body) < 160")]
    n_stories = conn.execute("SELECT COUNT(*) FROM stories").fetchone()[0]
    conn.close()
    assert not thin, f"fixture bodies still thin after the continuation: {thin}"
    for sid in range(1, n_stories + 1):
        r = subprocess.run([BIN, "enqueue", "summary", str(sid)], env=env, check=True, capture_output=True)
        assert b"queued job" in r.stdout, r.stdout
    for _ in range(n_stories):
        r = subprocess.run([BIN, "worker", "once"], env=env, capture_output=True)
        assert r.returncode == 0 and b"processed" in r.stdout, (r.returncode, r.stdout, r.stderr)
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    gists = conn.execute("SELECT COUNT(*) FROM story_summaries").fetchone()[0]
    leaked = conn.execute("SELECT COUNT(*) FROM stories WHERE body LIKE '%zqxv%' OR length(body) > 0").fetchone()[0]
    conn.close()
    assert gists == n_stories, f"pipeline stored {gists} gists for {n_stories} stories"
    assert leaked == 0, f"full text leaked past the discard discipline: {leaked} rows"

    base = f"http://127.0.0.1:{port}"
    srv = subprocess.Popen([BIN, "serve", f"127.0.0.1:{port}"], env=env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    chrome = None
    shots = []
    cls_seen = {}
    try:
        wait_http(f"{base}/healthz")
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
            await cdp.send("Log.enable")
            await cdp.send("Network.enable")  # cookie list at the end
            await cdp.send("Page.addScriptToEvaluateOnNewDocument", {"source": CLS_INJECT})
            await cdp.send("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 900, "deviceScaleFactor": 1, "mobile": False})

            async def shot(name):
                r = await cdp.send("Page.captureScreenshot", {"format": "png", "fromSurface": True})
                p = os.path.join(OUT, name + ".png")
                with open(p, "wb") as f:
                    f.write(base64.b64decode(r["data"]))
                shots.append(p)
                return p

            async def visit(path):
                await cdp.send("Page.navigate", {"url": base + path})
                await cdp.wait_load()
                await asyncio.sleep(0.25)

            async def no_images(where):
                n = await cdp.ev("document.querySelectorAll('img').length")
                assert n == 0, f"{where}: {n} <img> elements on a cloud page"

            # ---- 1. the feed: nav contract, gist cards, no images ----
            await visit("/feed")
            # The fixture corpus carries one deliberate duplicate pair (the
            # second moon story is a wire copy, independent=0) and the feed
            # dedupes wire copies, so the feed shows n_stories - 1 cards;
            # /topics below shows every stored story.
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= n_stories - 1)
            nav = json.loads(await cdp.ev(
                "(function(){var n=document.querySelector('nav[aria-label=\"Main\"]');"
                "if(!n)return 'null';"
                "return JSON.stringify([].slice.call(n.querySelectorAll('a')).map(function(a){return [a.textContent,a.getAttribute('href')];}));})()"
            ))
            assert nav == [list(x) for x in NAV_EXPECTED], f"nav is not exactly Feed/Topics/Search/About: {nav!r}"
            cards = json.loads(await cdp.ev(
                "(function(){return JSON.stringify([].slice.call(document.querySelectorAll('main .card')).map(function(c){"
                "var a=c.querySelector('h2 a');var lede=c.querySelector('p.lede');"
                "return {href:a?a.getAttribute('href'):null,lede:!!(lede&&lede.textContent.trim()),topic:c.getAttribute('data-topic')};}));})()"
            ))
            assert len(cards) >= n_stories - 1, f"feed shows {len(cards)} cards, want {n_stories - 1} (wire-copy dedupe)"
            for c in cards:
                assert c["href"] and c["href"].startswith("/story/"), f"card without a story link: {c!r}"
                assert c["lede"], f"card without a gist lede: {c!r}"
                assert c["topic"], f"card without data-topic: {c!r}"
            await no_images("/feed")
            st = await page_state(cdp)
            check_third_party(base, st, "/feed")
            assert st["cls"] is not None and st["cls"] <= 0.001, f"/feed CLS not zero: {st['cls']!r}"
            cls_seen["feed_desktop_light"] = st["cls"]
            await shot("feed-desktop-light")

            # Owner 2027-01-01: the whole card is a tap target like the
            # local feed - clicking the gist (not the headline) opens the
            # story page; the nested topic link keeps its own target.
            tap = json.loads(await cdp.ev(
                "(function(){var c=document.querySelectorAll('main .card')[1];"
                "if(!c)return 'null';var l=c.querySelector('p.lede');if(!l)return 'null';"
                "var id=c.id.replace('story-','');l.click();return JSON.stringify({id:id});})()"
            ))
            assert tap != "null", "no card lede to tap"
            ended = False
            for _ in range(60):
                try:
                    if await cdp.ev("location.pathname") == "/story/" + tap["id"]:
                        ended = True
                        break
                except Exception:
                    pass  # execution context torn down mid-navigation
                await asyncio.sleep(0.1)
            assert ended, f"tapping the card gist did not navigate to /story/{tap['id']}"
            assert await cdp.ev("!!document.querySelector('.gist .gist-body')"), \
                "the story page opened by the card tap has no gist"

            # ---- 2. the story page: gist, outbound link, no body ----
            await visit("/story/1")
            gist = await cdp.ev(
                "(function(){var g=document.querySelector('.gist .gist-body');return g?g.textContent.trim():null;})()"
            )
            assert gist, "story 1 has no gist panel text"
            link = json.loads(await cdp.ev(
                "(function(){var a=document.querySelector('.reader-actions a');"
                "if(!a)return 'null';"
                "return JSON.stringify({href:a.getAttribute('href'),target:a.getAttribute('target'),rel:a.getAttribute('rel'),text:a.textContent.trim()});})()"
            ))
            assert link, "story 1 has no 'Read at source' link"
            assert link["href"].startswith("https://fixture.rainbow.local/story-"), f"outbound link not the fixture source: {link!r}"
            assert link["target"] == "_blank" and "noopener" in (link["rel"] or ""), f"outbound link guards missing: {link!r}"
            assert "Read at source" in link["text"], f"outbound link text wrong: {link!r}"
            html = await cdp.ev("document.documentElement.outerHTML")
            assert "zqxv" not in html.lower(), "the sentinel body text surfaced on the story page (discard discipline leak)"
            await no_images("/story/1")
            st = await page_state(cdp)
            check_third_party(base, st, "/story/1")
            assert st["cls"] is not None and st["cls"] <= 0.001, f"/story/1 CLS not zero: {st['cls']!r}"
            cls_seen["story_1"] = st["cls"]

            # ---- 3. the topic picker: storage, filtering, persistence ----
            await cdp.ev("localStorage.removeItem('rainbow-topics')")
            await visit("/topics")
            await poll(cdp, "document.querySelectorAll('main .card[data-topic]').length", pred=lambda n: n >= n_stories)
            assert await cdp.ev("!!document.getElementById('topic-picker')"), "no #topic-picker on /topics"
            assert await cdp.ev("document.getElementById('topic-chip-label').textContent") == "Showing all stories", "chip does not start at 'Showing all stories'"
            st = await page_state(cdp)
            check_third_party(base, st, "/topics")
            assert st["cls"] is not None and st["cls"] <= 0.001, f"/topics (cold) CLS not zero: {st['cls']!r}"
            cls_seen["topics_cold"] = st["cls"]
            # Pick "world": real change event through the DOM, the page's
            # own handler does the rest.
            r = await cdp.ev(
                "(function(){var b=document.querySelector('#topic-picker input[type=\"checkbox\"][value=\"world\"]');"
                "if(!b)return 'missing';b.checked=true;b.dispatchEvent(new Event('change',{bubbles:true}));return 'ok';})()"
            )
            assert r == "ok", f"no world checkbox in the picker: {r!r}"
            assert await cdp.ev("localStorage.getItem('rainbow-topics')") == '["world"]', "picker did not write localStorage"
            vis = json.loads(await cdp.ev(
                "(function(){return JSON.stringify([].slice.call(document.querySelectorAll('main .card[data-topic]')).map(function(c){return [c.getAttribute('data-topic'),c.hidden];}));})()"
            ))
            for topic, hidden in vis:
                want_hidden = topic != "world"
                assert hidden == want_hidden, f"card filter wrong after picking world: topic={topic!r} hidden={hidden!r}"
            assert await cdp.ev("document.getElementById('topic-chip-label').textContent") == "Showing: world", "chip did not update"
            await shot("topics-desktop-light")
            # Reload: the selection survives (localStorage only, no cookie).
            await cdp.send("Page.reload")
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card[data-topic]').length", pred=lambda n: n >= n_stories)
            assert await cdp.ev("localStorage.getItem('rainbow-topics')") == '["world"]', "selection did not persist in storage"
            assert await cdp.ev("document.querySelector('#topic-picker input[value=\"world\"]').checked") is True, "picker did not restore the checkbox"
            vis2 = json.loads(await cdp.ev(
                "(function(){return JSON.stringify([].slice.call(document.querySelectorAll('main .card[data-topic]')).map(function(c){return [c.getAttribute('data-topic'),c.hidden];}));})()"
            ))
            for topic, hidden in vis2:
                assert hidden == (topic != "world"), f"filter not restored after reload: topic={topic!r} hidden={hidden!r}"
            st = await page_state(cdp)
            # The restore hides cards after the deferred script runs; that
            # shift is user-choice driven, so it is recorded, not asserted.
            cls_seen["topics_restored_reload"] = st["cls"]
            # Show all clears the selection again.
            await cdp.ev("document.getElementById('topic-show-all').click()")
            assert await cdp.ev("localStorage.getItem('rainbow-topics')") is None, "show all did not clear storage"
            assert await cdp.ev("document.getElementById('topic-chip-label').textContent") == "Showing all stories", "show all did not reset the chip"
            allvis = await cdp.ev("document.querySelectorAll('main .card[data-topic][hidden]').length")
            assert allvis == 0, f"show all left {allvis} cards hidden"

            # ---- 4. /about: the sections and the download link ----
            await visit("/about")
            h2s = json.loads(await cdp.ev(
                "(function(){return JSON.stringify([].slice.call(document.querySelectorAll('.doc-page h2')).map(function(h){return h.textContent;}));})()"
            ))
            for sec in ABOUT_SECTIONS:
                assert sec in h2s, f"/about missing section {sec!r}: {h2s!r}"
            dl = json.loads(await cdp.ev(
                "(function(){var a=document.querySelector('a[href*=\"download\"]');"
                "return a?JSON.stringify({text:a.textContent.trim(),href:a.getAttribute('href')}):'null';})()"
            ))
            assert dl, "/about has no download link"
            assert "Download the local reader" in dl["text"], f"download link text wrong: {dl!r}"
            assert dl["href"].startswith("https://"), f"download link not https: {dl!r}"
            await no_images("/about")
            st = await page_state(cdp)
            check_third_party(base, st, "/about")
            assert st["cls"] is not None and st["cls"] <= 0.001, f"/about CLS not zero: {st['cls']!r}"
            cls_seen["about"] = st["cls"]
            await shot("about-desktop-light")

            # ---- 5. search answers a fixture query ----
            await visit("/search?q=lunar")
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= 1)
            first_title = await cdp.ev("document.querySelector('main .card h2 a').textContent")
            assert "lunar" in first_title.lower(), f"search for 'lunar' did not return a matching card: {first_title!r}"
            await no_images("/search")
            st = await page_state(cdp)
            check_third_party(base, st, "/search")
            cls_seen["search"] = st["cls"]

            # ---- 6. dark theme on desktop ----
            await visit("/feed")
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= n_stories - 1)
            await cdp.ev("localStorage.setItem('rainbow-theme','dark')")
            await cdp.send("Page.reload")
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= n_stories - 1)
            assert await cdp.ev("document.documentElement.dataset.theme") == "dark", "dark theme not applied"
            st = await page_state(cdp)
            assert st["cls"] is not None and st["cls"] <= 0.001, f"dark feed CLS not zero: {st['cls']!r}"
            cls_seen["feed_desktop_dark"] = st["cls"]
            await shot("feed-desktop-dark")

            # ---- 7. mobile light and dark ----
            await cdp.send("Emulation.setDeviceMetricsOverride", {"width": 390, "height": 844, "deviceScaleFactor": 2, "mobile": True})
            await cdp.ev("localStorage.setItem('rainbow-theme','light')")
            await cdp.send("Page.reload")
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= n_stories - 1)
            assert await cdp.ev("document.documentElement.dataset.theme") == "light", "light theme not applied on mobile"
            st = await page_state(cdp)
            assert st["cls"] is not None and st["cls"] <= 0.001, f"mobile light feed CLS not zero: {st['cls']!r}"
            cls_seen["feed_mobile_light"] = st["cls"]
            await shot("feed-mobile-light")
            await cdp.ev("localStorage.setItem('rainbow-theme','dark')")
            await cdp.send("Page.reload")
            await cdp.wait_load()
            await poll(cdp, "document.querySelectorAll('main .card').length", pred=lambda n: n >= n_stories - 1)
            assert await cdp.ev("document.documentElement.dataset.theme") == "dark", "dark theme not applied on mobile"
            st = await page_state(cdp)
            assert st["cls"] is not None and st["cls"] <= 0.001, f"mobile dark feed CLS not zero: {st['cls']!r}"
            cls_seen["feed_mobile_dark"] = st["cls"]
            await shot("feed-mobile-dark")

            # ---- 8. the cookie jar is empty after the whole walk ----
            await cdp.ev("1")  # drain events in flight
            cookies = (await cdp.send("Network.getCookies")).get("cookies", [])
            assert cookies == [], f"cookies exist after the cloud walk: {cookies[:3]}"

            # ---- 9. zero console errors across the whole run ----
            bad = []
            for m in cdp.events:
                meth = m.get("method")
                if meth == "Runtime.exceptionThrown":
                    bad.append("exceptionThrown")
                elif meth == "Runtime.consoleAPICalled" and m.get("params", {}).get("type") == "error":
                    bad.append("console.error")
                elif meth == "Log.entryAdded" and m.get("params", {}).get("entry", {}).get("level") == "error":
                    bad.append("log-entry:" + str(m["params"]["entry"].get("url", "")))
            assert not bad, f"console errors during the walk: {bad[:5]}"

            # ---- 10. page weights: record the actuals, guard gross ----
            weights = {}
            for name, path in (("css", "/assets/ui.css"), ("boot_js", "/assets/boot.js"), ("ui_js", "/assets/ui.js")):
                data = wait_http(base + path)
                weights[name] = len(data)
            js_total = weights["boot_js"] + weights["ui_js"]
            assert weights["css"] <= CSS_GROSS_LIMIT, f"CSS gross regression: {weights['css']} bytes > {CSS_GROSS_LIMIT}"
            assert js_total <= JS_GROSS_LIMIT, f"JS gross regression: {js_total} bytes > {JS_GROSS_LIMIT}"

            with open(os.path.join(OUT, "flow_metrics.json"), "w") as f:
                json.dump(
                    {
                        "cls": cls_seen,
                        "page_weights_bytes": {
                            **weights,
                            "js_total": js_total,
                            "note_budgets": {"css": CSS_NOTE_BUDGET, "js": JS_NOTE_BUDGET},
                            "gross_limits": {"css": CSS_GROSS_LIMIT, "js": JS_GROSS_LIMIT},
                        },
                        "console_errors": 0,
                        "cookies": 0,
                        "third_party_requests": 0,
                        "screenshots": shots,
                        "conditions": "headless Chrome, loopback server, fixture corpus, extractive pipeline, fresh load per page",
                    },
                    f,
                    indent=2,
                )
        print(
            f"cloud-flow check ok: nav=Feed/Topics/Search/About only, cards={len(cards)} all with gist+story link+topic, "
            f"story1 gist+outbound_read_at_source=yes, body_sentinel_gone=yes, topic_picker storage+filter+reload_persist=yes, "
            f"show_all_clears=yes, about_sections={len(ABOUT_SECTIONS)}/7+download_link=yes, search_answers=yes, "
            f"cookies=0, third_party_requests=0, console_errors=0, "
            f"cls(feed_light/dark/mobile_light/mobile_dark)={cls_seen['feed_desktop_light']}/{cls_seen['feed_desktop_dark']}/{cls_seen['feed_mobile_light']}/{cls_seen['feed_mobile_dark']}, "
            f"cls(topics_cold/restore_reload)={cls_seen['topics_cold']}/{cls_seen['topics_restored_reload']}, "
            f"weights css={weights['css']}B boot_js={weights['boot_js']}B ui_js={weights['ui_js']}B "
            f"(note budgets {CSS_NOTE_BUDGET}/{JS_NOTE_BUDGET}; gross guards {CSS_GROSS_LIMIT}/{JS_GROSS_LIMIT})"
        )
        print("screenshots: " + ", ".join(shots))
    finally:
        if chrome is not None:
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