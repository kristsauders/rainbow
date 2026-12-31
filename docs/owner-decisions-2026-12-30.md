# Open owner decisions (2026-12-30)

Kept short and current. Each item is a real choice for the owner; agents do
not implement any of these without a clear answer. Everything else proceeds
under the documented defaults.

## 1. Significance scorer direction

- **Decision needed:** how much non-major-event content the feed and topic
  pages should show.
- **Evidence:** `docs/eval-significance-2026-12-30.md`. The major-event marker
  list (ceasefire, war, election, president, ...) scores 1,150 of 1,700 live
  stories 0, including ~230 substantial articles (NSO exploit analysis, a
  medical study, NFL injury reports), and `feed_order` hides all of them once
  five substantive stories exist. Related finding (2026-12-30, J2 eval
  `docs/eval-community-threads-2026-12-30.md`): the scorer runs the other way
  on community sources too — Lemmy commentary titles ("Ex-CIA officer drops a
  bomb...", "Rubio 'much crazier than most people realize'...") score sig 45-70
  and sit in the feed head next to CBS/PBS wire copy. Any scorer change should
  be evaluated in both directions at once.
- **Options:**
  - A. Keep the current narrow major-event feed (status quo).
  - B. Broaden the marker/score list with an evaluated vocabulary
    (recommended if the owner wants topic depth); ranking change needs an
    eval update and a `docs/decisions.md` entry.
  - C. Keep the main feed as is but do not drop significance-0 stories on
    topic pages (IF topic pages are meant to be complete; the evaluation
    found this alone is a no-op for topics that already have 5+ substantive
    stories, so it only helps thin topics combined with B).
- **Cost/risk:** ranking change; needs a fresh evaluation before and after.
- **Recommendation:** B with a small evaluated list of markers for
  science/health/tech/sports, then re-run the evaluation.
- **Blocked:** any ranking/threshold change; extra thin-topic feeds that
  score 0 (e.g. arXiv math, Nautilus) stay out of the feed until then.

## 2. LAN mutation auth (T06)

- **Decision needed:** whether state-changing APIs (`/api/save`,
  `/api/feedback`, `/api/prefer`, `/api/sources/*`, `/api/reading/reset`,
  `/api/topic/adjust`, `/api/reset`, etc.) require a session cookie when the
  server is bound to `0.0.0.0` for phone access.
- **Context:** today the Host check allows loopback/private LAN, POST Origin
  must match Host exactly (blocks cross-site and cross-port CSRF), and only
  `/media/` requires a live pairing cookie. The live service is bound to
  `0.0.0.0:8181` so the owner's phone can read it.
- **Options:**
  - A. Keep as is (any device on the LAN can mutate; only cross-site
    browser requests are blocked).
  - B. Require a paired session cookie (same one `/api/pair` issues) for
    mutations from non-loopback peers; reads stay open; loopback stays
    frictionless (recommended for shared networks). Phone needs pairing once
    (30 days), then reads and writes work.
  - C. Require a cookie for all non-loopback requests including reads
    (tighter, more friction; phone must pair before reading).
- **Cost/risk:** B breaks writes from an unpaired LAN browser until it pairs
  once; direction of the existing pairing UI is ready for it.
- **Recommendation:** B; do not silently break phone reads/writes until the
  owner chooses.
- **Blocked:** T06 implementation and any LAN face change.

## 3. TTS engine install (E03)

- **Decision needed:** whether to install an offline TTS binary
  (`espeak-ng` or `piper`) or keep browser `speechSynthesis`.
- **Context:** Listen currently uses the browser's speech engine and shows
  the sentence panel; there is no server-side audio file path. `espeak-ng`
  is a small system package; `piper` needs a model download (larger).
- **Options:** A. keep browser speech only (status quo, zero install);
  B. install `espeak-ng` locally for deterministic offline speech; C. install
  `piper` with a local voice model for better quality.
- **Cost/risk:** system package/downloads need owner approval; test TTS
  evidence (E03) stays open until then.
- **Recommendation:** A until the owner wants consistent device audio;
  B if a tiny install is acceptable.

## 4. EarthSky digest splitting

- **Decision needed:** whether a single EarthSky roundup feed item should
  become several stories (one per roundup entry), with heading-aware
  splitting and URL/dedupe rules.
- **Context:** stored digest reads as a long newsletter; the "Read more"
  label is already cleaned at ingest. Splitting changes one feed item into
  many stories and needs stable synthetic URLs.
- **Options:** A. leave as-is (recommended unless it reads badly);
  B. split at headings with stable anchors and side-by-side dedupe tests.
- **Cost/risk:** B changes story counts and identity; needs tests and a
  decision entry.
- **Blocked:** digest split work.

## 5. Secure cookie behind the local TLS proxy

- **Decision needed:** whether to offer an optional `Secure` flag on the
  pairing cookie when Rainbow is reached through the local HTTPS proxy
  described in the architecture notes.
- **Context:** plain loopback HTTP pairing must keep working; current cookie
  is `HttpOnly; SameSite=Strict; Path=/; Max-Age=30d` without `Secure`.
- **Options:** A. keep as-is; B. add an opt-in config/env flag
  (`RAINBOW_SECURE_COOKIES=1` or trusted proxy header) that adds `Secure`,
  leaving plain HTTP unchanged; C. auto-detect `X-Forwarded-Proto: https`
  from the local proxy only.
- **Recommendation:** B as a small optional hardening after owner approval;
  no phone or plain-loopback behavior change.
- **Blocked:** secure-cookie work; T06 can reuse the same session cookie.

## 6. Model summary budget and extractive-gist upgrade (added 2026-12-31)

- **Decision needed:** whether stories that received an extractive gist
  because the daily model budget ran out should be offered a model gist
  later, and whether 500 model summaries per day is the right cap.
- **Evidence (2026-12-31, live DB read-only):** 715 summary jobs for 661
  distinct stories in one day (churn is small: 54 re-runs), 657 gists
  written — 464 model, 193 extractive. The summary budget (500/day in the
  live config) was fully spent; ~36 claims went to model failures or guard
  rejects. A story whose gist was written extractive is never re-enqueued
  for that revision (`enqueue_head_summaries` skips any story that has a
  summary), so late-day budget exhaustion keeps those gists extractive
  until a revision or retention drops them. R1 review risk 5.
- **Follow-up eval (2026-12-31, `docs/eval-gist-budget-2026-12-31.md`):**
  the exhaustion was expansion-driven, not steady-state. Eligible intake
  is ~60-150/day vs the 500 cap; significance-ordered enqueue put 95% of
  today's extractive casualties on low-significance stories; eligible
  coverage is 99.5% (the 2 gaps are eviction fast-fails that re-queue).
  The eval's recommendation on this evidence is option A (keep 500, no
  upgrade path) unless a future expansion pushes intake past ~400/day.
