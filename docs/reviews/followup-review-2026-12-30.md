# Follow-up review (2026-12-30, second pass)

A shorter second pass after the Atom-identity fix, checking parser edges,
clustering merge logic, CLI/API input paths and response headers. Findings
are split into Phase H in `docs/build/overnight-tasks.md`; the one that was a
crash is fixed here.

1. **Fixed: `url_decode` panic on `%` followed by a multibyte character.**
   `&s[i+1..i+3]` slices a `str` at byte offsets that need not be UTF-8
   boundaries (`/?q=%€` panicked the connection thread). It now decodes
   bytes with an ASCII hex helper and never slices the string. Test
   `url_decode_handles_multibyte_percent_without_panicking`.
2. **Model SAME merges are not transitive.** `dedupe_versions` and
   `related_versions` test only the current story against its direct cached
   SAME partners. If the model judges A-B and B-C SAME but not A-C, C stays
   separate from the A/B cluster. Needs an evaluation + decision before
   changing grouping (H2).
3. **Source-ingest anomalies only go to stderr.** Repeated or missing links
   are skipped with a warning (`collapse_feed_items`) but nothing is stored
   for `/sources` or health to show (H1).
4. **`rainbow add-source` CLI bypasses the guarded insert.** The web/API
   path uses `add_source_row` (URL guard), OPML import needs validation
   (G12), and the CLI does a raw INSERT without guards or caps (H3).
5. **Missing privacy headers.** `SECURITY_HEADERS` has CSP and nosniff but no
   `Referrer-Policy`; outbound links (`target=_blank`) and same-origin
   requests could leak the local URL in a Referer. Add `Referrer-Policy:
   no-referrer` (H4).
6. **Feed URLs keep surrounding whitespace.** `collapse_feed_items` trims
   the key but stores the original item URL; a feed with `" https://x "`
   stores the spaces. Trim URLs in `parse_feed` for all three formats (H5).
7. **Queue state:** A1-A8, B1-B8, C1-C6, D1-D3, F1, E1-E3 partly open,
   G1-G34 (G2/G4 done), R1-R11 and F2-F13 open. The queue is large enough
   for several nights of small-model work; G1 (revision growth) and F3/F7
   (story page feel) are the highest-value next picks after E1-E3.
