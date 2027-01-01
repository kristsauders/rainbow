# Feature experiments — how to test both options

This is the owner's A/B workbench. Every speculative feature in
`docs/build/task-queue-2026-12-31.md` lands behind a `feature.<name> = "off" | "on"`
config key, with **off as the default until the owner picks a winner**. That
means an implementer can ship both paths safely, the live feed stays unchanged,
and the owner can compare them side by side on his own corpus.

## Run one experiment

```sh
cd ~/rainbow
python3 scripts/experiment_run.py --list
python3 scripts/experiment_run.py gravity --seed-db ~/rainbow/data/rainbow.sqlite3
```

The harness opens `/tmp/opencode/rb-exp-<name>/report.html` in the side panel
(or the browser). It:

1. Copies the seed DB into two throwaway homes using SQLite's online backup API
   (committed WAL frames included; the live DB is never written to).
2. Starts two servers on free loopback ports with the scheduler **off**, so
   experiments never call llama-swap, spend model budget, or touch the live
   service.
3. Runs the experiment's probes on both (`/feed`, `/story/<id>`, `/api/story/<id>`,
   `/topics`, `/search?q=...`), records status, bytes, and milliseconds, saves
   the raw HTML snapshots, and captures desktop/mobile screenshots when Chrome
   is available.
4. Writes `report.html` and `report.json` with side-by-side tables, config A/B,
   and simple line-diff counts.

Useful flags: `--probe /feed?page=2`, `--story-id 42`, `--no-screenshots`,
`--base-config path/to/config.toml`, `--scheduler` (only when intentionally
testing scheduled work), `--out /tmp/opencode/my-run`, or
`--a-config a.toml --b-config b.toml --name custom` for an ad-hoc comparison.

The harness tolerates `feature.*` keys before the binary knows them: unknown
keys are non-fatal warnings, so A and B render identically until the flag is
wired. Check the diff count in the report; if it is zero for an implemented
feature, the flag is not wired yet.

## Decision log

Record one line per experiment after testing. A decision here is the authority
to change the default or flip the live config; agents do not do that on their own.

| Experiment | Options | Default until decided | Owner decision | Date |
|---|---|---|---|---|
| `gravity` | off vs on (adjacency ordering) | off | keep on (owner 2027-01-01: feed seems good) | 2027-01-01 |
| `forms` | off vs on (Brief/Long read/Lead) | off | off (owner 2027-01-01: prefers consistency) | 2027-01-01 |
| `quiet_marker` | off vs on ("Earlier than this morning") | off | **removed 2027-01-01** (owner, same day: dividers step back and forth because the order is significance-first; each card already shows its own age) | 2027-01-01 |
| `voices` | off vs on (`voice: source \| system` + font split) | off | keep on (owner 2027-01-01) | 2027-01-01 |
| `charts` | off vs on (code-drawn SVG bars/timeline) | off | **removed 2027-01-01** (owner: overlapping labels/bars, mixed units on one scale make bars uncomparable; grounded typed-sentence number list stays) | 2027-01-01 |
| `ask_questions` | off vs on (suggested questions) | off | keep on (owner 2027-01-01) | 2027-01-01 |
| `ask_stream` | off vs on (SSE streaming) | off | keep on (owner 2027-01-01) | 2027-01-01 |
| `content_visibility` | off vs on (offscreen card skipping) | off | enabled for live testing (owner 2027-01-01); pending | |
| `prefetch` | off vs on (next-page prefetch) | off | enabled for live testing (owner 2027-01-01); pending | |
| `header_autohide` | off vs on (hide on scroll down) | off | keep on (owner 2027-01-01: likes it) | 2027-01-01 |
| `why_view` | off vs on (structured Why this?) | off | keep on (owner 2027-01-01) | 2027-01-01 |
| `mobile_headlines` | off vs on (narrow-screen text-wrap approach) | off | keep on (owner 2027-01-01: likes it) | 2027-01-01 |
| `images` | off vs on (feed lead images) | off | enabled for live testing (owner 2027-01-01); pending | |
| `lemmy_threads` | off vs on (Lemmy thread text via instance API) | off | enabled for live testing (owner 2027-01-01); pending | |
| `significance` | narrow markers vs evaluated broadening | narrow (owner decision 1) | pending | |
| `ask_scope` | global vs story-scoped | global (eval recommends) | pending | |
| `summary_upgrade` | extractive terminal vs upgrade path | terminal (eval recommends A) | pending | |
| `earthsky_split` | single digest vs split stories | single digest | pending | |
| `sentence_citations` | dormant columns vs pressable UI | dormant | pending | |
| `dormant_sources` | keep vs remove 2 silent feeds | keep | pending | |
| `lan_mutations` | open LAN writes vs paired writes | open (T06) | pending | |
| `secure_cookies` | plain vs opt-in Secure behind TLS proxy | plain | pending | |
| `tts_engine` | browser speech vs espeak-ng / piper | browser speech | pending | |
| `pushed_history_ip` | accept vs rewrite public history | accept (recommended) | pending | |