- **Options:**
  - A. Status quo: extractive is terminal for the revision; the owner can
    raise `model.summary.daily_limit` in the live config (the documented
    Qwen4 value is 500; one day's demand was ~660 stories).
  - B. Upgrade path: when a summary job finds an existing extractive gist
    and budget is available, regenerate with the model, significance-ordered
    so big stories upgrade first. Same daily cap, so it does not raise GPU
    use beyond the configured budget — it only reallocates it away from
    first-come-first-served.
  - C. Raise the cap and add the upgrade path together.
- **Cost/risk:** B changes model-usage behaviour (same cap, spread across
  the day); needs a `docs/decisions.md` entry and an eval of gist-coverage
  before/after, including whether upgrade order starves fresh stories.
- **Recommendation:** B, keeping the cap at 500 until an eval shows the
  upgrade path still exhausts it early.
- **Blocked:** the upgrade path itself; `rainbow health` now shows
  `model budgets today: task=used/limit` plus the existing exhaustion
  warning, so headroom is visible while the decision is open.
## 7. The pushed public history contains the home LAN IP (found 2026-12-31)

- **Decision needed:** rewrite the pushed public history to remove the home
  LAN IP, or accept the exposure. (The IP is redacted here on purpose; it
  lives in already-pushed commits - e.g. a262ecb, 8ce6078, e722280 - and in
  the gitignored `public-scan-deny` file.)
- **Evidence:** found in the 2026-12-31 privacy sweep. The tree is clean:
  three test lines and four handoff lines were sanitized the same day, and
  `scripts/check_public.sh` (now in the packet gate and CI) blocks the IP
  and other personal details from re-entering. But `origin/main` on GitHub
  already contains it; local main is 177 commits ahead and unpushed. An
  RFC1918 address is not routable from the internet - what leaks is the home
  subnet and one host, bounded but real (it aids targeted LAN attacks) -
  and the standing rule is that this IP never appears.
- **Options:**
  - A. Rewrite the public history (git filter-repo or BFG, then force-push).
    Destructive and hard to undo; anything already cloned or mirrored keeps
    a copy. Check for clones/mirrors and open PRs before choosing it.
  - B. Accept the exposure; rely on the new scan to prevent recurrence;
    treat the IP as burned (the home subnet can be changed at the router if
    it ever causes trouble).
- **Recommendation:** B unless the owner wants the history clean - the
  address is not reachable from outside the home network, and a rewrite of
  public history carries its own risks.
- **Blocked:** agents will not rewrite history or push without an explicit
  owner instruction.
