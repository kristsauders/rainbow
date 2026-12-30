# Second design review, 2026-12-29

A fresh reviewer read the brief, design v0.2, the decision log, the config,
the prompt and the skeleton, then tested the outside assumptions. This file
records what was wrong and where v0.3 answers it. It is history: do not
update it as the design moves on.

## Verdict

v0.2 has sound engineering instincts, and its best ideas survive: immutable
snapshots, raw capture, dwell as a weak signal, evidence kept forever,
read-only agent tools. It has three deeper problems.

1. **It describes a very good aggregator.** The brief asks for a humane way to
   see what is happening across humanity. v0.2 says a lot about what the system
   refuses to do and little about what a good half hour with it feels like.
2. **It contradicts itself**, because v0.2 was patched into v0.1. Agents
   building from it would have implemented both versions.
3. **It puts taste last.** The design system was in the final milestone, under
   "polish". In this project it belongs in the first.

## Checked against the world

Tested from this machine on 2026-12-29.

| Assumption in v0.2 | What we found |
|---|---|
| Reddit public JSON is a v1 source | **Dead.** JSON returned 403, RSS returned 404, and robots.txt disallows everything. An independent tracker (quarralabs.com/reddit-data-access) reports no logged-out route from Reddit works, new API requests closed on 2026-10-31, and remaining public API access ends in March 2027 |
| "Official Reddit API later" | Not realistic for a new personal project, for the same reasons |
| `llm.embed` through llama-swap | llama-swap serves no embedding model. Clustering, novelty and semantic search had nothing to run on |
| Defer when the interactive model is "busy" | `/running` shows which model is loaded, not whether anyone is using it |
| Piper voice `en_US-lessac-medium` | Not found in the local Piper folder, which has `ryan-high` and `bryce-medium` |
| CI | Passing, but it tests empty crates |

These answered without an account: Hacker News, Lobsters, Bluesky's public API,
Mastodon link and tag trends, Lemmy, Wikipedia pageviews and featured content,
arXiv, NASA, USGS, BBC, NPR, Al Jazeera, Quanta and the Met collection. Bluesky's
trending endpoint is in its `unspecced` namespace, so it may change. The old APOD
feed address now lands on a web page, so the current one must be found.

## Contradictions

| # | Problem | Fixed in |
|---|---|---|
| C1 | Credibility was a ranking multiplier in §6 and forbidden as one in §6.2 | design §5 |
| C2 | Multiplying by affinity means a major event in a topic the user never taps scores near zero. This is the filter bubble the brief wants to escape | design §5 |
| C3 | The first page request built the snapshot, putting ranking on the read path that must be instant | architecture §5 |
| C4 | Snapshots pinned story ids but not content, so text could still change under the reader | architecture §3 |
| C5 | Clustering needed entities from the LLM, but ran before the LLM and had to work without it | architecture §4 |
| C6 | "Retention never deletes evidence" against "items expire after 180 days" | architecture §3 |
| C7 | `panic = "abort"` against "one bad source never blocks others". One parser panic would kill the server | Cargo.toml, architecture §2 |
| C8 | Header-only auth cannot work in a browser: page loads, images and audio cannot send that header | architecture §7 |
| C9 | The browser decision relied on "the user's own session"; the mechanics forbade it | architecture §6 |
| C10 | Up to 200 items a minute against 2M tokens a day. Summarizing every item could never fit | architecture §4 |
| C11 | The example config named one machine's models, in a project meant to be movable | config/ |
| C12 | No crate owned the scheduler, jobs or orchestration, though the brief names an orchestrator | `rainbow-engine` |
| C13 | Seven decisions appeared twice in the log and were marked accepted before the user had confirmed them | decisions.md |

## Gaps in thinking

**Attention.** Infinite scroll sat beside "attention is a budget". Endless feeds
exist to remove the moment when you would decide to stop. The brief asks for
effortless scrolling, which does not require endlessness. The Reuters Institute's
2026 report puts news avoidance at 42%, and its research links avoidance to news
that feels overwhelming. An honest place to stop is a core feature.

**Navigation.** Five lanes make the user choose a feed before reading one. The
brief says he should not have to think about navigating.

**Machine voice.** Published testing led by the EBU and BBC found a significant
issue in 45% of AI assistants' answers about news, with sourcing the largest
cause at 31%. That tested assistants, not a pipeline like ours, but it is a clear
warning. v0.2 let a small model write every headline and summary, with no check
that the source supported them.

**Perspective.** Grouping by "stance" invites left/right labels and forced
symmetry. Readers need to know what is agreed, what is disputed, who says so, and
what only one source claims.

**Tone.** Nothing stopped a massacre from sitting directly above a gadget review.
Editors think about adjacency; feeds do not.

**People.** News is full of private people on the worst day of their lives. v0.2
planned entity pages for everyone.

**Injection.** Wrapping text in tags lowers the risk but does not prevent
injection. The defense that holds is limiting what a fooled model can do.

**Research.** The brief asks for fuller research. The v0.2 agent could only reread
what was already collected.

**The name.** The last review suggested making the spectrum literal in the UI.
That was poor advice, and v0.3 withdraws it.

## Hardest to get right

1. **Judging significance.** There is no ground truth, and every proxy has a bias.
2. **Story identity**, particularly slow stories that change shape over weeks.
3. **Faithful summaries** from small local models, and knowing when to stay quiet.
4. **Visual restraint.** Agents drift toward more badges, colors and cards. Only
   the owner can approve the look.
5. **Feeling instant** on a real phone over real Wi-Fi.
6. **Learning without narrowing**, from one person's sparse signals.
7. **Extraction** across the long tail of the web.

Virtualized scrolling leaves this list. An edition with an end is small enough
for the browser to handle natively.