## Live-service testing round (2027-01-01)

Owner asked to test experiments on the real service from his phone instead
of the command line, so nine visible flags are flipped on in the live
`data/config.toml` `[feature]` section (backup: `config.toml.bak-20270101`):
`gravity`, `forms`, `quiet_marker`, `voices`, `why_view`, `header_autohide`,
`mobile_headlines`, `ask_questions`, `ask_stream`. Skipped: `charts` (only
visible on stories with stored numbers), `prefetch` and `content_visibility`
(perf-only, invisible). Owner records keep/drop per experiment after
testing; each flag flips independently. Same-day outcomes: `charts` and
`quiet_marker` were removed outright (see docs/decisions.md), the rest are
kept pending further testing.

## T96 findings — mobile headlines (2026-12-31)

At 390 px the feed column is ~358 px. Measured on a frozen nine-story
fixture (mix of short and long headlines) with per-line Range widths in
headless Chrome 159, before/after screenshots in
`/tmp/opencode/rb-exp-mobile_headlines/report.html`:

| Approach | Wrapped heads | First-line fill | Last-line fill | Notes |
|---|---|---|---|---|
| `balance` everywhere (default) | 5 | 60-99%, uneven | 80.8% avg | lines equalized and stop short of the margin; a 3-line head measured 59.8/74.8/57.7% and reads as a compressed block hugging the left |
| `wrap` on phones | 5 | 90-99% | 64.2% avg | lines fill the column; the last line falls ragged, the way a narrow-column newspaper sets heads |
| `pretty` on phones | 5 | 90-99% | 67.3% avg | same fill as `wrap` plus an orphan fix on the last line (3-line head: 90.2/68.4/35 vs 90.2/82.4/19.7) |

`pretty` is Chrome/Edge 117+ and Safari 26+; Firefox does not support it
and drops the declaration, which would leave the base `balance` in place —
the very problem being fixed. The shipped rule therefore uses the cascade:
`text-wrap:wrap;text-wrap:pretty` inside `@media(max-width:700px)` on the
`rb-mh` body (flag on). Firefox keeps `wrap`, Chrome/Safari 26 use
`pretty`. Desktop (>700 px) keeps `balance`; at 1280 px the computed
`text-wrap` is still `balance`. No horizontal overflow at 390 px or at the
195 px viewport that equals 200% zoom, where the headlines stay readable.

Recommendation for the owner: flip the default to on. The decision stays
`pending` in the table above until the owner records it.

## Rules for implementers

- Add the new `feature.<name>` key to `KNOWN_KEYS` in
  `crates/rainbow-config/src/lib.rs` (task T63) and add a pure accessor
  `feature_enabled(entries, name)` that returns `false` unless the value is
  `"true"`, `"1"`, or `"on"`. Unknown or absent means off.
- Register each new experiment in `EXPERIMENTS` in `scripts/experiment_run.py`
  and in the table above. Keep probes cheap and deterministic.
- Both branches must use the same stories, ranking order, actions, and CSP.
  A feature flag must never weaken a fetch guard, access rule, grounding check,
  or privacy limit.
- Ranking or threshold features (`gravity`, `forms`, `significance`) also need a
  frozen-day evaluation in `docs/eval-*.md` and a `docs/decisions.md` entry
  before any default change.
- When the owner records a decision, the implementing task becomes: set the
  default, remove the losing branch if asked, update tests and docs, and re-run
  the full check suite.
