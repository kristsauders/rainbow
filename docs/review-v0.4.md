# Fresh review of v0.4

Reviewed the founding brief, product and architecture specs, learning and UI docs,
configuration, prompts, and the workspace. This is a design review, not evidence
that a scaffold feature works. The original brief remains unchanged.

| Finding | Change in this pass |
|---|---|
| An owner-selected visual direction, a phone benchmark and a 14-day personal trial could each block agents indefinitely. | Ship two visual directions in the app on one implementation with reproducible browser checks. Physical-device results and personal feedback are follow-up work. |
| Prefetch was undefined: a prefetched page could change after a client received it, and a request could do ranking despite the read-path promise. | A page seals at first delivery, including prefetch. Active pages are immutable; a short transaction selects and seals prepared data. No request-path composition. |
| “Always resume” conflicts with starting a new feed after 30 minutes, and pixel equality across different screens is impossible. | Resume an accessible saved anchor; refresh explicitly. Same-layout pixel and focus checks; semantic anchor on a different layout. |
| Daily caps, topic caps, adjacency and freshness can conflict with major events first. Volume across outlets can turn wealthy countries or syndicated copy into a proxy for importance. | Separate significance from attention, state the order of precedence and record fallbacks. Unknown source independence stays unknown. |
| Confirming that a citation exists does not establish entailment. Changes or retractions can make an earlier answer actively misleading. | Require abstention and semantic evals, publish only validated answer units, and overlay correction notices without rewriting pinned cards. |
| “Self-improvement” could turn vague clicks into policy, or consume the same benchmark until it overfits. | Start with deterministic local preference updates and bounded source trials. Defer optimization with weak evidence; distinguish development data, regression cases and held-out promotion cases. |
| “Fastest model” is meaningless without a role, inputs, hardware, provider and load conditions. Benchmarks can evict live work. | Add a versioned role-based evaluation and promotion contract that operates on isolated or explicitly eligible resources. |
| A deployable binary and a real model/TTS run were conflated with accounts, drivers and downloads the agents may not have. | Define a complete local release profile with real credential-free evidence paths and a deterministic offline suite. Optional integrations have a separate readiness record. |
| A long task list without atomic completion, dependencies or evidence would burn small-agent context on repeated archaeology. | Add bounded work packets, a checked dependency registry, and a resume and repair protocol. |

The toughest parts remain separating similar stories from genuine updates, showing
disagreement without false balance, and measuring whether the feed was worthwhile
without rewarding attention. The fixtures deliberately exercise those before broad
source coverage or heavier personalization. The product should be satisfying even
with sparse coverage: a good source and a precise explanation matter more than a
full viewport or a confident synthesis.
