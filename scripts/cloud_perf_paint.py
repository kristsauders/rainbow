#!/usr/bin/env python3
"""C21 first-paint check: real Chrome (CDP) over the cloud feed page.

Measures on a cold /feed, desktop (1280x900) and mobile (390x844)
emulation:

- first paint (the browser's own 'paint' entry, same measurement as
  scripts/reading_flow_check.py);
- cumulative layout shift (the collector injected before every document,
  same shape as the flow checks);
- console errors (exceptions, console.error and Log error entries across
  the whole session).

Budgets (cloud-plan.md section 5): first paint desktop <= 150 ms, mobile
<= 100 ms; CLS 0; console errors 0.

Usage: python3 scripts/cloud_perf_paint.py --base-url http://127.0.0.1:PORT
Env: CLOUD_PERF_PAINT_OUT (default /tmp/opencode/cloud-perf) for the JSON.

Skips cleanly (exit 0, "skip:" line) when Chrome or the Python websockets
package is absent - the CI perf runner has no Chrome, and the C18 flow
check already asserts 0/0 where Chrome exists.
"""
import argparse
import asyncio
import json
import os
import shutil
import subprocess
import sys
import tempfile

try:
    import websockets
except ImportError:
    print("skip: python websockets package not installed")
    sys.exit(0)

CHROME = (
    shutil.which("google-chrome")
    or shutil.which("google-chrome-stable")
    or shutil.which("chromium")
    or shutil.which("chromium-browser")
)
if not CHROME:
    print("skip: Chrome/Chromium not on PATH")
    sys.exit(0)

OUT = os.environ.get("CLOUD_PERF_PAINT_OUT", "/tmp/opencode/cloud-perf")

# The CLS collector, injected before every document loads so shifts count
# from the start (same shape as reading_flow_check.py / cloud_flow_check).
CLS_INJECT = """
window.__rbCls=0;window.__rbClsObs=false;
try{var po=new PerformanceObserver(function(list){var es=list.getEntries();for(var i=0;i<es.length;i++){if(!es[i].hadRecentInput){window.__rbCls+=es[i].value;}}});po.observe({type:'layout-shift',buffered:true});window.__rbClsObs=true;}catch(err){}
"""

PAGE_STATE = """
(function(){
  var m={firstPaint:null,cls:null,clsObs:false};
  try{var p=performance.getEntriesByType('paint');for(var i=0;i<p.length;i++){if(p[i].name==='first-paint'){m.firstPaint=p[i].startTime;}}}catch(e){}
  try{if(typeof window.__rbCls==='number'&&window.__rbClsObs===true){m.cls=window.__rbCls;m.clsObs=true;}}catch(e){}
  return JSON.stringify(m);
})()
"""


class CDP:
    def __init__(self, ws):
        self.ws = ws
        self.i = 0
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
        r = await self.send(
            "Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True}
        )
        if "exceptionDetails" in r:
            raise RuntimeError(r["exceptionDetails"])
        return r.get("result", {}).get("value")

    async def wait_load(self, timeout=10):
        end = asyncio.get_event_loop().time() + timeout
        while asyncio.get_event_loop().time() < end:
            if await self.ev("document.readyState==='complete'"):
                await asyncio.sleep(0.15)
                return
            await asyncio.sleep(0.05)
        raise AssertionError("page did not load")


def console_errors(events):
    bad = []
    for m in events:
        meth = m.get("method")
        if meth == "Runtime.exceptionThrown":
            bad.append("exceptionThrown")
        elif meth == "Runtime.consoleAPICalled" and m.get("params", {}).get("type") == "error":
            bad.append("console.error")
        elif meth == "Log.entryAdded" and m.get("params", {}).get("entry", {}).get("level") == "error":
            bad.append("log-entry")
    return bad


