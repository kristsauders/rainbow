# Evaluation: transitive closure over cached SAME verdicts (2026-12-30)

Question (H2): pairwise cached verdicts are not transitive on their own —
A-B and B-C judged same does not merge C with A when A-C was never
judged. Does union-find closure over the SAME pairs improve grouping
without over-merging?

Method: read-only snapshot of the live store (`~/rainbow/data`,
2026-12-30). 42 SAME and 58 DIFFERENT verdicts in `cluster_judgments`,
covering 8 connected components under union-find over the SAME edges:

| component | size | internal pairs | direct SAME | direct DIFFERENT | closure-new (unjudged) | new-pair title-token overlap |
| --- | --- | --- | --- | --- | --- | --- |
| comp0 (Cuba strikes cluster) | 13 | 78 | 29 | 18 | 31 | 1..7 |
| comp1 (Cuba strikes, second set) | 5 | 10 | 6 | 1 | 3 | 2..2 |
| comp2 (Cuba talks) | 3 | 3 | 2 | 0 | 1 | 4 |
| comp3..comp7 | 2 each | 1 each | 1 each | 0 | 0 | - |

## Results

- Naive closure (join every component) would merge 35 pairs that carry no
  verdict at all. That sounds good, but comp0 contains 18 explicit
  DIFFERENT verdicts inside it and comp1 contains 1: naive closure would
  merge 19 pairs the model explicitly rejected. That is over-merging by
  construction, so naive closure is rejected.
- Guarded closure (join a component only when no internal pair carries a
  DIFFERENT verdict, and the component has at most 8 members): comp0 and
  comp1 are ineligible and keep today's behaviour (direct verdicts only);
  comp2 is eligible and gains 1 merge ("Trump says U.S. is having
  'extremely good talks' with Cuba" ↔ the two outlet variants), which
  shares 4 title tokens. Net effect on live data: +1 merge, 0
  contradictions, 0 over-merges.
- Every closure-new pair on live data shares at least one meaningful
  title token (min overlap 1, max 7); the only pair the guard actually
  applies shares 4. No evidence of token-less over-merges.
- The size cap never bites on current data (largest eligible component is
  3). It is a guard against pathological chains and the O(n^2) pair
  explosion inside one component, not a behaviour change today.
- The 2-in-8 inconsistent components are the model being genuinely
  torn (one wire-copy or angle pair inside a real cluster), not random
  noise; falling back to direct verdicts for those components is the
  conservative choice that matches the S05 wiring philosophy ("only a
  cached same merges; an unreachable model degrades to today's
  behaviour").

## Conclusion

Adopt guarded closure: `model_same_set` returns direct SAME pairs plus
all internal pairs of components that contain no DIFFERENT verdict and
are at most 8 members. `dedupe_versions`, `related_versions` (hence
`comparison_cluster`) and the story-page related list get the closure for
free because they already consume this one set. Ineligible components
degrade to today's behaviour. Tests: a 3-node chain (closes), an
explicit-DIFFERENT pair inside the chain (blocks), and the cap boundary
(9-member chain falls back, 8-member chain closes).