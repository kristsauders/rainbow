# OpenRouter pricing snapshot for gist generation (2027-01-01)

Checked 2027-01-01 via public price trackers and OpenRouter's published
list. These are list prices for routing; the C19 bounded eval measures the
real cost/quality with the owner's token before committing. Prices move;
re-check at decision time.

Assumed gist call shape (per story): ~2,000 input tokens (title + trimmed
article ≤ ~6k chars + prompt), ~300 output tokens. One call per story/
cluster; duplicates and unchanged revisions skipped; extractive fallback
when the model is unavailable.

| Model (OpenRouter) | In $/1M | Out $/1M | ~cost/gist | ~$/mo at 500 stories/day | ~$/mo at 1,000/day | ~$/mo at 2,000/day |
|---|---|---|---|---|---|---|
| DeepSeek V4.1 Flash, price-sorted providers | 0.05-0.13 | 0.24-0.59 | ~0.0003 | ~$5 | ~$10 | ~$19 |
| DeepSeek V4.1 Flash, batch route | 0.05 | 0.15 | ~0.00015 | ~$2-3 | ~$5 | ~$9 |
| DeepSeek V4 Flash (prior gen) | 0.09 | 0.18 | ~0.00023 | ~$3-4 | ~$7 | ~$14 |
| Claude Haiku 5.5 | 0.10 | 0.50 | ~0.00035 | ~$5-6 | ~$11 | ~$21 |
| Claude Haiku 5.5 batch | 0.05 | 0.25 | ~0.00018 | ~$3 | ~$5-6 | ~$11 |
| Qwen3.6 Flash | 0.19 | 1.13 | ~0.0007 | ~$10 | ~$21 | ~$42 |
| GPT-5 mini | 0.25 | 2.00 | ~0.0011 | ~$16 | ~$33 | ~$66 |
| Gemini 3.5 Flash-Lite | 0.30 | 2.50 | ~0.0014 | ~$20 | ~$40 | ~$80 |

Small open-weight class (the "qwen4/glimmer-sized" tier), checked the
same day. Vectara hallucination-leaderboard rates for news summarisation
(Oct/Nov 2026 snapshots) included for quality context:

| Model (OpenRouter) | In $/1M | Out $/1M | ~cost/gist | 500/day | 1,000/day | 2,000/day | Summarisation hallucination rate |
|---|---|---|---|---|---|---|---|
| Qwen3.7 Flash | 0.03 | 0.13 | ~0.0001 | ~$2-3/mo | ~$3-5/mo | ~$6-9/mo | not yet benchmarked (Qwen3 family tracks well) |
| Qwen3.5-9B (price-sorted, from $0.0425/0.0625) | 0.085 | 0.125 | ~0.0002 | ~$3-6/mo | ~$6-11/mo | ~$12-19/mo | Qwen3-8B: 4.8% |
| Gemma 3 4B | 0.05 | 0.10 | ~0.00013 | ~$2-4/mo | ~$4-7/mo | ~$8-13/mo | 6.4%, and only 67% answer rate (skips ~1/3 of docs to fallback) |
| Qwen3.5-35B-A3B (the local "qwen4" class) | 0.16 | 1.30 | ~0.0007 | ~$10/mo | ~$21/mo | ~$42/mo | not benchmarked at this size |
| DeepSeek V4.1 Flash (reference, flash class) | 0.05-0.13 | 0.24-0.59 | ~0.0003 | ~$5/mo | ~$10/mo | ~$19/mo | 4.2% |

Small-class takeaways:

- Qwen3.7 Flash and Qwen3.5-9B are cheaper than DeepSeek V4.1 Flash at
  this corpus size (a few dollars a month less), and Qwen3-8B-class
  models score ~4.8% hallucination on news summarisation vs ~4.2% for
  DeepSeek V4.1 Flash: comparable grounding quality at lower cost.
- The absolute difference is small (single-digit dollars/month at
  1,000 stories/day), so quality should decide; the C19 eval should test
  Qwen3.7 Flash, Qwen3.5-9B and DeepSeek V4.1 Flash side by side on the
  fixture corpus with the grounding guards on.
- Gemma 3 4B is cheap but its 67% answer rate means a third of stories
  would fall back to extractive; not a good primary.
- The 35B-A3B class (local qwen4) costs more per token on OpenRouter
  (~$21/mo at 1,000/day) and self-hosting it on the home machine is not
  suitable for the 24/7 cloud service (availability, home-network
  exposure, GPU eviction); it stays a local-reader option (D-track).
- Small-model prices on OpenRouter move often (Qwen3.5-9B changed price
  five times in two weeks); re-check at decision time. The budget cap and
  extractive fallback bound the risk either way.
- Reasoning tokens cost real money: prefer a non-reasoning config or
  disable thinking in the eval (C19).
- DeepSeek V4.1 Flash direct API has peak/off-peak pricing (peak ~2-3x
  off-peak on weekday windows); OpenRouter routing can dodge this by
  picking cheap providers, or schedule the bulk gist job off-peak.
- Cache reads are ~10-100x cheaper than fresh input; repeated prompt
  prefixes benefit.
- First-party frontier APIs (Claude/Gemini/GPT full tiers) are 5-40x
  these costs and are not the plan's route.
- Owner budget decision pending; suggested starting cap ~$25/month on the
  price-sorted DeepSeek V4.1 Flash route, adjustable upward.