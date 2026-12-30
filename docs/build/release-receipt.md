# Release receipt

Generated: 2026-12-30T04:28:52.368675+00:00

| Gate | Result | Exit |
|---|---|---|
| fmt | ok | 0 |
| clippy | ok | 0 |
| test | ok | 0 |
| build-registry | ok | 0 |
| clean-smoke | ok | 0 |

## Gaps (separately marked, not blockers for the local release)
- live model providers not exercised (local release uses extractive fallback)
- browser/screenshot and real-phone checks not yet run
- real embedding provider not configured (hashed CPU fallback in use)
- HTTPS/LAN pairing and licensed video playback not yet exercised end to end
