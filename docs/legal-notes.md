# Legal notes: aggregating and serving news (2027-01-01)

Status: research notes, **not legal advice**. Researched 2027-01-01 against
public case law, statutes and litigation trackers. This is a map of the
terrain for a future lawyer conversation, not an opinion. The area is moving
fast (the AI-versus-news cases are at summary judgment right now), so
re-check before any public launch.

Rainbow has three postures under consideration, and they sit at very
different points on the risk spectrum:

1. **Personal instance** (today's live use): one person, one machine, their
   own sources. Lowest risk.
2. **Anonymous cloud feed** (the cloud shape being considered): a public,
   free, shared world feed of LLM gists plus links, no images, no accounts,
   no paid tier. Defensible with discipline, but it stands on the contested
   AI-summary frontier.
3. **Local downloadable reader**: the full product on a user's own machine.
   Legally the simplest, because it is a personal local tool.

## The legal layers

**Facts versus expression.** Copyright protects original expression, not
facts or ideas. "You can't copyright facts" is the defense AI summarizers
are running. A paraphrased gist that conveys what happened, in new words,
takes no protected expression. The risk climbs with how much of the
author's *expression* (unique phrasing, structure, long verbatim passages)
is reproduced.

**US fair use (17 U.S.C. § 107).** Four factors: purpose/character
(commercial vs nonprofit helps), nature of the work, amount used, and market
harm. The US Copyright Office's 2022 publisher-protections study lands where
you would expect: headlines and ledes may be fair use, snippet-style indexing
has been approved by courts, but long extracts or whole articles generally
are not. There is no safe word count; it is factor-by-factor.

**EU press publishers' right (DSM Directive 2019/790, Article 15).** Press
publishers hold an exclusive right over online use of their publications.
Exceptions: hyperlinking, individual words, and "very short extracts." The
first ruling on its scope, DPG Media v HowardsHome (Netherlands, 2025), held
that ~20-word snippets in an RSS alert service fall inside the "very short
extracts" exception. Article 15 applies to providers of information society
services **regardless of whether they charge**, so "free" buys nothing here.

**EU text-and-data mining (DSM Articles 3-4).** Reproduction and extraction
for computational analysis is excepted **unless the rightsholder opts out**
via machine-readable means (robots.txt TDM rules, terms clauses). This is the
provision that governs fetching full text to run a model on it. Opt-outs are
increasingly common.

**Germany (Leistungsschutzrecht, §§ 87f-87k UrhG, in force 2021).** Implements
Article 15. § 87g(2) exempts facts, hyperlinks, single words, very short
extracts, and **private or non-commercial use by individual users**. That last
exception is user-side: it never covered an operator running a service for the
public, paid or not. The Corint Media v Google dispute over AI answers in
search results is live (a proposed settlement was pending as of late 2026),
and a 2026 CJEU ruling confirmed publishers have no right to compel use and
may grant free licenses.

**RSS is not a license.** MidlevelU v ACI Information Group, 989 F.3d 1205
(11th Cir. 2021): an aggregator pulled full articles through RSS and
republished them in a paid subscription service. The court affirmed
infringement and rejected the implied-license argument. Publishing content via
RSS does not, by itself, give anyone permission to republish it. AP v Meltwater
(SDNY 2013) is the same shape for wholesale excerpt copying into a commercial
product.

**The copy is the infringement.** Raw Story/AlterNet, 2d Cir., 4 Dec 2026:
"copies do not have to be shared with anyone to infringe copyright." Storing a
full-text copy in a database is reproduction even if you never display it.
This is the provision that makes "we pull it but don't serve it" only a
partial answer.

## Feature-by-feature risk map

| Feature | US | EU | Verdict |
|---|---|---|---|
| Headlines, facts, links | Fair use likely; facts unprotectable | Article 15 hyperlink exception | Low risk |
| Short feed excerpts (a lede) | Fair use (Copyright Office study) | "Very short extracts" (HowardsHome, ~20 words) | Low risk, keep short |
| Full-text display | Infringement (MidlevelU, Meltwater) | Article 15, no exception for full text | **High risk, avoid publicly** |
| Fetch + store full text (no display) | Reproduction; fair use for indexing/cache unsettled at bulk scale | Article 4 TDM unless opted out | Medium; mitigate with discard + opt-out respect |
| LLM gist (paraphrased, short) + links | Transformative, factual; contested (AI-summarizer suits) | Article 15 facts vs expression; short quotes fine | Medium; the frontier |
| Short validated quotes inside gists | Quotation fair use | Very short extracts | Low risk, keep validated and short |
| Lead images | Copyrightable; thumbnails tolerated, contested at scale | Article 15 covers images | Medium; **drop from public feed** |
| Personal local use | Non-commercial fair use | § 87g(2) private/non-commercial individual use | Low risk |

## The AI-summary frontier (why this is unsettled)

The fetch-full-text, run-LLM, serve-gist-with-links posture is exactly what
the major AI-versus-news cases are litigating, with no fair-use ruling yet as
of late 2026:

- **In re OpenAI Copyright MDL** (SDNY 1:25-md-03143): summary-judgment phase,
  fair use undecided. Newsweek's December 2026 complaint calls AI summaries
  "substitutive summaries" and derivative works.
- **Perplexity suits**: NYT (1:25-cv-10106), Chicago Tribune (1:25-cv-10094),
  CNN (1:26-cv-04427, alleging distribution of "identical or substantially
  similar" content). No merits ruling.
- **Brave v News Corp** (N.D. Cal. 2025): fair use asserted for scraping; one
  suit dismissed, another filed against a French press group in 2026. Mixed.
- **Deals and standards**: NYT-Google (Dec 2026), OpenAI-AP (May 2026),
  Meta-condé Nast, and a Standards for Publisher Usage Rights (SPUR) coalition
  are forming. The market is splitting between licensing and litigation.

A small, free, non-commercial service is far below these defendants in scale
and commercial motive, and links-back undercuts substitution. But the legal
principles are being written this quarter, so this is the one posture where a
lawyer's read is genuinely worth getting before going public.

## The two disciplines that move you to settled ground

1. **Respect AI and TDM opt-outs per source.** If a publisher signals no-AI
   (robots.txt TDM directive, "no AI" terms clause), do not pull its full
   text. This keeps the EU Article 4 side clean and is increasingly a terms
   obligation. Rainbow already respects robots; TDM-respect is the addition.
2. **Do not retain the full text.** Fetch, summarize, then discard, keeping
   only the gist and short validated quotes. This shrinks the reproduction
   footprint toward a pruned search cache (tolerated) rather than an archive
   (punished in MidlevelU). It is the single biggest mitigation against the
   "the copy is the infringement" point, and it also bounds storage and cost.

With those two, plus short grounded gists, links everywhere, no revenue, and
takedown responsiveness, the service sits in "search engine plus quotation"
territory, which is far more settled than "AI summarizer."

## Posture verdicts

- **Personal instance**: low risk almost everywhere. Germany's individual-use
  exception and US non-commercial fair use both apply. Keep it private and
  non-commercial and this is the cleanest posture of all.
- **Anonymous cloud feed**: defensible with the two disciplines and short
  excerpts/gists, but on the contested frontier for the gist-generation
  itself. Practical risk is modest for a small free service; legal principle
  is unsettled. Get a lawyer's read before public launch.
- **Local downloadable reader**: the simplest. Personal local tool, user's own
  sources, nothing redistributed by you. Distributing the software is like
  distributing a feed reader: the tool is legal, the user's personal fetching
  is their own low-risk use. No bulk reproduction by you, no public serving,
  no images served to others.

## What changes the analysis

- **Money.** Any ads, donations tied to features, or bundling with a business
  makes the service commercial in fact and re-invokes the MidlevelU/Meltwater
  analogies. "Non-commercial" is a characterization, not a declaration.
- **Full text, publicly.** The clearest line. Keep the public feed to gists
  and links.
- **Images at public scale.** Storing and re-serving lead images to the public
  is a bigger footprint than a reader fetching them; drop them from the cloud
  feed.
- **Scale.** Free for fifty readers reads differently than free for ten
  million; at huge scale a publisher can argue audience substitution even
  without revenue, though links-back is the strong counter.
- **Jurisdiction.** Serving EU readers triggers Article 15 and the TDM regime
  regardless of where the server sits. The EU rules are the stricter ones and
  the ones this doc centers on.

## Recommendation

The local reader is the legally simple home for the full feature set. The
anonymous cloud feed is a viable, cheap, privacy-aligned public presence
**if** it stays to short gists and links, drops images, respects TDM/AI
opt-outs, discards full text after summarizing, stays free, and responds to
takedowns. That is the shape the cloud doc is built around. Before any public
launch, bring this doc and the two disciplines to a lawyer, because the
AI-summary case law is being decided now.