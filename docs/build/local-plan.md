# Plan: local Rainbow anyone can download and use (2027-01-01)

Status: plan only, no code written. This is the companion to
[`cloud-plan.md`](cloud-plan.md): the cloud service stays tiny and anonymous;
local Rainbow keeps every feature and becomes a download-and-run reader for
people with no technical background. Cards are in this file, progress in
[`local-status.tsv`](local-status.tsv), notes in
[`local-worker-notes.md`](local-worker-notes.md), nudge prompt in
[`local-nudge-prompt.md`](local-nudge-prompt.md).

Related: [`docs/cloud.md`](../cloud.md), [`docs/legal-notes.md`](../legal-notes.md)
(the local reader is the legally simplest posture), [`docs/ui.md`](../ui.md),
[`docs/decisions.md`](../decisions.md).

## 1. Goals and principles

- **Download, double-click, done.** No terminal, no config files, no admin or
  sudo, no accounts, no telemetry, no unnecessary permissions.
- **Works on almost any computer.** Windows 10/11 x64, macOS 12+ (Intel and
  Apple Silicon), Linux x86_64 (and ARM64 if cheap in CI). No GPU required;
  2 GB RAM machines still run the feed.
- **Useful immediately.** Extractive gists and the feed work with zero setup.
  A model is optional and guided, never a blocker.
- **Guided, not a settings wall.** A first-run wizard asks one plain-language
  question per screen, every option has a default and a one-sentence
  explanation and a preview. Guides replace raw settings for ordinary users.
- **Describe it in your own words.** "Tell Rainbow what you want your feed to
  be like" turns a sentence into a previewed, reversible plan (topics, sources,
  summaries, a daily brief, custom feeds), optionally parsed by the local model.
- **Privacy by default.** Bind localhost only, keep all data in the OS user
  data directory, no external requests except chosen feeds and a model the
  user explicitly configured; a "What Rainbow knows about me" page.
- **Local keeps everything:** images, ask, research, sources/OPML, saved,
  preferences, diary, pairing, all feature flags. Cloud work must not regress
  this (cloud C22 checks the same).

## 2. Current state and gaps

Today: one Rust binary (`rainbow`), CLI init/serve/ingest/sources, TOML
config, browser UI on localhost, fixture and starter pack of 51 feeds, local
model via loopback provider config. Gaps for a non-technical user: needs a
terminal and config knowledge; HTTPS fetch uses the system `curl` command;
no installers, no browser auto-open, no first-run wizard, no guided model
setup or hardware detection, no natural-language setup, no daily brief or
custom feeds, no download page, no auto-update. Tasks below close those.

## 3. Download, install and launch

| OS | Artifact | Install | Data dir (per-user, no admin) | Uninstall |
|---|---|---|---|---|
| Windows 10/11 x64 | `Rainbow-Setup-<ver>.exe` (per-user Inno Setup or MSIX; no UAC) | Run installer; Start Menu + Desktop shortcut | `%LOCALAPPDATA%\Rainbow` | Uninstaller; ask keep/delete data |
| macOS 12+ | `Rainbow-<ver>.dmg` with universal `.app` (Intel + Apple Silicon) | Drag to Applications or open DMG app; signed/notarized if cert, else documented right-click Open | `~/Library/Application Support/Rainbow` | Move app to Trash; delete data folder optionally |
| Linux x86_64/ARM64 | `Rainbow-<ver>-x86_64.AppImage` or `.tar.gz` + `.desktop` | Run AppImage (chmod +x) or extract to `~/.local/bin`; `.desktop` entry | `~/.local/share/rainbow` | Delete binary + data dir |

- Release artifacts carry SHA-256 checksums, signature (minisign/cosign) and
  version/build metadata; a release page shows three plain steps with the OS
  auto-detected and no jargon.
- **Launch behavior:** double-click starts `rainbow` on `127.0.0.1`, picks
  port 8181 if free else the next free port, records it in the data dir,
  opens the default browser at the welcome/feed page. A second launch detects
  the running instance (lock/port file) and just opens the browser. Closing
  is explicit: "Quit Rainbow" control in the UI and optional menu-bar/tray
  item; background auto-start is an opt-in toggle (LaunchAgent / systemd
  --user / HKCU Run), no admin.
