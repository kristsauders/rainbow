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

Notes:

- DeepSeek V4.1 Flash direct API has peak/off-peak pricing (peak ~2-3x
  off-peak on weekday windows); OpenRouter routing can dodge this by
  picking cheap providers, or schedule the bulk gist job off-peak.
- Reasoning tokens cost real money: prefer a non-reasoning config or
  disable thinking in the eval (C19).
- Cache reads are ~10-100x cheaper than fresh input; repeated prompt
  prefixes benefit.
- First-party frontier APIs (Claude/Gemini/GPT full tiers) are 5-40x
  these costs and are not the plan's route.
- Owner budget decision pending; suggested starting cap ~$25/month on the
  price-sorted DeepSeek V4.1 Flash route, adjustable upward.