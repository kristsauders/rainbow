# Interface design

How Rainbow looks, moves and behaves. The reasons are in `philosophy.md`. The
frontend stack is still open (`design.md` §9); everything here applies to
whichever one wins. Exact values are starting points for the design study, and the
rules are firm.

## 1. The feeling

A well-made object that belongs to one person. Think of a good atlas, a museum
label or a well-set book rather than a dashboard, a magazine template or an app
store screenshot. It is quiet at first glance and rewards a closer look.

The coolness should come from precision, speed and restraint.

## 2. The name stays out of the picture

Never: rainbow stripes, arcs, prisms or refraction; multi-hue gradients; a color
per topic, source or viewpoint; spectrum metaphors in the copy; a colorful logo.

The name appears as plain text in the browser tab and on the About page. The app
icon is one simple black-and-white form, with no letter R.

**The world supplies the color.** Photographs and figures carry it, and the
interface around them is ink and paper. A picture from Mars should be the most
vivid thing on the screen.

Also avoid what currently marks a design as generic: cream paper with a serif and
a terracotta accent, near-black with one neon accent, glass blur, glowing borders,
pill badges everywhere, emoji as icons, identical rounded cards in a grid, and
small uppercase labels above every heading.

## 3. Two voices

This is the central typographic idea, and it does real work.

> **Serif is the world speaking. Sans is Rainbow speaking.**

Publisher headlines, quotes and article text are set in the serif. Summaries,
labels, controls and agent answers are set in the sans. After a day the reader can
tell quoted from generated without a badge or a sparkle icon. If Rainbow has to
write a headline, it is in the sans.

It is an honesty rule, so it is tested: every text node from the API carries
`voice: source | system`, and an end-to-end test checks the computed font. Screen
readers get the same distinction through labels.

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

Starting tokens, in OKLCH:

| Token | Light | Dark |
|---|---|---|
| `paper` | `0.985 0 0` | `0.17 0 0` |
| `ink` | `0.20 0 0` | `0.93 0 0` |
| `ink-soft` | `0.45 0 0` | `0.72 0 0` |
| `rule` | `0.90 0 0` | `0.28 0 0` |

There is no brand accent. Links are ink with an underline. One functional hue is
reserved for keyboard focus and audio progress, chosen in the study. State is never
shown by color alone. Dark mode is designed separately, with lighter font weights
and slightly dimmed photographs, and is not an inversion.

Structure comes from space, alignment and hairlines. There are no card boxes and
no shadows, except beneath the story sheet, where depth means something.

## 5. The edition

There is one feed, and it opens where he left off. There are no tabs. A slim bar
holds the date, search and saved items; it leaves on scroll down and returns on
scroll up.

**It has an end.** A normal edition runs 40 to 80 stories. After the last one:

> That's what's new.
> *Earlier* continues below.

Keep scrolling and earlier unread stories follow, without a wall or a warning. The
end is a place to rest and carries no guilt. Below the line sits the **closing
plate**: one public-domain artwork, photograph or object with its real caption.
It is chosen on quality alone and can be turned off.

**Forms.** Content decides the form. The server picks it when building the edition.

| Form | Used for |
|---|---|
| Lead | the most significant story; one per edition, or none on a quiet day |
| Standard | headline, summary, optional picture |
| Brief | headline and one line; several can run together |
| Picture | when the photograph is the story |
| Figure | when a chart, map or timeline explains it best |
| Conversation | a discussion worth reading, shown through real quotes |
| Long read | reading time and the publisher's opening lines |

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
place, so he never loses the thread. It reads top to bottom in the order questions
occur to people:

1. **What happened**: headline, picture, summary
2. **What is agreed and disputed**, if there is something to compare
3. **How it unfolded**: a timeline, for developing stories
4. **Read it**: full text when we have it legitimately, and always the source link
5. **Every source**, with its own headline, so differences in framing are visible
6. **Related**, at most three

Each sentence of a summary can be pressed to show the passage that supports it.
Listen, Ask and Save stay within thumb reach. **Go deeper** starts a research job
that keeps running if he leaves, and shows up on the story when it is ready.

**Getting back** is sacred. The back button, Escape, a swipe down or a tap outside
all close the sheet. The feed is exactly where it was, to the pixel, with focus on
the same story. Every story has a URL. Reloading, or picking up another device,
restores the same place. Swiping left or right moves to the next or previous story.

There are no swipe actions on feed stories. They are hard to discover, fire by
accident and clash with the browser's own back gesture.

## 7. Listening and asking

**Listen** works on a story or the whole edition, so he can cook or walk with it.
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

## 9. Speed

Speed is part of how it looks. Budgets are p95 on the fixture edition, measured on
this desktop and on a mid-range phone over Wi-Fi.

| Moment | Budget |
|---|---|
| Server produces the feed page | 10 ms |
| First paint, desktop / phone | 100 ms / 300 ms |
| Any tap to visible response | 50 ms |
| Story sheet open, text ready | 100 ms |
| Closing the sheet | next frame |
| Dropped frames in a full scroll | under 1% |
| Layout shift | 0 |
| JavaScript, compressed | 60 KB |
| Fonts, all files | 180 KB |

How: the first screen is in the HTML, with no loading round trip. Image sizes are
known in advance. Tiny blurred previews are inlined, and the next few pictures and
stories are fetched early. The browser's own `content-visibility` replaces a
virtual list, which also keeps find-in-page and screen readers working. No
spinners in the feed, ever.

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
| Quiet day | A shorter edition with no lead. No filler |
| Away two weeks | "Since you were last here": the few things that lasted, then today |
| Major event | The lead gets more room, and other stories remain. No red banner |
| A source breaks | A note on the Sources page, never in the feed |
| Offline phone | The loaded edition stays readable, where the browser allows it |
| We got it wrong | The correction shows on the story, with what changed |

## 13. Access

Target WCAG 2.2 AA, with 7:1 contrast for body text. Everything works by keyboard:
`j` and `k` to move, `Enter` to open, `Esc` to return, `s` save, `l` listen, `a`
ask, `/` search, `?` help. Touch targets are at least 44 px. Text scales to 200%
without breaking. Alt text comes from the publisher; if a model describes an image,
it says so.

## 14. The taste gate

Tests can prove the interface is fast and correct, but not that it is good.

- Design against the **fixture edition**: one frozen, realistic day including grave
  news, a long name, a missing image, a dull day's worth of briefs and a correction.
- Any visual change ships with before-and-after screenshots on phone and desktop,
  in light and dark.
- **Only the owner approves the look.** An agent may propose and may not self-approve.
- First ask what can be removed.
- Then try it for a week. Novelty wears off, and what remains is the design.