- **No runtime dependency on system software.** Replace subprocess `curl`
  for feed fetch and model calls with an in-process HTTPS client (rustls +
  native or bundled roots; streaming/size caps preserved) OR bundle a
  known-good transport. Keep the SSRF guard, redirect checks, timeouts and
  byte limits identical. Measure binary-size impact and set the budget in D22.
- **Auto-update:** on a 24 h interval (and at launch) check the release feed
  over HTTPS; show a quiet banner ("A new version is ready"); on click
  download, verify checksum + signature, back up data, atomic replace, keep
  the previous binary for rollback; never install silently without consent
  (owner can opt in to automatic). No call includes any user identifier.
- **Service lifetime:** runs as the logged-in user; no system service, no
  firewall change, no listening beyond loopback unless the user explicitly
  turns on "Read on my phone" (existing pairing/LAN feature, opt-in).

## 4. First-run onboarding wizard

Triggered when config has no `[onboarding] completed = true`; `/welcome`
stays resumable; "Skip setup" applies recommended defaults; rerun from
Guides. Server-rendered steps (plain HTML forms) so it works without JS;
small JS for live previews only. One question per screen, progress dots,
Back / Next / Skip, plain words, accessible labels, focus management,
light/dark, mobile responsive.

| Step | Question in plain words | Options and default | Explanation | Sets |
|---|---|---|---|---|
| 1 | Welcome | Get started / Skip setup | Everything stays on this computer. No account, no tracking, no ads. You can change all of this later. | onboarding start |
| 2 | What do you want to read about? | Topic list: World, AI & tech, Science, Math, Astronomy, Culture, Community, Health, Education, US, Sports. Pick any; each with "a little / balanced / lots". Default: World, AI & tech, Science (balanced). | Each topic shows two example sources/headlines. More weight moves it up the feed. | preferences topic weights + default source packs |
| 3 | Where should news come from? | Curated packs matching step 2 with feed count + 2 sample names each; recommended selection pre-checked; "Fewer sources" option. 51 verified feeds total. | These are public RSS feeds. You can add or remove any later. | sources install |
| 4 | How should your feed look? | Reading / Index with live preview card; Theme System / Light / Dark with preview. Default: Reading, System. | Reading is a calm serif article list; Index is a compact title-first list. | ui.layout, ui.theme |
| 5 | How much news do you want? | Calm / Balanced / Complete. Default Balanced. | Explains approximate story count and how quickly major vs minor stories appear. | significance/freshness/pacing config (defaults documented; no ranking change without eval) |
| 6 | Which reading aids? | Gists: standard / short / explainer / off (default standard); Lead images: on / off (default on, fetched and stored on this computer, publisher never sees you); Timeline/figures: on/off defaults as current; read-aloud: browser voice note. | One sentence each; privacy note for images; note all offline/local. | summary style, feature flags |
| 7 | Do you want AI help? | Detect hardware summary + recommendation first. Choices: 1) Run a small model on this computer (Ollama) — recommended when hardware fits; 2) Use a model already running here (show detected); 3) Connect a cloud model with a key (opt-in, explains text leaves computer); 4) Not now — plain summaries (extractive). Default = recommendation (4 when <8 GB/no GPU). | No model still gives gists and a full feed. Nothing is downloaded without consent and disk-size shown. | model config/endpoint |
| 8 | Describe your feed (optional) | Text box + 3 examples ("calm feed about AI and science with one daily brief", "education news explained simply, no sports", "AI regulation watch feed"). Shows preview list of changes: "Add topics …; turn on Daily Brief; create feed 'AI regulation'"; Apply / Edit. | Deterministic mapping always; optional local model parses intent; never applies silently. | topics, weight, packs, style, brief, custom feed |
| 9 | You're set up | Button "Start my feed" | Runs first ingest in background, shows progress ("Fetching 12 sources… 37 stories ready") and first cards; link "Change anything in Guides". | onboarding complete |

- State is saved after each Next (resume after closing). Every choice shows
  its default selected; "Skip" keeps defaults. No dead ends, no free-text
  required, no technical terms (no "RSS", "endpoint", "JSON", "embedding").
- The wizard must work on a 1366×768 laptop and a 390×844 phone, keyboard
  only, and with the local model absent.

## 5. Guides: the customization experience

