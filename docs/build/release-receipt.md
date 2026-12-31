# Release receipt

Generated: 2026-12-31T11:49:53.283658+00:00

| Gate | Result | Exit |
|---|---|---|
| fmt | ok | 0 |
| clippy | ok | 0 |
| test | ok | 0 |
| build-registry | ok | 0 |
| clean-smoke | ok | 0 |
| release-package | ok | 0 |

## Measured budgets (gate durations, seconds)

| Gate | Seconds |
|---|---|
| fmt | 0.3 |
| clippy | 0.1 |
| test | 18.7 |
| build-registry | 0.0 |
| clean-smoke | 2.7 |
| release-package | 0.4 |

## Gaps (separately marked, not blockers for the local release)
- live llama-swap providers not exercised in this receipt (M03/M04 used the recorded deterministic responder; local release uses extractive fallback)
- headless-Chrome screenshots captured for U01/U03 (light/dark, desktop/mobile) but full emulation/accessibility checks not run; real-phone check (R03) needs hardware
- real embedding provider not configured (hashed CPU fallback in use, X03)
- HTTPS transport for LAN pairing not exercised (X01 pairing/asset auth verified over plain HTTP; no TLS crate in offline cache)
- licensed video fixture not served (X02) and TTS deferred by owner (E03)
