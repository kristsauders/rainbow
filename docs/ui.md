# Interface design

How Rainbow looks, moves and behaves. The reasons are in `philosophy.md`. The
initial stack is server-rendered HTML, local CSS and small browser-native scripts.
Shared rules apply to both visual directions in §14.

## 1. The feeling

A well-made object that belongs to one person. Think of a good atlas, a museum
label or a well-set book rather than a dashboard, a magazine template or an app
store screenshot. It is quiet at first glance and rewards a closer look.

The coolness should come from precision, speed and restraint.

## 2. The name is not a theme; color is allowed when designed

The name stays out of the imagery: no rainbow stripes, arcs, prisms or
refraction, no spectrum metaphors in the copy, no colorful logo. The name
appears as plain text in the browser tab and on the About page. The app icon
is one simple form, with no letter R.

Color and gradients are welcome when they are tasteful, designed and add value
while keeping the instant feel. What is not welcome is color for its own sake:
random palettes, anything cliché and on the nose, or a hue that codes a
viewpoint. The test is whether the color earns its place and the page still
feels instant.

**The world often supplies the color.** Photographs and figures carry it, and
the interface stays quiet around them. A picture from Mars should still be the
most vivid thing on the screen — but a considered accent or gradient in the
interface is fine when it helps.

Also avoid what currently marks a design as generic: cream paper with a serif and
a terracotta accent, near-black with one neon accent, glass blur, glowing borders,
pill badges everywhere, emoji as icons, identical rounded cards in a grid, and
small uppercase labels above every heading. The Reading layout's warm paper and
serif are the design study's deliberate direction; its accent is one quiet brown
on controls, not a vivid terracotta statement.

## 3. Two voices

This is the central typographic idea, and it does real work.

> **Serif is the world speaking. Sans is Rainbow speaking.**

Publisher headlines, quotes and article text are set in the serif. Summaries,
labels, controls and agent answers are set in the sans. After a day the reader can
tell quoted from generated without a badge or a sparkle icon. If Rainbow has to
write a headline, it is in the sans.

It is an honesty rule, but it is a queued proposal (T82/T83), not a shipped
promise: when those land, every text node from the API carries
`voice: source | system` and an end-to-end test checks the computed font.
Today the distinction is typographic only.

**Choosing the faces.** Two families, both openly licensed and self-hosted. There
is no monospace, because dates and counts are not code. The study compares real
candidates (serif: Source Serif 4, Newsreader, Literata; sans: Instrument Sans,
IBM Plex Sans, Public Sans) on:

- optical sizes, so a 44 px headline and 18 px text both look drawn for the job
- a real italic, and both tabular and old-style figures
- wide language coverage. Šefčovič, Nguyễn and Þórdís must all render properly,
  because getting a name right is basic respect
- file size after subsetting, within the budget in §9

**Setting.**

| Role | Size / line height | Notes |
|---|---|---|
| Lead headline | 34 to 48 / 1.08 | balanced wrapping, slightly tight |
| Headline | 24 to 28 / 1.15 | balanced wrapping |
| Article text | 19 / 1.55 | 62 to 68 characters per line |
| Summary | 17 / 1.45 | 3 lines at most in the feed |
| Meta | 13 / 1.35 | sentence case, never all caps |

Use real quotation marks, dashes, primes and minus signs. Hang the punctuation on
large quotes, avoid orphans, and keep numbers with their units. All text spacing
sits on a 4 px baseline.

## 4. Color and surface

Appearance has independent **Layout** (Reading or Index) and **Theme** (System,
Light or Dark) controls. System is the default and follows OS changes while open.
Persist an explicit choice across reloads and apply it before first paint so dark
users never see a flash of light content. Both dark layouts cover the whole app,
including story sheets, settings, focus rings and media controls. Check
contrast in each combination.

Index is not a density variant of Reading: it carries its own cool paper
surface and steel-blue accent (the Wire direction of the design study), while
Reading keeps warm paper and serif. Each layout has a light and a dark
palette; `scripts/contrast_check.py` measures all four.

Starting tokens, in OKLCH:

| Token | Light | Dark |
|---|---|---|
| `paper` | `0.985 0 0` | `0.17 0 0` |
| `ink` | `0.20 0 0` | `0.93 0 0` |
| `ink-soft` | `0.45 0 0` | `0.72 0 0` |
| `rule` | `0.90 0 0` | `0.28 0 0` |

