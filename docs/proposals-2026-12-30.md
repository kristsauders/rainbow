# Proposals (2026-12-30)

Owner direction: keep Rainbow tiny, fast, unique, elegant and world-class.
These are ideas worth doing only when measured or chosen; none is a silent
ranking change. Implemented items live in `build/improvements.md`.

## Product and reading experience

- **"Changed since you read it" on cards.** `reads` already stores the opened
  revision. When a corrected story re-enters a fresh visit, show the quiet
  line the architecture promises instead of only the corrected badge. Small,
  high-trust, no ranking change. Confidence: high.
- **"Since you were last here" after an absence.** The design's two-week
  return view ("seven things that lasted, then today") needs a small
  lasting-event signal and a visit gap threshold. It is a product choice, not
  a bug; prototype behind a frozen fixture before choosing.
- **Reading history reset / forget-one-story.** With read memory now powering
  the fresh head, the owner needs an explicit, private way to clear it (or
  exclude a story) without wiping preferences or saved items. Settings/CLI
  command with a diary entry; high trust value.
- **Catch-up as a real state.** S06 shows "You are caught up" when every
  current-revision story is read. A "see all stories again" link (one click,
  resets only this visit) would keep an end-of-feed honest without unread
  counts or badges.
- **Sources: revisit content-fit by topic, not just count.** Thin sports,
  music and ham-radio topics are mostly hidden by the significance scorer,
  so more feeds there would not help until the owner's significance direction
  changes. Better leverage: a "quiet reading" topic that admits essays and
  research (Nautilus, arXiv math) with a separate quality floor, measured by
  an eval first.
- **Synthesis follow-through.** Sentence-level evidence (each generated
  sentence pressable to its exact passage) is the remaining gap between the
  ground rules and the rendered UI; requires generation to carry per-sentence
  citation ids, then a small reveal interaction.

## Security and trust

- **LAN mutation auth (T06).** The live bind is LAN-visible for phone reading.
  Proposal: keep reads open, require a paired cookie/bearer for state-changing
  API routes when the peer is not loopback; default pairing already exists
  for media. Owner choice because it affects phone writes.
- **CSRF checks on state-mutating GET routes.** Normal browsers send
  `Sec-Fetch-Site`; reject cross-site fetches for visit refresh and listen
  cache writes, and move listen cache creation to POST so GET stays pure.
- **Pairing session cookie Secure flag.** Add Secure when the request arrives
  through the documented local TLS proxy or a `secure_cookies` setting, while
  keeping plain HTTP loopback pairing usable.
- **Backup completeness.** Copy `data/assets/` with the SQLite snapshot and
  verify referenced blobs restore; drill the actual scheduled archive rather
  than scratch-to-scratch only.
- **Job result atomicity.** Commit result rows and the lease-checked job
  completion in one transaction per job kind, so a stale worker cannot
  overwrite a reclaimed job's result.

## Design and accessibility

- **44 px touch targets everywhere.** Inputs, header selects, Index actions,
  sheet close and citation summaries still fall below the 44 px rule in
  `docs/ui.md`; enforce via CSS and capture light/dark desktop/mobile
  screenshots after.
- **Publisher alt text.** Carry real alt/caption through asset metadata
  instead of the generic `Story image` alt; fall back to empty alt only for
  decorative media.
- **Listen sentence progress.** Mark the current sentence and let tapping a
  sentence jump; TTS installation remains deferred, but browser speech
  already has segments to render.
- **Sheet gestures.** Swipe down, tap outside, and left/right story
  navigation are specified but absent; add pointer handlers scoped to the
  sheet only, with keyboard parity.
- **Pagination decision.** The feed currently uses Previous/Next links while
  `ui.md` describes one endless feed. Either add a small client fetch of the
  next frozen visit page (preserves the invariant) or record pagination as an
  explicit interim decision.

## Engineering, speed and elegance

- **Split the CLI monolith along real seams, not ceremony.** Keep the pure
  functions in domain crates and move HTTP routing/rendering and maintenance
  into small modules with a store context; do it opportunistically when a
  file's change would pay for the split, not as a stalled rewrite. Each move
  must keep the single binary and all fixtures/tests.
- **Visit ordering cost.** `unseen_ids` sorts all visible rows on a clean
  visit (currently ~1.8k rows, ~1.6 ms). Fine for now; if the store grows,
  persist a ranked id cache invalidated by ingest/read/preference changes
  instead of sorting on every request.
- **Scorer experiments without ceilings.** With Qwen4 essentially free,
  evaluate a local-model second opinion for significance and boilerplate
  removal offline against the existing fixtures and a held-out set; promote
  only if paired uncertainty clears the bar and keep extractive fallback.
- **Backup/DB maintenance in one pass.** Nightly backup, vacuum and drill
  already run quickly after the chunk fix; stream asset files into a
  timestamped bundle and keep retention pruning by timestamp, with an
  archive-restore check as the default drill.
- **Make the demo reproducible.** Keep a tiny `scripts/demo_feed.sh` or
  documented fixture screenshot path so the README's product page can be
  regenerated after UI changes without touching the owner's data.
