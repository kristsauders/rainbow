# Cloud owner checklist (C18)

The local demo lets you test the cloud product on this machine without a
cloud account. This is the checklist from cloud-plan.md section 10; the
demo prints the same URLs when it starts.

## Start the demo

```sh
bash scripts/cloud_demo.sh
```

What happens, so nothing surprises you:

- It builds a throwaway home under /tmp, seeds the fictional fixture
  corpus (12 synthetic stories - none of the text is real reporting),
  runs the real gist pipeline over them, and serves the cloud binary on
  http://127.0.0.1:8182 (plus a loopback admin port).
- No real token is needed. Without `OPENROUTER_API_KEY` the gists are
  extractive (chosen from the stored text by code; the card and story
  page say so with a "code" badge). With the variable set, the same
  bounded jobs may use the real allowlisted OpenRouter endpoint - at most
  6 model gists per day, the demo's own cap.
- It also starts a loopback mock provider to show the provider contract
  (a gist-shaped reply, and an Authorization check that never reveals the
  value). The demo never points the app at the mock: the provider
  allowlist is a security property the demo does not weaken.
- When you press Ctrl-C, everything stops and the temp home is deleted.
  The live data dir is never touched, and no server is left running.

Open the URLs the demo prints: feed, topics, search, about (and privacy,
linked from the footer).

## The walkthrough

Work through each item in a normal browser window.

- [ ] **The feed looks like gists and links.** Every card carries a short
  summary (the gist), the publisher, the time, the topic, and a title
  that opens the story page. There are no images anywhere, no save or
  listen buttons, nothing that keeps you pulling.
- [ ] **The nav has only four items:** Feed, Topics, Search, About. No
  Saved, no Sources, no Settings. Those routes 404 on the cloud build.
- [ ] **A story page links out and has no full text.** Open any story:
  you get the title, source, time, topic, the gist, and a "Read at
  source" button that opens the publisher. The article itself is not on
  the page - the service keeps the gist and the link, not the text.
- [ ] **About explains the site.** /about says what this is, how a gist
  is made, what the service never does, and privacy in plain words - and
  it links to the local reader download ("Download the local reader").
  /privacy has the full plain-language list.
- [ ] **The topic filter persists.** On /topics, tick one or two topics:
  the cards filter immediately and the chip says what you are seeing.
  Reload the page - your selection is still there (it lives only in your
  browser's localStorage, never sent to the server). "Show all" clears
  it.
- [ ] **No cookies in devtools.** Open devtools (F12) -> Application ->
  Cookies for the demo origin: empty, before and after the walkthrough.
  The Application -> Local Storage pane shows only `rainbow-topics`
  (your topic choice) and theme/layout preferences.
- [ ] **Network tab: no third parties.** With devtools open on Network,
  reload a few pages: every request goes to 127.0.0.1:8182 (the icon is
  an inline data: URL, so there is not even a favicon request). Nothing
  leaves the machine.
- [ ] **Mobile and dark.** In devtools, switch to a phone-sized viewport
  and use the header theme switch (or your OS dark mode): both modes
  read cleanly, nothing overflows.
- [ ] **Speed feels instant.** Pages are server-rendered and sealed; the
  flow check measures first paint under 100 ms on loopback. Browsing
  should feel like flipping through a printed sheet, not loading apps.

## What the fixture corpus is

The stories are clearly fictional (harbour inspections, night bus
trials, a festival, prime conjectures). Titles, sources ("Fixture Wire
(synthetic)") and URLs (`fixture.rainbow.local`) are invented. The demo
exists so you can judge the product's shape, not its reporting; real
sources come with the starter pack at deploy time (C13 onward).

## Sign-off

The plan gates deployment on your approval of this demo (owner approves
before C20). Record the outcome in `docs/build/cloud-worker-notes.md`:

- Date:
- Verdict (approve / changes requested):
- Notes (anything that felt off, even slightly):