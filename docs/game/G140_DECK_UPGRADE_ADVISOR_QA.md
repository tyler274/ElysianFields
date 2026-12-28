# G140.124 -- Deck Upgrade Advisor Ranking, Curve, Budget, and Digest QA

Integration QA for `ef-deck-upgrade-advisor` verifying mana-curve bucketing and gap
scoring, upgrade priority ranking and shard-budget affordability filters, pip-to-source
fixing ratios, Ante protection invariants, and deterministic diff/showcase digests.

## Added Tests

File: `crates/ef-deck-upgrade-advisor/tests/g140_deck_upgrade_advisor_qa_tests.rs`

1. `upgrade_ranking_curve_gaps_and_budget_affordability_hold`: checks extreme mana
   value bucketing, gap deficit clamping, non-increasing priority ranking with maxed
   slot omission, and exact shard-budget affordability flags.
2. `pip_source_ratio_fixing_and_ante_protection_invariants`: checks pip-to-source
   ratio bounds, mana fixing balance ceiling, zero loss risk for starter backups and
   learned gem designs under hostile Ante flags, and combined report determinism.
3. `advisor_showcase_diff_and_digest_determinism`: checks `fnv1a_64_bytes`,
   deterministic raw decklist diffing, and pure-ASCII showcase JSON round-trip.
