# Security review, second pass (2026-12-30)

R2 standing review, focused on the day's changes plus a regression sweep.
Threat model unchanged: feed input, URL input, browser/phone access on the
LAN, local files. No code changes required; one known open issue re-observed.

## 1. Today's diffs (fresh eyes)

- **Attribution badge (`ef5942b`)**: the model name goes into a `title`
  attribute through `esc()`, which escapes `& < > "`; attributes are
  double-quoted, so no breakout. Verified live: the badge title renders with
  the escaped model string.
- **G1 revision bounding (`c0ac1df`)**: `bound_story_revisions` is static SQL
  with bound params; `maintain revisions` is a local CLI with no remote
  surface; the scheduler tick logs counts only. Stubbing old bodies cannot
  break citation verification because citations embed their excerpts inline
  in `story_summaries.citations` (checked before the decision was written).
- **J1 figure filters (`dbf377d`)**: pure text classification on stored text;
  figures remain verbatim sentences; no new input surface.
- **J2 forum-thread filter (`13ae56c`)**: host extraction is
  `split("://") -> split(['/', '?', '#']) -> split(':') -> lowercase`;
  trickier shapes like `https://lemmy.world@evil.com/` resolve to the real
  host string and simply miss the forum list (the filter then does not apply
  — a content-quality fail-open, not a security issue; source URLs are
  owner-controlled and pass the private-URL guard anyway).
- **J3 markup (`97af389`)**: kicker/note changes reuse existing escaped
  fields (`esc(&s.source)`, `esc(&s.topic)`, `url_encode` for the href,
  `esc_js` for data attributes). Re-checked the whole article template:
  every interpolated field is escaped or numeric.

## 2. Regression sweep

- Security tests re-run green: redaction, pairing expiry/reuse, cross-site
  refresh, POST-only listen, `private_ips_blocked`, URL guard (userinfo,
  IPv6, private targets), fetch policy, add-source guard.
- FTS query handling re-checked: `keywords()` strips every non-alphanumeric
  character, interior `"` removed, each term double-quoted, MATCH parameterized
  (`?1`). No FTS syntax injection reachable from user input.
- Live headers verified after the H4 change: CSP (`default-src 'self'`,
  `frame-ancestors 'none'`, `object-src 'none'`), `X-Content-Type-Options`,
  `Referrer-Policy: no-referrer`, `Permissions-Policy`. Host gate: a foreign
  `Host:` header gets 403.
- `scripts/smoke_clean.sh 8317`: ok (init x2, sources, doctor, serve 200,
  backup/restore moved).

## 3. Findings

- **None new.**
- **Known, still open (H7)**: `rainbow doctor | grep -q` reproduces the
  broken-pipe panic ("failed printing to stdout: Broken pipe") during the
  smoke run. Exit codes stay correct; it is cosmetic but noisy in journals.
  H7 in the queue owns the fix.

## 4. Owner decisions unchanged

LAN mutation auth (T06), Secure cookie behind a TLS proxy, TTS install (E03),
significance scorer direction (now with the two-direction evidence from the
J2 eval), EarthSky digest splitting: all remain documented in
`docs/owner-decisions-2026-12-30.md`. Nothing in this pass changes them.