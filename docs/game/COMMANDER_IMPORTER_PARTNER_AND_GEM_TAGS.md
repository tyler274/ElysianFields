# Universal Commander Importer: Partner Pairing, Color Identity, and Gem Tags

Pure-integer, `wasm32`-clean decklist enhancement module in
`crates/ef-decklist-import/src/commander_partner_and_gem_tags.rs`.

## Features

1. **Commander Pairing Validation (`validate_commander_pairing`)**
   - Supports `Solo`, `Partner` + `Partner`, `FriendsForever` + `FriendsForever`,
     `ChooseABackground` + `Background` (either order), and mutual `PartnerWith`
     name matching via `crate::normalize::normalize_card_name`.

2. **5-Bit WUBRG Color-Identity Pre-Check (`precheck_deck_color_identity`)**
   - Computes union identity `partner_union_color_identity(cmd_a, cmd_b)` and audits
     every card across `commanders`, `mainboard`, and `sideboard`.

3. **Lapidary Gem & Protection Tag Round-Tripping (`CardGemTagMetadata`)**
   - Lossless pure-ASCII `// EF_GEM|...` comment serialization preserving `socket_count`,
     `GemCutTierTag`, `IntaglioTag`, `starter_protected`, and `learned_design_permanent`.

4. **Deterministic Deck Digest (`CommanderImportEnhancementReport`)**
   - Reuses existing `crate::normalize::fnv1a_deck_digest` (zero duplicate hash helpers).

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_partner_union_ci_sound`: proves `card_within_partner_ci` is exact for the 5-bit
  union of any two partner commanders and always accepts both commanders individually.
- `verify_gem_cut_tier_roundtrip_preserves_rank`: proves `GemCutTierTag::from_rank(rank).rank()`
  is strictly invariant and bounded in `0..=5`.