Each layout carries exactly one quiet accent — a warm brown in Reading, a
steel blue in Index — on controls, badges and figure rules. Body links stay
ink with an underline and take the accent on hover. A separate functional hue is
reserved for keyboard focus and audio progress, chosen in the study. State is never
shown by color alone. Dark mode is designed separately, with lighter font weights
and slightly dimmed photographs, and is not an inversion.

Structure comes from space, alignment and hairlines. There are no card boxes and
no shadows, except beneath the story sheet, where depth means something.

## 5. The feed

There is one endless feed, as easy to use as social media. It opens at once, there
are no tabs, and scrolling is all he needs to know. A slim bar holds the date, search
and saved items. It leaves on scroll down and returns on scroll up.

**What comes when.** Major events lead. After that, each item is the most valuable
thing we have for him that he has not seen. As new material runs low, the feed moves
naturally into things that keep: explainers, long reads, discoveries, ideas worth
meeting late, and earlier stories that still matter, always with their real date.

**Endless, never padded.** Every item clears the same quality bar however far down it
is. If nothing left clears it, the feed says so in one line and offers search and saved
items. With healthy sources that should be rare.

**No day dividers.** The feed used to open older groups with a small line
(`Today`, `Yesterday`, or a quiet `Earlier than this morning`). The owner
removed them on 2027-01-01: the learned order is significance-first, not
day-monotonic, so the dividers stepped back and forth, and every card
already carries its own relative age. The feed stays a clean column of
cards; the date lives on each card, not between them.

**Steady underfoot.** Loaded cards stay put; a correction can add a notice without
changing order. Pages ahead are
prepared before he arrives, so he never sees a loading state. If he says more, less or
mute, pages he has not reached adjust. Quieter signals wait until his next visit, so the
feed never reacts to a lingering glance.

**Forms.** Content decides the form. The server picks it when composing the feed.

| Form | Used for |
|---|---|
| Lead | the most significant story; one at the top, or none on a quiet day |
| Standard | headline, summary, optional picture |
| Brief | headline and one line; several can run together |
| Picture | when the photograph is the story |
| Figure | when a chart, map or timeline explains it best |
| Conversation | a discussion worth reading, shown through real quotes |
| Long read | reading time and the publisher's opening lines |
| Plate | one artwork, photograph or object with its real caption, for its own sake |
| Work | later: a record, book, film or series (`design.md` §7) |

If a story has no good image, it gets no image. There are no stock photos,
placeholder art or logos in place of pictures. Text-only stories should look
deliberate.

**What each story shows**, in reading order: picture, headline, summary, then one
quiet line such as `Reuters and 5 others · 2 hours ago`. A second line appears only
when it matters: `Accounts differ`, `One source so far`, `Changed since you read
it`. These are words, not badges.

**Rhythm.** At most two pictures in a row. A full-width picture is followed by
something quiet. The adjacency rule in `philosophy.md` §4 always applies.

**Width.** On a phone, one column, with pictures running edge to edge. On a desktop,
still one main column, with metadata moving to the margin. Wide screens get better
margins, not more columns competing for his eye.

## 6. The story

Tapping opens a sheet over the feed. The headline and picture he tapped move into
place, so he never loses the thread. The page (and the sheet) reads top to bottom
in the order questions occur to people:

1. **What happened**: headline, summary, then the gist — a short grounded
   account carrying a small code/LLM badge. A quiet line says it was checked
   against the original text, and "show passages" opens the validated excerpts
   behind it.
2. **How coverage differs**, when more than one outlet covered the event: one
   line per source, each citation verified at its offsets. A single source says
   so and stops; there is no manufactured balance.
3. **In their words**: verbatim quotes, when the stored text carries them.
4. **How it unfolded**: a dated timeline, for developing stories.
5. **What changed**, when a story he has already read is revised: a bounded,
   verbatim diff against the body he last saw, above the text it explains.
6. **Read it**: full text when we have it legitimately, figures quoted
   verbatim, and always the source link. The byline carries an honest
   reading-time estimate (~200 wpm, whole minutes, hidden on thin pages).
7. **Every source**, with its own headline, so differences in framing are
   visible; then **background from your feed** — older stories on the same
   topic from other sources, at most three.