A `/guides` hub replaces the plain settings list for normal users; `/settings`
remains reachable for power users. Cards, each opening a guided mini-flow
with the same one-question-per-screen pattern, defaults, explanations and
live preview:

1. **What I read about** — topics and weights (same as wizard step 2).
2. **My sources** — packs, add/remove URL, health, OPML import/export.
3. **How my feed feels** — layout, theme, pace.
4. **Summaries & aids** — summary style, gists on/off, timeline/figures,
   images (with privacy note), read-aloud.
5. **My AI model** — status, detected hardware, setup/switch/remove (D11).
6. **Daily brief** — turn on/off, time, number of stories, preview (D14).
7. **My custom feeds** — create/edit/remove from a sentence (D15).
8. **Privacy & my data** — "what Rainbow knows about me", export/delete
   (D17).
9. **Health & logs** — ingest/source status, model status, disk, recent
   errors, copy/download redacted log, backup/restore (D18).

Every change is written through the existing validated config/preferences
path and recorded in the diary for undo where applicable.

## 6. Models: detection, recommendation, setup

**Hardware detection (launch/Guide, no telemetry):** OS/arch, CPU cores,
total RAM, free disk, GPU/VRAM (NVIDIA, AMD, Apple Silicon unified memory).
Shows a plain summary, e.g. "16 GB memory, no separate graphics card." No
personal data leaves the machine. Detection is cached per boot and can be
refreshed.

**Recommendation classes (exact model slugs chosen by evaluation in D07,
recorded in `docs/decisions.md`; candidates evaluated on fixture stories):**

| Machine | Recommendation | Approx disk |
|---|---|---|
| < 8 GB RAM, no GPU | No local model by default (extractive); remote API optional; small 1-3B possible but slow | 0-1.5 GB |
| 8-16 GB RAM or 4-6 GB VRAM | 3-4B instruct quantized model | 2-3 GB |
| 16-32 GB RAM or 8-12 GB VRAM | 7-9B instruct quantized model | ~5-6 GB |
| 32 GB+ RAM or 16-24+ GB VRAM, Apple Silicon 32 GB+ | 14-32B quantized model; slower, better summaries | 9-20 GB |

**Setup paths, in plain language, all changeable later:**
1. **Ollama (recommended default).** Detect `ollama` on loopback
   `http://127.0.0.1:11434/v1`. If missing, show the official download page
   with OS-specific plain steps (never run a sudo installer or system
   package). After the user installs, Re-check; offer `ollama pull <model>`
   through the UI with explicit size consent, progress and cancel; no root on
   Windows/macOS; on Linux explain user-level install or let the user point at
   an existing install. List/switch/remove models; test with a tiny request;
   default model marked; never auto-pull more than one.
2. **Already running here.** Probe loopback ports (Ollama 11434, LM Studio
   1234, llama-swap 9292, vLLM 8000, plus custom loopback URL); list models
   from `/v1/models`; select and test; keep `is_local_endpoint` (loopback
   only).
3. **Cloud model with a key (opt-in).** Reuse the C04 remote adapter in the
   local profile, allowlisted host(s), clearly disclose that article text is
   sent to the provider; key stored in the OS keychain where available, else
   0600 file in the data dir; never logged; test connection; monthly/daily
   budget caps. Default off.
4. **Not now.** Extractive summaries; wizard explains everything still works;
   a gentle prompt in Guides can enable later.

**Runtime behavior:** one configured endpoint serves all model tasks
(summary, ask, research, etc.); jobs are asynchronous and the read path
never waits; on failure/timeout/unavailable the existing extractive fallback
runs and the Guide/Health page shows "Model not responding — using plain
summaries". Re-probe every few minutes or on settings change. Support any
OpenAI-compatible loopback model, small or large, including multi-model
setups like Strata/llama-swap if already running; never require them.

## 7. "Describe your feed" and creative extras (bounded scope)

**Describe your feed (D12).** Free-text box available in the wizard and
Guides. Parse to a validated plan:

```json
{
  "topics": [{"topic": "ai-tech", "weight": 2}],
  "exclude_topics": ["sports"],
  "source_packs": ["ai-tech", "science", "world"],
  "summary_style": "explainer|concise|standard|off",
  "pace": "calm|balanced|complete",
  "daily_brief": {"enabled": true, "max_stories": 8},
  "custom_feeds": [{"name": "AI regulation",
                    "include_topics": ["ai-tech"],
                    "keywords": ["regulation", "policy", "AI Act"]}]
}
```