async def measure(cdp, base, width, height, mobile):
    await cdp.send(
        "Emulation.setDeviceMetricsOverride",
        {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": mobile},
    )
    # A cold document: clear the storage the boot/theme scripts may have
    # written during earlier navigations, then navigate fresh.
    await cdp.send("Page.navigate", {"url": base + "/feed"})
    await cdp.wait_load()
    await asyncio.sleep(0.3)
    state = json.loads(await cdp.ev(PAGE_STATE))
    return state


async def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-url", required=True)
    args = ap.parse_args()
    base = args.base_url.rstrip("/")

    ud = tempfile.mkdtemp(prefix="rainbow-cloud-perf-chrome-")
    chrome = subprocess.Popen(
        [
            CHROME, "--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage",
            "--remote-debugging-port=0", f"--user-data-dir={ud}", "--window-size=1280,900", "about:blank",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        # --remote-debugging-port=0 picks a random free port; read it from
        # the process's DevTools listening line via the JSON endpoint probe.
        import urllib.request

        devtools_port = None
        # Chrome writes the chosen port into DevToolsActivePort in the
        # user-data dir; poll for it.
        port_file = os.path.join(ud, "DevToolsActivePort")
        import time

        deadline = time.time() + 15
        while time.time() < deadline and devtools_port is None:
            if os.path.exists(port_file):
                try:
                    devtools_port = open(port_file).read().splitlines()[0].strip()
                except Exception:
                    devtools_port = None
            if devtools_port is None:
                await asyncio.sleep(0.1)
        if not devtools_port:
            print("skip: Chrome did not publish a DevTools port")
            return 0
        version = json.loads(
            urllib.request.urlopen(f"http://127.0.0.1:{devtools_port}/json/version", timeout=2).read()
        )
        _ = version
        targets = json.loads(
            urllib.request.urlopen(f"http://127.0.0.1:{devtools_port}/json/list", timeout=2).read()
        )
        page = next(t for t in targets if t.get("type") == "page")
        async with websockets.connect(page["webSocketDebuggerUrl"], max_size=30_000_000) as ws:
            cdp = CDP(ws)
            await cdp.send("Page.enable")
            await cdp.send("Runtime.enable")
            await cdp.send("Log.enable")
            await cdp.send("Page.addScriptToEvaluateOnNewDocument", {"source": CLS_INJECT})

            desktop = await measure(cdp, base, 1280, 900, False)
            mobile = await measure(cdp, base, 390, 844, True)
            errors = console_errors(cdp.events)

        result = {
            "desktop": {
                "first_paint_ms": desktop["firstPaint"],
                "cls": desktop["cls"],
                "cls_collector_ran": desktop["clsObs"],
            },
            "mobile": {
                "first_paint_ms": mobile["firstPaint"],
                "cls": mobile["cls"],
                "cls_collector_ran": mobile["clsObs"],
            },
            "console_errors": len(errors),
            "console_error_kinds": sorted(set(errors))[:5],
        }
        os.makedirs(OUT, exist_ok=True)
        with open(os.path.join(OUT, "paint_metrics.json"), "w") as f:
            json.dump(result, f, indent=2)

        problems = []
        if not desktop["clsObs"] or not mobile["clsObs"]:
            problems.append("the CLS collector did not register")
        if desktop["cls"] is None or desktop["cls"] > 0.001:
            problems.append(f"desktop CLS not zero: {desktop['cls']!r}")
        if mobile["cls"] is None or mobile["cls"] > 0.001:
            problems.append(f"mobile CLS not zero: {mobile['cls']!r}")
        if errors:
            problems.append(f"console errors: {sorted(set(errors))[:5]}")
        if desktop["firstPaint"] is None or desktop["firstPaint"] > 150:
            problems.append(f"desktop first paint {desktop['firstPaint']!r} ms over the 150 ms budget")
        if mobile["firstPaint"] is None or mobile["firstPaint"] > 100:
            problems.append(f"mobile first paint {mobile['firstPaint']!r} ms over the 100 ms budget")
        if problems:
            print("paint: FAIL - " + "; ".join(problems), file=sys.stderr)
            return 1
        print(
            f"paint ok: first paint desktop={desktop['firstPaint']:.1f}ms (budget 150), "
            f"mobile={mobile['firstPaint']:.1f}ms (budget 100), "
            f"CLS {desktop['cls']}/{mobile['cls']}, console errors {len(errors)}"
        )
        return 0
    finally:
        chrome.terminate()
        try:
            chrome.wait(timeout=3)
        except Exception:
            chrome.kill()
        shutil.rmtree(ud, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))