8. **Actions, then tools**: open original, save, listen; a single "Read
   next" link when the story sits in the current frozen visit; feedback, why
   this story, ask and go deeper live in one tucked "Reader tools" disclosure
   at the end, so the page reads as a brief until he reaches for the tools.

Listen, Ask and Save stay within thumb reach. **Go deeper** starts a research job
that keeps running if he leaves, and shows up on the story when it is ready.

**Getting back** is sacred. The back button, Escape, a swipe down or a tap outside
all close the sheet. The feed is exactly where it was, to the pixel, with focus on
the same story. Every story has a URL. Reloading the same layout restores position;
another device restores the story anchor. Swiping left or right moves to the next
or previous story.

There are no swipe actions on feed stories. They are hard to discover, fire by
accident and clash with the browser's own back gesture.

## 7. Listening and asking

**Listen** works on a story or the feed from here on, so he can cook or walk with it.
Speech begins on the first finished sentence. The current sentence is lightly
marked, and tapping another jumps there. The script is written for the ear: no
URLs or citation marks, and numbers spoken naturally. The voice never imitates a
real person.

**Ask** opens within the story and keeps the story visible. It offers up to three
questions drawn from that story's real gaps. Answers stream in the sans face, with
sources quoted in serif. If the evidence is not there, it says so and offers to
look further. It has no name, avatar or personality.

## 8. Why, and correction

Every story has a **Why this?** view in plain sentences:

> Six independent sources in four countries cover this. You often read about
> spaceflight. It was moved down one place so it would not follow a report of
> deaths.

From there he can say more like this, less like this, or mute a topic or source.
**What Rainbow thinks you like** is one page of editable sentences. Resetting it
takes one tap and asks for no reason.

Correction is a fact, not a story. A revised story wears a small "Corrected"
badge in its byline and a "Previous version(s) preserved" disclosure listing
the earlier revisions; there is no correction explanation card. A gist or
comparison written against superseded text is hidden, never shown beside the
new one.

## 9. Speed

Speed is part of how it looks. Measure both modes against the same fixture and
named desktop/mobile-emulation profiles for release. Record a real mid-range
phone over Wi-Fi when available. Use p95 for latency and report the sample size,
cache state and throttling settings. Measure readiness and frame ratios as rates.

| Moment | Budget |
|---|---|
| Server produces the feed page | 10 ms |
| First paint, desktop / phone | 100 ms / 300 ms |
| Any tap to visible response | 50 ms |
| Story sheet open, text ready | 100 ms |
| Closing the sheet | next frame |
| Dropped frames over 500 stories | under 1% |
| Memory after 500 stories, phone | under 250 MB |
| Next page ready before he reaches it | 99.9% |
| Layout shift | 0 |
| JavaScript, compressed | 60 KB |
| Fonts, all files | 180 KB |

How: the first screen is in the HTML, with no loading round trip. Image sizes are
known in advance. Tiny blurred previews are inlined, and the next few pictures and
stories are fetched early. `content-visibility` skips
drawing what is off screen. Pages far behind him are released but keep their exact
height, so memory stays flat and going back is exact. No spinners in the feed, ever.

### Measured (2026-12-31)

`scripts/reading_flow_check.py` measures one fresh `/feed` load per viewport
(sample size 1 each; headless Chrome, loopback server, no throttling, warm
cache) and writes `metrics.json` beside its screenshots:

| Profile | First paint | DOMContentLoaded | JS bundle | CLS | Heap |
|---|---|---|---|---|---|
| Desktop 1280x900 | 92 ms | 78.5 ms | 38.6 KB | 0 | 0.9 MB |
| Mobile 390x844 emulation | 36 ms | 14.1 ms | 38.6 KB | 0 | 1.8 MB |

The JS figure is the uncompressed transfer size (the server does not gzip);
compression only shrinks it further, so both profiles sit inside the budgets
above (first paint 100/300 ms, JS 60 KB, CLS 0). Single-sample numbers are
noisy and this machine is not a mid-range phone: they are order-of-magnitude
check-ins from the check script, not release gates — the budgets above remain
the gate, and a real mid-range phone over Wi-Fi still replaces the mobile row
when one is available.

## 10. Motion

Motion explains where something came from or went. It lasts 120 to 240 ms, can be
interrupted, and follows the finger during gestures. Nothing loops, bounces or
fades in on scroll. With reduced motion, changes are immediate.

## 11. Figures