- Deterministic keyword mapping is always available; if a model is configured,
  a versioned `intent@1` prompt produces the same schema (strict JSON, bounded,
  validated, fallback to deterministic on any error). Prompt version recorded;
  eval + decision entry before shipping (G29).
- The result is shown as a readable change list with one-sentence reasons
  ("Add AI & tech, weight lots", "Exclude Sports", "Daily Brief: 8 stories
  at 8:00", "New feed: AI regulation"); Apply is explicit; Undo is recorded
  in the diary; nothing changes silently; ranking rules untouched.

**Daily Brief (D14).** One model-written story each day consolidating the
biggest news: takes the top N (default 8) clustered stories of the last 24 h
with their gists/titles/source links, writes a clearly labelled
"AI-written daily brief from N sources" (headline + short brief + bullet
points each linked to its source story/original), stores it in a `briefs`
table pinned to the day, shown as a card at the top or a `/brief` tab.
Grounded only in stored gists/titles (no new facts; existing validation; links
required), extractive fallback = top headlines list. Once per day (local
timezone, configurable time), budgeted, retries bounded. Prompt `brief@1`
recorded; eval (fixture corpus) + decision entry before shipping.

**Custom feeds (D15).** A user-defined feed from a sentence or from picking
topics/keywords: e.g. "AI regulation in Europe" → name + topics + keywords.
Appears in the nav as a named feed, editable/removable; deterministic filter
over stories; optional daily brief later (out of initial scope). No hidden
ranking change.

**Summary styles (D13).** `standard` (current gist), `concise` (one or two
sentences), `explainer` (what happened + why it matters, grounded), `plain`
(everyday words). Each a prompt variant with version recorded, evaluated on
fixture stories with the existing groundedness checks, decision entry
written; numbers/quotes validation unchanged; selectable per user in wizard/
Guides.

**Out of scope (avoid creep):** accounts/sync, social sharing, mobile native
apps, podcast/TTS expansion, plugin marketplace, autonomous source discovery
in the wizard, multi-user, cloud model hosting by us.

## 8. Privacy, data, health for local users

- **What is stored:** config, SQLite (stories, gists, seen/saved/preferences/
  feedback/diary), local logs, optional backups — all in the OS user data dir.
  No telemetry, no analytics, no accounts, no third-party requests. External
  requests are only configured feeds and the configured model endpoint.
- **Privacy & my data page (D17):** plain list of what Rainbow knows
  (topics/weights, feedback count, stories opened, saved), Export JSON,
  Reset learning, Forget reading history, Delete all data (typed
  confirmation), "no telemetry" statement, LAN/phone toggle explanation.
- **Health & logs page (D18):** last ingest, per-source health, model status/
  endpoint/response time, disk space, backup status, last 20 error summaries
  with plain-language fix, copy/download redacted local log, run doctor,
  "Backup now"; all local only.
- **Error UX:** plain messages with one action (port busy, disk full, no
  network, model not responding, source blocked); never stack traces.
- **Security:** bind 127.0.0.1 by default; keep origin/Host checks; LAN
  reading only via explicit opt-in + pairing codes (existing feature);
  auto-update verifies signatures; model keys stored safely; no secrets in
  logs/exports.

## 9. Build, release, CI/CD, testing

- **CI matrix:** Linux x86_64 + ARM64 (cross or native runner), macOS
  universal (lipo x86_64 + arm64), Windows x86_64. `cargo build --release
  --locked`; tests; artifact with checksums/SBOM/signature; version stamp;
  size gate.
- **Release workflow:** tag `local-v*` or manual dispatch → build all
  artifacts → smoke each on its OS runner (launch binary with temp data dir,
  `/healthz`, `/welcome`, complete wizard via browser/HTTP, feed loads, no
  admin needed) → publish draft/Release with checksums + notes. Signing
  secrets optional: Windows Authenticode and macOS Developer ID/notarization
  if owner provides credentials; otherwise document Gatekeeper/SmartScreen
  behavior honestly. No secrets in PR builds; actions pinned to SHAs.
- **Download page:** static page (can live on the cloud site `/download` or
  GitHub Releases) with OS auto-detect, 3-step instructions, screenshots,
  checksums, FAQ, version; plain language; link to docs.
- **Perf budgets (D22):** binary ≤ 8 MB target (measure after curl removal;
  record if different), cold start to `/healthz` < 500 ms, idle RSS ≤ 50 MB,
  first paint ≤ 150 ms desktop / ≤ 100 ms mobile, page sizes within cloud
  budgets, no admin elevation, no install > 60 s.

## 10. Work packets

Tracker: [`local-status.tsv`](local-status.tsv). Claim lowest-ID eligible
task with prerequisites done; write claim in
[`local-worker-notes.md`](local-worker-notes.md) before editing; evidence
block + mark done only after the full gate. Same rules as the cloud plan:
never weaken guards/privacy, no personal data/secrets in repo, prompts/
ranking need eval + decision entry, feature flags default off, commit locally
and never push or deploy. Here are the cards (also listed one per task in
the tracker):

### D00 — Local tracker validator and gate scaffold
Deps: -. Add `scripts/validate_local_build.py` (parses D-headings here and
`local-status.tsv`, checks ids/deps/status/evidence) and
`scripts/local_check.sh` (temp-home local smoke, grows with tasks; clear
skip on tasks not built yet). Wire into CI. No app behavior change.

### D01 — Cross-platform HTTPS transport without system curl
Deps: D00. Replace subprocess curl for feed fetch and model calls with
in-process HTTPS (rustls) or a bundled guaranteed transport; keep every
fetch guard, redirect check, timeout, size cap and SSRF rule; verify TLS
verification and native roots; measure binary size; tests with local TLS
fixture; no shell invocation. Acceptance: works on machine without curl;
existing fetch tests pass; size recorded.

### D02 — Cross-platform builds, artifacts, CI matrix
Deps: D00. CI builds Linux x86_64/ARM64, macOS universal, Windows x64 with
`--locked`; artifact naming/version; checksums, SBOM, signature hook; size
gate; smoke launch on each runner. Acceptance: artifacts produced in CI,
all smoke tests pass, public scan clean.

### D03 — Per-user installers and launchers
Deps: D02. Windows per-user installer (no UAC, Start Menu/Desktop shortcut,
uninstaller with keep/delete data); macOS universal `.app`/DMG with
Info.plist, signing/notarization path documented; Linux AppImage/tarball +
`.desktop`; per-user data dirs; double-click launch; no admin. Acceptance:
install/launch/uninstall tested on CI runner or documented VM; no elevation.

### D04 — Runtime bootstrap and browser launch
Deps: D03. Auto port selection + lock file + single instance; opens default
browser; data dir creation/migration; localhost-only bind; graceful
shutdown; "Quit Rainbow"; optional per-user autostart toggle; tray/menu-bar
if cheap and size-fits; clean messages for port/disk/permission errors.
Acceptance: clean temp-home launch opens browser and serves feed; second
launch focuses existing; tests.

### D05 — Onboarding wizard framework
Deps: D04. `/welcome` multi-step framework with resume, back/next/skip,
progress, defaults, accessible, light/dark/mobile, first-run redirect,
onboarding state in config, rerun entry. Acceptance: Chrome flow completes
and skips wizard; screenshots; state persists.

### D06 — Wizard content: topics, sources, look, pace, aids
Deps: D05. Implement steps 2-6 and 9 from §4: topics/weights, source packs
with counts/samples, layout/theme live preview, pace, reading aids, finish
with background ingest progress and first cards. Explain every option and
show defaults. Acceptance: wizard changes persist to config; feed reflects
choices; browser flow; no ranking change without eval.

### D07 — Hardware detection and model recommendation
Deps: D04. Detect OS/arch/cores/RAM/GPU/VRAM/free disk without telemetry;
recommend class in §6; `rainbow model detect|recommend` CLI + UI summary;
candidate models evaluated and recorded in decisions. Acceptance: mocked
hardware tests on all classes; CLI output; no personal data.

### D08 — Ollama guided setup and model manager
Deps: D07. Detect Ollama endpoint/binary; guided install help links per OS
(no sudo/system installs); `ollama pull` with consent/size/progress/cancel;
list/switch/delete; test request; loopback only; mock Ollama server tests.
Acceptance: mock server flow pulls/switches/tests; failures show plain
messages; no auto-install.

### D09 — Existing loopback endpoint discovery
Deps: D07. Probe common loopback ports + custom loopback URL; list models;
select/test; keep `is_local_endpoint`; mock endpoint tests. Acceptance:
detects mock servers, rejects non-loopback, works when none found.

### D10 — Remote API opt-in for local
Deps: D07. Reuse C04 allowlisted remote adapter in local profile, opt-in
only; privacy disclosure; key stored OS keychain or 0600 file; test
connection; budget caps; never logged. Acceptance: mock tests; default off;
hidden except in advanced/model guide.

### D11 — "My AI model" guide and status
Deps: D08, D09, D10. Guide page combining hardware summary, current status
(connected/model/response time/fallback notice), setup paths, switch/remove,
test button, recheck. Acceptance: browser flow across mock endpoints;
screenshots; fallback status visible.

### D12 — "Describe your feed" natural language
Deps: D05. Schema + deterministic parser + optional `intent@1` model parser
(validated JSON, bounded, fallback); preview change list with reasons;
Apply + diary undo; prompt version recorded; eval + decision entry.
Acceptance: fixture phrases map correctly; invalid model output falls back;
browser flow.

### D13 — Summary styles
Deps: D05. `standard|concise|explainer|plain|off` prompt variants; version
records; eval on fixtures; decision entry; wizard/Guides option; grounded
guards unchanged. Acceptance: eval table in notes; G29 passes; tests.

### D14 — Daily Brief
Deps: D05. `briefs` table, once-per-day job, grounded prompt `brief@1`
from top N clustered stories/gists, source links, clearly labelled,
extractive fallback, schedule/timezone config, budget, UI card/tab; eval +
decision entry. Acceptance: fixture temp-home brief generated + fallback;
tests; no invented facts.

### D15 — Custom feeds
Deps: D12. Create/edit/delete named topic/keyword feeds from a sentence or
picker; nav entry; deterministic filter; empty state; tests. Acceptance:
browser flow creates feed and filters stories; persisted; removable.

### D16 — Guides hub
Deps: D06, D11, D12, D13, D14, D15. `/guides` cards leading to mini-flows
for all §5 areas, defaults/explanations/previews; `/settings` stays; undo
where applicable; accessible; screenshots. Acceptance: each card flow
tested; no dead ends; existing settings routes still work.

### D17 — Privacy and my data
Deps: D05. Page listing local data, export JSON, reset learning, forget
reading, delete all with confirmation; no-telemetry statement; tests.
Acceptance: browser flow export/reset/delete in temp home; no data leaves.

### D18 — Health and logs
Deps: D05. Page with ingest/source health, model status, disk, backups,
recent plain-language errors, copy/download redacted log, doctor, backup
now; local only. Acceptance: browser flow; log redaction test.

### D19 — Download page and plain-language docs
Deps: D02. Simple download page/README section with OS auto-detect, 3 steps,
screenshots, checksums, FAQ; no jargon; links to releases; update screenshots
if UI changes. Acceptance: page renders light/dark/mobile; links valid.

### D20 — Auto-update check and atomic update
Deps: D03. Check release feed over HTTPS (no user identifiers); banner;
download, verify checksum/signature, backup data, atomic replace, rollback;
opt-in automatic; tests with mock feed. Acceptance: mock update swaps and
rolls back; data preserved.

### D21 — Cross-platform E2E CI
Deps: D03, D04, D05, D06, D19. Run install/launch/wizard/feed smoke on
Ubuntu, macOS, Windows runners; verify no admin elevation, extractive
works without model; artifact verification; screenshots on one OS.
Acceptance: CI green on all three OSes.

### D22 — Local performance and footprint gate
Deps: D02, D04. Measure binary size, cold start, idle RSS, CPU, first
paint, page sizes, wizard weight; thresholds in §9; fix regressions.
Acceptance: script passes and outputs table.

### D23 — Clean-machine acceptance and owner test
Deps: D16, D17, D18, D19, D20, D21, D22. On clean VM/containers without
dev tools: download artifact, install, wizard, feed, natural-language setup,
Daily Brief, custom feed, Ollama/mock model path, privacy page, update,
uninstall. Record checklist + evidence; fix issues. Acceptance: owner can
follow plain checklist with no terminal.
