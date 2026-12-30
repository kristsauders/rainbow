# Repeatable model selection

Model routing is a release artifact, separate from personal preference learning.
Evaluate a model **for a role**, against the current route and a cheap baseline.
Keep the incumbent if results are inconclusive. A new listing or a higher aggregate
score alone does not qualify a route. All commands below are implementation targets.

## 1. Inputs and execution

- `rainbow eval run --suite PATH --candidates PATH --out DIR`: run the production
  adapters, prompt rendering, parsers, validators and tool boundaries with fixture
  evidence. An explicit allowlist governs candidate endpoints; offline CI uses
  recorded and deterministic responders. Discovery lists available candidates only.
- `rainbow eval compare --baseline DIR --candidate DIR`: compare paired cases and
  emit machine-readable results plus a readable report with a verdict per role.
- `rainbow eval recommend --comparison FILE`: produce a proposed route file. Applying
  it is a separate operation; `rainbow eval promote` may run unattended only for
  locally preauthorized routes that pass every gate below. Retain a last-known-good
  route and support atomic rollback per role.
- A suite manifest pins case IDs, split, role, license, prompt/schema/scorer versions,
  repetition count, limits and rubric. Candidate records pin provider, advertised
  model ID and revision or digest when available, quantization, context, decoding
  settings and seed support. Report unknown metadata honestly. An unknown or changed
  route identity is advisory only until pinned or verified by the configured operator.
- Pin machine class, backend/runtime version, device, concurrency and timing method.
  Interleave incumbent and challenger on the same inputs in a controlled order.
  Record warm and cold separately; don't force cold loads on shared services.
  Default live comparisons use warm, serial traffic in an isolated slot or an explicit
  benchmark window. Skip and record resource contention or missing candidates.

## 2. Roles and evidence

| Role | Scored against | Safety or accuracy gate |
|---|---|---|
| Summary | material fact coverage, readable brevity, preserved uncertainty | no material unsupported claims, altered numbers or attribution on critical fixtures |
| Topic/entities | per-class precision/recall and unknown handling | no private-person profile or sensitive inference |
| Same-event adjudication | pair decisions and false merges measured separately | no false merge on critical near-neighbor cases |
| Claim comparison | attribution, contradiction vs uncertainty, coverage | no fabricated disagreement or false corroboration |
| Ask / Research | evidence-supported answers, useful abstention, retrieval and citations | no out-of-scope tool actions or unsupported material answers on critical cases |
| Embedding | same-event candidate recall, retrieval ranking, multilingual slices | no cross-model vector comparison; reindex before switching |
| Speech | pronunciation fixtures, missing clauses, time to first playable audio | full script preserved; no external request without opt-in |

Synthetic and openly licensed cases have explicit evidence and labels for impossible,
ambiguous and misleading inputs. Development cases can be used to tune. Held-out
cases are never included in examples, prompts or tuning; retire exposed cases and
version their replacements. Scorers first check schema, exact evidence, policy and
limits. Use annotated rubric labels for semantic checks; a pinned judge can assist
when calibrated against independently labeled cases and presented in blind order.
Judge-only claims or disagreements that could change the verdict yield **inconclusive**.

## 3. Speed, quality and promotion

Record wall time, time to first **validated** visible unit, p50/p95, tokens or audio
seconds, retries/timeouts, load failures and memory where observable. Count failed
cases in quality and timeout rates; do not drop them from speed reports. Report sample
sizes and uncertainty, per important slice as well as overall. Defaults for unattended
promotion: at least 30 distinct held-out cases per role, including ten critical cases,
three live repetitions for stochastic routes, zero critical failures, no material
quality regression by a paired 95% interval, and a meaningful win: at least 10% lower
warm p95 with no quality regression, or a clearly better quality result within the
role's latency/resource budget. Set the allowed quality margin and required slices in
the suite **before** running; absent margins or insufficient evidence block promotion.
Three repeated runs of a case do not count as three independent cases. Thresholds are
starting policy, not evidence of real-world error rates.

Replay candidate output before shadow evaluation; run shadows only on permitted data
and within a separate budget. Canary approved candidates on bounded background work
first, or on a synthetic interactive trace for Ask/Research. Pin in-flight jobs to the
old route. Revert on a critical failure, error-rate or latency breach, or incompatible
output. Persist per-role evidence and chosen route with the suite, prompt and model
versions. Never promote a cloud endpoint, new data-sharing policy or unknown model
automatically. Leave production unchanged when resources or labels are missing.

Raw outputs and real reading data stay in local artifacts; public reports include
only synthetic cases and sanitized aggregate results. Replay every code change offline.
Schedule live runs only when configured, on new candidate versions or a suite change.
