# UI design study (2026-12-30)

The in-app design study is at `/design` (also `docs/design-study.html`,
embedded in the binary). It compares three directions on the same fixture
content and the same actions. The shipped app uses A as Reading and B as
Index; C is preserved as an explored alternative for owner feedback.

## What was wrong before

- Header was a full wrapping row plus a second `Rainbow` heading inside the
  feed, wasting vertical space on every visit.
- Every card repeated source, topic, revision, significance and the full Why
  sentence, then a third action ("Read") that duplicated the title link.
- Cards were uniform rounded boxes with heavy borders and shadows, so the
  eye had no hierarchy between a lead story and a brief.
- The story overlay was a small bottom-anchored box with raw paragraphs in a
  single crowded column, no summary, no byline, no typographic scale.
- No design study with multiple options was ever produced.

## Modern principles applied

1. **Hierarchy over decoration.** Hairline rules and space replace card
   boxes and shadows. One lead story gets a larger serif headline; briefs
   sit tighter.
2. **Two voices.** Publisher headlines and article prose are set in a serif
   stack; summaries, metadata, controls and agent answers are sans. The
   reader can tell quoted from generated without a badge.
3. **Say each thing once.** Cards show headline, one meta line (source and
   time, plus "corrected" only when true), a short summary in Reading, and
   quiet Save/Listen actions. Topic, revision, significance and Why live in
   the story view.
4. **A slim, quiet top bar.** One 48 px sticky bar: wordmark, navigation,
   compact Appearance selects. No page title repeated under it.
5. **Full-screen reading.** Opening a story fills the viewport with a
   typographic article: kicker, large balanced headline, deck, byline,
   serif prose at 19 px / 1.68 on a 66-character measure, figures, timeline,
   source link, Save/Listen, Why and Ask. Direct `/story/{id}` shares the
   same layout.
6. **Density is a choice.** Reading (680 px) is calm; Index (1100 px) is a
   two-column scan with summaries hidden and tighter rows. Same markup,
   order and actions; only presentation classes differ.

## Options compared

| | A · Broadsheet (Reading) | B · Wire (Index) | C · Night desk |
| --- | --- | --- | --- |
| Intent | daily reading comfort | scanning many stories | evening dark reading |
| Feed | one column, lead story enlarged | two columns, compact rows | story list beside a metadata rail |
| Reader | full-screen 680 px article | same | same with warm dark palette |
| Status | shipped, default | shipped, selectable | explored, not default |

C was rejected as a default because the rail adds chrome the feed does not
need; its warm dark tones informed the shipped dark theme.

## Re-checked against the shipped build (2026-12-30, T41)

Fresh screenshots of the live build, seeded fixture home, taken with
headless Chrome: Reading and Index, light and dark, at 1280 px and
390 px, archived in `docs/shots/t41/`. Every claim above still holds,
with these additions from the T10–T32 work:

- The full-screen reader now carries the feedback row (More like this /
  Less like this, T10) and topic weight controls on the story page;
  cards still show only Save/Listen.
- Sealed feed pages have Previous/Next pager links (T31).
- The reader sheet traps Tab focus and returns focus on close (T31).
- All behaviour is external assets (`/assets/ui.css`, `ui.js`,
  `boot.js`, and `design.js` for this page) under a strict CSP with no
  `unsafe-inline` (T32/T41); this page's tabs were converted from
  inline `onclick` handlers to `data-action` delegation.
- The reader shows an honest "Publisher description only" note when no
  full text was fetched (verified live in T40).

Mobile header wraps navigation onto a second row at 390 px; content
stays single-column and unbroken. No design changes were needed.

## Contrast measured (WCAG 2.x, sRGB)

| Pair | Ratio | Use |
| --- | --- | --- |
| Light foreground `#1a1815` on bg `#f7f4ee` | 16.14:1 | body, headlines |
| Light muted `#565046` on bg `#f7f4ee` | 7.27:1 | metadata, summaries, controls |
| Light muted on card `#fffdf9` | 7.85:1 | metadata on panels |
| Light accent `#7a4a1f` with white text | 7.43:1 | primary buttons |
| Light focus ring `#1d6fd1` on bg | 4.50:1 | keyboard focus |
| Dark foreground `#ece6dc` on bg `#14120f` | 15.06:1 | body, headlines |
| Dark muted `#b8ad9c` on bg `#14120f` | 8.45:1 | metadata |
| Dark muted on card `#1d1a17` | 7.83:1 | metadata on panels |
| Dark accent `#e0a85e` with `#1d1a16` text | 8.20:1 | primary buttons |
| Dark focus ring `#8ec3ff` on bg | 10.15:1 | keyboard focus |

Every text pair clears 7:1 for body/muted copy and 4.5:1 for UI/focus.
The full 10-pair × 2-theme table (including card backgrounds and
focus rings on cards) is measured by `scripts/contrast_check.py` and
recorded in `docs/ui.md` §13 (T38).

## Checking it

Run the app and open `http://<host>:8181/design` (the study page), then the
feed at `/feed` in Reading and Index, light and dark, desktop and phone
widths, and open any story to see the full-screen reader.
