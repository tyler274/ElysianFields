# G140.134: `ef-hsr-set-amphoreus-cosmos` QA Verification

## Scope
Integration QA suite in `crates/ef-hsr-set-amphoreus-cosmos/tests/g140_hsr_set_amphoreus_cosmos_qa_tests.rs` exercising the public API of `ef-hsr-set-amphoreus-cosmos` (`AMP` and `COS` expansion packs) with zero source edits and zero new dependencies.

## Verified Invariants
- **Collector Number Bounds, Rarity Conservation, and Card Uniqueness**:
  - `GOVERNED_SET_CODES` matches `[AMPHOREUS_SET_CODE, COSMIC_PATHS_SET_CODE]`; `SetRarityTier::from_rank` maps ranks `0..=3` cleanly.
  - `validate_collector_number_in_bounds_pure` and `validate_sequential_collector_numbers_pure` reject out-of-range numbers, invalid set sizes, gaps, and duplicates while accepting unsorted permutations.
  - `validate_rarity_distribution_pure` and `validate_set_rarity_summary_pure` enforce exact total conservation and reject overflow.
  - Both `AMP` and `COS` packs contain 28 uniquely named, uniquely keyed, pure-ASCII cards satisfying sequential collector bounds.
- **Spoiler Firewall and Commander Color Identity / Mechanics Legality**:
  - Neither pack JSON contains the dynamically constructed gated v4.x token, and `lint_design_pack_text` returns zero spoiler issues under `SpoilerPolicy::default()`.
  - `validate_merged_packs` passes cleanly with zero blocking errors and legal precon reports; both precons pass `FormatId::Commander` legality against the merged catalog snapshot.
- **Showcase, Deck Exports, and Pack Serialization Determinism**:
  - `showcase_amphoreus_cosmos_sets()` and `showcase_amphoreus_cosmos_sets_json()` are byte-identical, pure ASCII, merge-valid with zero warnings, and match exact card/precon/encounter/relic counts.
  - Both `DesignPack` manifests and their MTGA/Moxfield precon exports round-trip deterministically; card names, showcase JSON, and MTGA/Moxfield exports are strictly pure ASCII.

## Pre-Existing Observation (No Source Edits in QA Scope)
- Pre-existing card rules/flavor text in `src/amphoreus.rs` and `src/cosmos.rs` contains `U+2014` em-dashes, so raw `DesignPack::to_json_pretty()` output is UTF-8 rather than pure ASCII (untouched outside QA scope).
