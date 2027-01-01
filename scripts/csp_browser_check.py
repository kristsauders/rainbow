#!/usr/bin/env python3
"""C09 browser check: the strict cloud CSP holds up in real Chrome.

Two halves, both against a temp home with the fixture corpus (never live
data):

1. The app pages (/feed, /story/1, /search?q=moon, /topics, /about) load
   with zero CSP violations and zero console errors in Chrome's log, and
   the external boot script actually ran (window.__rbConfig is set, the
   layout dataset is populated) - the 'self'-only CSP breaks nothing.
2. The CSP is enforced: an inline script injected from the page context
   (the classic script-src 'unsafe-inline' probe) is blocked - the probe
   flag never appears and Chrome logs the violation.

Usage: python3 scripts/csp_browser_check.py
Env: RAINBOW_CLOUD_BIN (default target/release/rainbow-cloud then
     target/debug/rainbow-cloud).
Skips cleanly (exit 0) when Chrome, the Python websockets package or the
cloud binary is absent; exits non-zero on any violation or failed
assertion. Needs the cloud build: cargo build --release -p rainbow-cli
--features cloud --bin rainbow-cloud.
"""
import asyncio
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
        # CDP events (console/log/security) collected between sends; the
        # check clears this per page so each phase sees only its own.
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
        raise RuntimeError("timeout waiting for load")


def csp_violations(cdp):
    """The CSP violation entries Chrome logged (Log domain, security)."""
    out = []
    for ev in cdp.events:
        if ev.get("method") != "Log.entryAdded":
            continue
        entry = ev.get("params", {}).get("entry", {})
        text = entry.get("text", "") or entry.get("url", "")
        if entry.get("source") == "security" or "Content Security Policy" in text:
            out.append(text)
    return out


def console_errors(cdp):
    out = []
    for ev in cdp.events:
        if ev.get("method") == "Runtime.exceptionThrown":
            out.append(str(ev.get("params", {})))
        elif ev.get("method") == "Runtime.consoleAPICalled" and ev.get("params", {}).get("type") == "error":
            out.append(str(ev.get("params", {})))
    return out


async def main():
    home = tempfile.mkdtemp(prefix="rainbow-csp-check-")
    ud = tempfile.mkdtemp(prefix="rainbow-csp-chrome-")
    # The cloud binary requires a cloud-profile config before init.
    with open(os.path.join(home, "config.toml"), "w") as f:
        f.write('profile = "cloud"\n[scheduler]\nenabled = "false"\n')
    env = dict(os.environ, RAINBOW_HOME=home, RAINBOW_SCHEDULER_ENABLED="false")
    subprocess.run([BIN, "init"], env=env, check=True, capture_output=True)
    conn = sqlite3.connect(os.path.join(home, "rainbow.sqlite3"))
    conn.execute(
        "INSERT OR REPLACE INTO story_summaries(story_id,revision,body,model,citations,timeline,sentence_citations,created) "
        "VALUES(1,1,'Fixture gist: researchers revisit archived lunar samples.','extractive','[]','[]','[]',0)"
    )
    conn.commit()
    conn.close()
    port, dport = free_port(), free_port()
    srv = subprocess.Popen([BIN, "serve", f"127.0.0.1:{port}"], env=env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    chrome = None
    fail = 0
    try:
        wait_http(f"http://127.0.0.1:{port}/healthz")
        chrome = subprocess.Popen([
            CHROME, "--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage",
            f"--remote-debugging-port={dport}", f"--user-data-dir={ud}", "about:blank",
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        wait_http(f"http://127.0.0.1:{dport}/json/version")
        targets = json.loads(wait_http(f"http://127.0.0.1:{dport}/json/list"))
        page = next(t for t in targets if t.get("type") == "page")
        async with websockets.connect(page["webSocketDebuggerUrl"], max_size=2**24) as ws:
            cdp = CDP(ws)
            await cdp.send("Page.enable")
            await cdp.send("Runtime.enable")
            await cdp.send("Log.enable")
            # 1. Every public page loads clean under the strict CSP, and
            # the external boot script ran (nothing inline was needed).
            for path in ["/feed", "/story/1", "/search?q=moon", "/topics", "/about"]:
                cdp.events = []
                await cdp.send("Page.navigate", {"url": f"http://127.0.0.1:{port}{path}"})
                await cdp.wait_load()
                await asyncio.sleep(0.3)
                viols = csp_violations(cdp)
                errs = console_errors(cdp)
                boot = await cdp.ev("typeof window.__rbConfig")
                layout = await cdp.ev("document.documentElement.dataset.layout || ''")
                if viols or errs or boot != "object" or not layout:
                    print(f"FAIL: {path}: violations={viols} console_errors={errs} boot={boot} layout={layout!r}")
                    fail = 1
                else:
                    print(f"csp_browser_check: {path} loads clean, boot.js ran")
            # 2. The CSP is enforced: an inline script injected from the
            # page context is blocked and Chrome logs the violation. The
            # probe flag never appears; this phase's violation is the
            # proof, so it is expected here.
            cdp.events = []
            await cdp.ev(
                "(function(){var s=document.createElement('script');"
                "s.textContent='window.__cspProbe=1';"
                "document.head.appendChild(s);return 'injected';})()"
            )
            end = time.time() + 3
            viols = []
            while time.time() < end and not viols:
                await asyncio.sleep(0.1)
                while True:
                    try:
                        msg = json.loads(await asyncio.wait_for(ws.recv(), timeout=0.05))
                    except asyncio.TimeoutError:
                        break
                    if "id" not in msg:
                        cdp.events.append(msg)
                viols = csp_violations(cdp)
            probe_set = await cdp.ev("window.__cspProbe === 1")
            if probe_set:
                print("FAIL: the inline probe script ran; the CSP is not enforced")
                fail = 1
            elif not viols:
                print("FAIL: the probe was blocked silently; Chrome logged no CSP violation")
                fail = 1
            else:
                print("csp_browser_check: inline script blocked and logged (CSP enforced)")
    finally:
        if chrome is not None:
            chrome.kill()
            chrome.wait()
        srv.kill()
        srv.wait()
        shutil.rmtree(home, ignore_errors=True)
        shutil.rmtree(ud, ignore_errors=True)
    sys.exit(1 if fail else 0)


asyncio.run(main())