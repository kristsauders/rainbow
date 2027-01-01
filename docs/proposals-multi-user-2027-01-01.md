# Proposal: multi-user Rainbow (2027-01-01)

Status: proposal only, no code written. Nothing here is decided; the owner
picks it up or drops it. It subsumes the open LAN mutation auth question
(T06): accounts replace loopback trust on mutations. **2027-01-01 update:**
the owner is converging on a simpler split instead, an anonymous free cloud
feed (no accounts, no paid tier) plus a full-featured local reader, so this
account/paid path is deferred; see `docs/cloud.md` and `docs/legal-notes.md`.
It remains the path to tier 3 (account) feeding tier 4 (paid ask) if the
product ever grows past that. Read `docs/cloud.md` (cost baseline) and the
schema below first.

## Current state

The schema splits cleanly into a world layer and a reader layer, and today
there is exactly one reader with no key on any of it:

- **World layer (shared by nature):** `stories`, `sources`,
  `story_summaries`, `story_comparisons`, `story_figures`, `assets`,
  `embeddings`, `candidates`, `cluster_judgments`, `jobs`. Content about the
  world, produced once per story by the fetch/cluster/summarize pipeline.
- **Reader layer (today global, single row set):**
  - `seen(story_id PK)`, `saved(story_id PK)`, `reads(story_id PK)`
  - `preferences(topic PK)`, `feedback(id PK, story_id)`, `diary`
  - `feed_visit(singleton PK)` (the sealed visit's pinned page ids)
  - `budget_claims(task, day PK)`, `listen_cache(key PK)`
- **Auth:** loopback peers are trusted for mutations; non-loopback peers get
  pairing codes for media assets only. Pairing identifies a device on a
  network, not a person. There are no accounts, no sessions, no passwords.
- **Ranking:** significance is global and fixed; the learned delta comes from
  this reader's `preferences` and feedback, computed per feed call. Sealed
  pages pin the order for one visit.

## Goal and non-goals

**Goal:** one instance, several people, each with a private taste graph,
private seen/saved state and private ask history, sharing one world feed so
the expensive content work is paid once.

**Non-goals:** open signup (invites only, initially); social features (no
follows, comments or sharing between users); hosted SaaS positioning;
replacing the extractive fallback; any change to ranking philosophy (the
north star survives only if taste stays strictly per-user).

## Proposed shape

### 1. Auth layer

```sql
CREATE TABLE accounts(id INTEGER PRIMARY KEY, handle TEXT NOT NULL UNIQUE,
  secret_hash TEXT NOT NULL, created INTEGER NOT NULL, disabled INTEGER NOT NULL DEFAULT 0);
CREATE TABLE sessions(token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL,
  expires INTEGER NOT NULL);
```

- Invite codes mint accounts; no email infrastructure is required (invites
  are strings the owner hands out, or a short setup page).
- Sessions are HttpOnly Secure cookies; mutations require a live session.
  Loopback trust goes away or becomes "the first account owns the box";
  pairing stays as a device convenience on top of a session, not instead
  of one.
- `rainbow init` creates the owner account; existing single-user data
  migrates into it (phase 2).

### 2. Schema split (additive where possible, rewrites where not)

The per-story tables take a composite key; SQLite cannot `ALTER` a primary
key, so those three are table rewrites through the existing idempotent
migration helper pattern (`PRAGMA table_info` + rebuild), same style as
`x02_asset_alt_column_is_added_to_an_old_db`:

```sql
-- rewrite: new PK, backfill to the owner's user_id
seen(user_id, story_id, revision, last_at, PRIMARY KEY(user_id, story_id))
saved(user_id, story_id, saved_at, PRIMARY KEY(user_id, story_id))
reads(user_id, story_id, revision, last_at, PRIMARY KEY(user_id, story_id))
-- rewrite: composite key
preferences(user_id, topic, weight, updated, PRIMARY KEY(user_id, topic))
-- additive
feedback(..., user_id INTEGER NOT NULL DEFAULT 1)
diary(..., user_id INTEGER NOT NULL DEFAULT 1)
-- rewrite: singleton becomes per-user
feed_visit(user_id PK, ids TEXT, created INTEGER, since INTEGER, fingerprint TEXT)
-- additive, user-scoped tasks only
budget_claims(task, user_id, day, used)  -- story-scoped tasks keep (task, day)
```

`listen_cache` stays shared: TTS segments are content-derived, not
preference-derived. `browser_log`, `experiments`, `maintenance` stay global
ops tables.

### 3. Per-user read layer

- Ranking: significance stays global; the learned delta reads the caller's
  `preferences`/`feedback` rows. One shared story pool, N private orderings.
- Sealed pages become per-user (`feed_visit` row per user), so prefetch work
  multiplies by user count. Pages measured at ~27 ms, so this stays cheap
  for a long time.
- Ask/research history and streams are per-user.

### 4. Budgets split two ways

- **Pooled, story-scoped:** cluster, summary, figures, comparison. One story
  is summarized once no matter how many readers; the daily cap bounds the
  shared bill.
- **Per-user, user-scoped:** ask, research. Each user gets a daily cap so
  one person cannot drain the pool or the model budget.

### 5. Admin

- CLI: `rainbow users add|disable|delete|budget`. Delete removes the
  user's rows and keeps the world feed intact (right-to-erasure shape).
- `/stats` gains per-user budget and activity views, gated to the owner
  account.

## Cost and scaling

Prices and baselines from `docs/cloud.md` and `docs/performance.md`
(checked 2027-01-01).

**The expensive part stops scaling with users.** Story-scoped model work is
paid once per story, not per reader. Ten users on one 2 vCPU / 4 GB VPS
(~$6-12/month) with a pooled ~$20-60/month flash-class API budget works out
to roughly $3-7 per user per month, against $10-30+ each for ten separate
instances. More users do not add fetches, stories or media; reader state is
KB-scale per user.

**Read path scales with requests, cheaply.** Feed pages are ~27 ms and
ranking deltas are computed per call; tens of concurrent readers on one VPS
are fine. Prefetch multiplies by N users and stays small.

**Write path is the real ceiling.** One SQLite writer serializes seen-marks,
saves and feedback. Batched writes (the `/api/seen` transaction precedent)
keep this healthy for tens to a few hundred concurrent users. The honest
trigger to move to Postgres or to shard into per-group instances is measured
write latency in `/stats`, not a guess.

**Storage stays sublinear.** World content and media dominate and are
shared; per-user tables grow with usage, not with the world.

## Failure modes and guards

- **Taste contamination is the core product bug.** If one user's feedback can
  shape another's feed, the instance violates its own north star. Guard:
  ranking reads only the caller's rows; two-user integration tests assert
  user A's feedback never changes user B's order.
- **Session security.** HttpOnly+Secure cookies, hashed tokens, expiry,
  CSRF posture on mutations, rate-limited login. This is the biggest new
  attack surface; it replaces a threat model of "your LAN".
- **Budget abuse.** Per-user caps on ask/research; pooled caps on story
  tasks already bound the total.
- **Erasure and export.** `users delete` removes reader rows; a per-user
  export is a small addition once keys exist.
- **Invite sprawl.** Disabled accounts, not deleted ones, keep history
  auditable; deletion is explicit.

## Phases (each shippable, in order)

1. **Accounts and sessions.** Schema, login, session middleware, invite
   minting, owner account at init. Existing data stays global; no visible
   behaviour change. Gate: all current tests plus auth tests.
2. **Reader-layer isolation.** The table rewrites above, backfill to the
   owner, per-user seen/saved/preferences/feedback reads and writes.
   Isolation tests land here, before any second user exists.
3. **Per-user feed and pages.** Per-user ranking deltas, per-user
   `feed_visit`, prefetch for N users, per-user ask. Two-user end-to-end
   test: same world, different feeds.
4. **Budgets and admin.** Split `budget_claims`, per-user caps, `rainbow
   users` CLI, owner-gated `/stats`, erasure.

Phases 1-2 are prerequisites for any public exposure regardless of whether
the rest ships.

## Open questions for the owner

1. Invite-only forever, or open signup later? (Proposal: invites only.)
2. Secrets: password hashes, or invite-token setup flows with no passwords
   at all? (Proposal: passwords, they fit accounts and avoid email.)
3. SQLite-to-Postgres trigger: measured write latency in `/stats`, agreed
   threshold before phase 3 ships.
4. Does multi-user change the model-endpoint privacy stance (the
   loopback-only guard in `rainbow-llm`)? Sharing a pooled API across users
   means article text leaves the machine once for everyone; that is a
   separate decision recorded here so it is not made by accident.
5. Is this a product direction or a family tool? The answer changes how
   much of phase 4 is worth building.