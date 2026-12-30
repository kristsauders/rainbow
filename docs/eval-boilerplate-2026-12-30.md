# Evaluation: model-assisted boilerplate identification (2026-12-30)

Question from improvements.md ## Open: after the deterministic cleaner
(doubled bylines, signup lines, "(file photo)" captions), can a local
model identify remaining non-prose paragraphs (photo captions, nav
lines) without flagging real prose?

## Method

`scripts/eval_boilerplate_model.py`. Sampled 15 articles from the live
`article_texts` store (the two known-remainder stories 522 and 812
first, then a spread of the rest; 378 paragraphs total). The
already-loaded local model (strata-qwen4 at the llama-swap loopback
endpoint, temperature 0, JSON-only answers, no eviction) was asked to
quote every non-prose paragraph per article. Its verdicts were compared
with the deterministic cleaner's verdict on the same paragraphs:

- **agree** — both flag or both keep.
- **new-flag** — model flags, cleaner keeps: a candidate pattern the
  deterministic pass misses.
- **false-pos** — model flags a paragraph that looks like plain prose
  (cleaner keeps it AND length > 60 with terminal punctuation): wiring
  a model pass on this signal would drop real content.

The model runs synchronously as a batch; this is a measurement, not a
gate.

## Results

Run 1 (cleaner as of bdb427e):

| verdict | count |
| --- | --- |
| agree | 325 |
| new-flag | 48 |
| false-pos | 5 |
| parse-fail | 0 |

The new-flags split into two classes:

1. **Publisher furniture with stable shapes** (the safe deterministic
   class): BBC Africa social-follow prompts and "Go to BBCAfrica.com,
   external for more news" site-nav lines (stories 177, 178, 256, 523),
   "Video, 00:02:32" player captions (13), "Warning: This story
   contains language..." content warnings (522), "Additional reporting:"
   production credits (11), "Latest <city> News & Headlines" localised
   link blocks (812).
2. **Caption/headline shapes with no safe deterministic rule**: photo
   captions ("Two police images of Joseph Menconi from 2003", 522's
   "Alexandr Wang, chief AI officer of Meta, during the Bloomberg Tech
   conference..."), related-article headline blocks (177/178/179),
   engagement lines ("Are you in Cuba? ... get in touch with us here").
   Short, often unpunctuated, prose-like.

A scan of all 38 fetched articles confirmed the class-1 shapes hit only
boilerplate: 20 paragraphs across 8 articles, zero prose hits.

Run 2 (after wiring the class-1 patterns into
`is_boilerplate_paragraph`):

| verdict | count |
| --- | --- |
| agree | 341 |
| new-flag | 34 |
| false-pos | 3 |
| parse-fail | 0 |

16 paragraphs moved from new-flag to agree. Two of run 1's five
"false-pos" (177 para 18, 178 para 37) were the site-nav/social lines
the cleaner now catches; they were mis-classified in run 1 only because
the heuristic judged them prose-like.

The 3 remaining false-pos are genuine over-flags by the model on
prose-like engagement/related lines (11 para 35, 177 para 17, 178 para
36): a model-only pass would drop real content there without guards.

## Decision

See docs/decisions.md, 2026-12-30 "Boilerplate: deterministic
furniture patterns wired; model pass deferred on false-positive
evidence". The class-1 shapes are wired deterministically; the
class-2 caption/headline shapes stay in ## Open as the model-pass
candidate, with the false-positive evidence above as the reason any
wiring needs a guard (e.g. only drop flagged paragraphs when they also
fail a punctuation/length sanity check, and evaluate first).