A figure appears only if it explains better than a sentence. The types are
timeline, line, bars, small multiples, locator map and claim comparison. The model
supplies structured data with a source for every value, and our own code draws it.
A model never writes SVG.

Label lines directly and skip the legend. Bars start at zero. State units, source
and date. Show uncertainty when the source gives it. Use ink and weight before hue.
Each figure has a text version.

## 12. Awkward moments

| Moment | What he sees |
|---|---|
| First run | Choose from a few source packs or import OPML; stories appear as they arrive |
| Models are off | Publisher descriptions in serif. It still looks finished |
| Quiet day | No lead. The feed moves sooner into things that keep |
| Away two weeks | "Since you were last here": the few things that lasted, then today |
| Major event | The lead gets more room, and other stories remain. No red banner |
| A source breaks | A note on the Sources page, never in the feed |
| Offline phone | What is loaded stays readable, where the browser allows it |
| We got it wrong | The correction shows on the story, with what changed |

## 13. Access

Target WCAG 2.2 AA, with 7:1 contrast for body text. Everything works by keyboard:
`j` and `k` to move, `Enter` to open, `Esc` to return, `s` save, `l` listen, `x`
mark as read, `a` ask, `/` search, `?` help. The first tab stop is a "Skip to
feed" link that moves focus to the main landmark (G31, verified keyboard-only in
`scripts/reading_flow_check.py`). Touch targets are at least 44 px. Text scales to
200% without breaking. On phones the sheet bar and listen panel respect
`env(safe-area-inset-*)` and the sheet sizes with `100dvh`, so the close bar and
playback controls stay clear of notches and home indicators. Alt text comes from
the publisher; if a model describes an image, it says so.

Contrast, measured 2026-12-30 by `scripts/contrast_check.py` (WCAG 2.2
relative-luminance formula, parsing the live palettes in
`crates/rainbow-ui/src/ui.css`: `:root`, `[data-theme=dark]`, and the two
Index-direction blocks `[data-layout=index]` and
`[data-layout=index][data-theme=dark]`). Re-run after any palette change;
the script exits 1 on any failure.

| Pair | Light | Dark | Minimum |
|---|---|---|---|
| Body text (`--fg` on `--bg`) | 16.14:1 | 15.06:1 | 7:1 |
| Body text on card | 17.44:1 | 13.96:1 | 7:1 |
| Muted text (`--mut`) | 7.27:1 | 8.45:1 | 7:1 |
| Muted text on card | 7.85:1 | 7.83:1 | 7:1 |
| Button text (`--accent-text` on `--accent`) | 7.43:1 | 8.20:1 | 4.5:1 |
| Accent text on `--bg` | 6.77:1 | 8.84:1 | 4.5:1 |
| Accent text on `--card` | 7.31:1 | 8.19:1 | 4.5:1 |
| Focus ring (`--focus`) | 4.50:1 | 10.15:1 | 3:1 |
| Focus ring on card | 4.87:1 | 9.40:1 | 3:1 |
| Border line (decoration only) | 1.23:1 | 1.39:1 | 1:1 |

All pass. The two weakest pairs are light-theme muted text (7.27:1) and
light focus ring (4.50:1); both clear their minimums, but a palette
change should be re-checked before shipping.

## 14. The design study ships in the app

**Reading** is the default: warm paper, serif display and prose, generous
space, one story at a time. **Index** is the Wire direction: cool paper,
sans headlines and tabular metadata, a dense two-column scan. The switch
changes pace and mood together, but the markup, order, actions and the
serif reader prose stay the same in both. On phones Index stays
single-column. No rainbow motifs, color-coded viewpoints or gimmicks in
either.

- Design against the **fixture day**: one frozen, realistic day including grave
  news, a long name, a missing image, a dull day's worth of briefs and a correction.
- Put the switch in Appearance, outside the reading path. Store it independently
  of light/dark mode. Preserve story, position and focus on switch; pixel equality
  is required only within the same layout.
- Use the same semantic components, actions, ranking and content. Change layout
  and typography through presentation classes and tokens; no second app or fork.
- Capture both on identical fixture data in light/dark and narrow/wide layouts.
  Compare back navigation, scanning, reading comfort, 200% zoom and speed.
- The agents ship both after checks. The reader can try them in daily use and
  change the default later. No tracking of mode choice for engagement optimization.
