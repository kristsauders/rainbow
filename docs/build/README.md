# Build Rainbow with small agents

Read `../../AGENTS.md`, this page, `status.tsv` and **one** packet from [work.md](work.md).
Read only the specification sections named by that packet. `handoff.md` holds current
cross-task facts. Git holds history. The skeleton is the starting point, not a working app.

## Autonomy and boundaries

Agents may choose documented implementation defaults, edit the repo, run ordinary local
checks, and commit on their assigned branch. Do not ask the owner to choose libraries,
colors, thresholds or model weights for the first working build. Use the fallbacks below.
This plan needs no credentials, personal samples, paid endpoints, GPU, shared-service
restarts, host changes, public deploys or changes to repository settings. If the harness
denies an operation, do not bypass it. Use a permitted substitute, or record a precise
blocker and continue with another ready packet. Never publish private artifacts.

Use server-rendered HTML, local CSS and small browser-native JS. Ship the design study
inside the app: Reading view is the default; Index view is selectable in Appearance.
Use the same routes, components, data and actions. Use system font stacks initially and
check light/dark, text-only and image-led layouts. Agents may ship both without claiming
the owner approved either look. Measure first; revisit the stack only if evidence warrants it.

## How to work and hand off

1. Open the registry. Take the first eligible row whose prerequisites are `done` and whose
   files don't overlap active work. One writer owns the integration branch; parallel work
   uses separate branches. On concurrent runners, claim by landing a `doing` row on the
   integration branch before editing; refetch if another claim wins. Never infer completion
   from a branch, chat transcript, or files alone.
2. Scope one packet to one contract and one checkable change. Put test cases in the crate
   or shared fixture set named by the packet. Use offline fixtures by default; all network
   benches and live health probes are explicit and bounded. Keep stable IDs, APIs and
   migrations compatible with already-landed work.
3. Run the packet checks plus the workspace checks in `AGENTS.md`. Mark `done` only after
   implementation and evidence are on the integration branch. The registry records the
   claim, dependencies, status and evidence pointer; use a test name and evidence path or
   a test name and implementation commit, not “passes”. If verification fails, keep the
   packet open. A release gate can only pass after its upstream changes are integrated.
4. Record at most a few bullets in `handoff.md`: durable contract changes, what failed and
   where to pick up. Move lasting rules into the canonical spec or an ADR and trim the
   handoff. Record partial work via a branch and commit pointer, or release the claim.
   If a claim is abandoned, the coordinator checks its branch and reopens it; do not
   silently overwrite work. `blocked` requires an exact dependency or environment cause.
5. To split or add work, append a new stable ID, a short objective, prerequisite IDs,
   affected area, and a testable acceptance check to `work.md` and `status.tsv`. For a
   required repair, add it as a prerequisite of the affected open gate. Never remove a
   failed acceptance test or lower a release bar to make the queue green. Track nice-to-haves
   after V1, with no dependency from first release work. W00 adds registry validation.

## What counts as first working v1

**R00** verifies an installed Rust binary with an empty temporary data folder. Start on
loopback, ingest through the real fetch/extract/store paths, read a prepared endless feed
and open a story, see why it ranked, follow evidence, search, save, listen, ask and research,
return to the same place, restart and restore. Exercise figures, corrections, trends, and
bounded discovery and learning. Test concurrent ingestion and an unavailable optional
provider. An empty database should explain setup and progressively populate.

For R00, record the exact command, build, fixture size, browser version, machine and
network profiles, cold/warm split and result per budget. Time first visible content,
not only shell paint. Use at least 100 page timing observations per profile and 1,000
prefetch opportunities across repeated 500-story traversals for the readiness target.
Report each layout separately. A missed required budget becomes a linked repair task.

Two complementary runs: reproduce everything in deterministic CI, then run a clean-machine
release smoke with permitted public feeds and production providers. Local credential-free
baselines are lexical retrieval with extractive cited answers/research using stored
passages, and a real local speech provider (Piper with a documented redistributable test
voice or a packaged offline speech engine). A fake waveform or canned answer is not a
release pass. A model is optional for reading, but the model-backed path also needs a
real, separately reported smoke using a compatible locally eligible endpoint. If none is
available, report that readiness as unverified; do not stall the local release or pretend
it passed. Network/provider outage is signed off only as degraded operation, not live success.

R00 gates the release on deterministic integration, secure defaults, real local speech,
portable restore and documented measured budgets on a named desktop/mobile-emulation
profile. Physical phone and owner feedback are tracked separately. No paid or logged-in
option is required. Do not claim you shipped features outside this profile; keep optional
adapter conformance and live readiness separate. R01 onward keeps agents useful after V1.
