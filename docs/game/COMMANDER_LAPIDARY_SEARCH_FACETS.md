# Commander Search Facets: CI Subset, Gem/Intaglio Tiers & Rule-0 Legality

This document describes the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
Commander and lapidary facet search module added to
`crates/ef-card-search-filter/src/commander_lapidary_facets.rs`.

## 1. Strict 5-Bit WUBRG Color-Identity Subset (`id<=...`)

`color_identity_is_subset(card_ci, commander_ci)` reuses `ColorSet` (`bits & 0b1_1111`)
to enforce `(card_ci.bits() & !commander_ci.bits()) == 0` with zero allocation.

## 2. Gem-Socket, Cut-Tier & Reverse-Intaglio Predicates

`GemFacetFilter` supports:

- `require_gem_socket` (slotted gemstones only)
- `min_cut_tier` (`Unslotted` .. `Flawless`)
- `required_intaglio` (`None`, `FrontSignet`, `ReversePavilion`, `EssexCrystalMasterwork`)
- `reverse_intaglio_only` (`ReversePavilion` or `EssexCrystalMasterwork`)

## 3. Rule-0 Banlist Legality & Starter-Deck Protection

- `matches_rule0_legality` filters cleanly across `Any`, `LegalOrRule0`,
  `BaselineLegalOnly`, `BannedOrHouseBanned`, and `Rule0UnbannedOnly`.
- `StarterProtectionFilter` isolates or excludes `is_soulbound_starter` cards
  for safe ante/salvage browsing.

## 4. Mechanic Explainer Chips & Deterministic Digest

`search_commander_lapidary_facets` evaluates AND-conjunctive mechanic tags,
aggregates `MechanicTagChip`, `intaglio_counts`, and `legality_counts`
histograms, sorts matches deterministically by relevance -> intaglio rank ->
mana value -> name -> ID, and attaches an `ef_core::digest::fnv1a_64` digest.

## 5. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `commander_lapidary_facets.rs`:

1. `verify_wubrg_subset_reflexive_and_transitive`: proves reflexivity,
   transitivity, `EMPTY` bottom, and `ALL` top across all 5-bit `ColorSet` values.
2. `verify_legality_filter_soundness`: proves every `Rule0LegalityFilter` mode
   only admits strictly sound `FacetLegalityStatus` values.

## 6. Offline Verification Commands

```bash
cargo fmt -p ef-card-search-filter -- --check
cargo clippy --offline -j 2 -p ef-card-search-filter --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-card-search-filter
cargo test --offline -j 2 -p ef-card-search-filter
python3 scripts/check_wall.py
```
