# Current handoff

- Working v1 running: `rainbow serve 0.0.0.0:8181` (RAINBOW_HOME=~/rainbow/data, seeded fixture corpus, 8 stories). Verified 200 on http://192.168.202.132:8181/ on 2026-12-29.
- Implemented in crates/rainbow-cli (std-only HTTP + rusqlite + serde_json, curl subprocess for HTTPS): init/serve/ingest/doctor/backup/restore/ask, RSS/Atom/JSON Feed with SSRF guards, sealed feed pages, Reading/Index layouts, System/Light/Dark, story sheet, search, saved, Why, extractive Ask/Research.
- Next: W01 and W06 (prerequisites satisfied). Gaps: offline speech is browser speechSynthesis only; model-backed Ask/Research not yet wired; real feeds need add-source.
- Live feeds, benchmark routes and private artifacts are runtime inputs, not fixtures to commit. Runtime DB in data/ is gitignored.
