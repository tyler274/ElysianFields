# G140 Format Ruleset Engine Audit

## Scope

Audited all source files under `crates/ef-format-ruleset-engine/src/`:
- `lib.rs`
- `catalog.rs`
- `custom_banlist_and_color_identity_bounds.rs`
- `formats.rs`
- `overrides.rs`
- `rule0_conflict_and_parity_gate.rs`
- `rule0_presets_and_diff.rs`
- `showcase.rs`
- `validator.rs`

Checked for panics, integer overflow/underflow/wrap, non-finite floats, unbounded allocations or loops, untrusted/deserialized input validation, delimiter-injection hash collisions, Kani harness integrity, `#![forbid(unsafe_code)]`, `wasm32` compatibility, and pure-ASCII clean-room compliance.

Zero changes were made to `Cargo.toml`, `Cargo.lock`, or `assets/rules/`.

## Findings and Fixes

1. **Broken `#[cfg(kani)]` harness referencing nonexistent variant (`src/rule0_conflict_and_parity_gate.rs`)**
   - `proof_parity_check_rejects_any_mismatch` matched `DecklistVisibility::CommandersOnly`, which does not exist on the canonical `ef_mtg_deckbuilder::DecklistVisibility` enum (`Closed` | `Open`).
   - Replaced the 3-way match with a 2-way `if kani::any()` choosing between `Closed` and `Open` so both Kani harnesses compile and remain zero-escape.

2. **Delimiter-injection hash collisions & missing `max_mana_value_override` ceiling (`src/overrides.rs`)**
   - `compute_ruleset_hash` concatenated `custom_label` and card-list entries with raw `|` and `,` delimiters without length prefixing, allowing adversarial labels or card names to collide with distinct rulesets.
   - `apply_ruleset_override` bounded life, copy limit, min deck size, and max deck size at `10_000` but omitted `max_mana_value_override`.
   - Added `push_len_prefixed` framing for `custom_label` and all five card sets in `compute_ruleset_hash`, and enforced `MAX_MANA_VALUE_OVERRIDE = 10_000` in `apply_ruleset_override`.

3. **Delimiter-injection hash collision & unchecked count increments (`src/rule0_presets_and_diff.rs`)**
   - `build_rule0_preset_diff` appended `entry.card_name` after `:` without length prefixing, enabling `|`/`:` injection collisions across override entries.
   - Length-prefixed `entry.card_name` in the compatibility hash payload and switched `banned_count`, `unbanned_count`, and `restricted_count` increments to `saturating_add(1)`.

4. **Zero-quantity phantom cards in deck validation (`src/validator.rs`)**
   - `validate_deck_against_ruleset` inserted `quantity: 0` entries into `totals` (causing false `Banned` / `HouseBanned` / `UnknownCard` errors for 0-copy entries) and inspected `deck.companion.first()` unconditionally for Oathbreaker signature spells.
   - Skipped `entry.quantity == 0` in both the `totals` aggregation loops and Oathbreaker companion selection/count checks.

## Regression Tests

Added `crates/ef-format-ruleset-engine/tests/g140_format_ruleset_engine_audit_tests.rs`:
- `max_mana_value_override_rejects_excessive_values`
- `compute_ruleset_hash_prevents_custom_label_delimiter_injection`
- `rule0_preset_diff_hash_prevents_card_name_delimiter_injection`
- `validator_ignores_zero_quantity_entries_in_deck_and_oathbreaker_companion`

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` enforced at crate root (`src/lib.rs`) and in the new audit test file.
- 100% pure ASCII across all `src/*.rs`, the audit test file, and this report.
- Zero `f32`/`f64`, zero `unsafe`, zero Kani assumption escapes, zero `.unwrap()`, zero `panic!`.
- Zero new duplicate hash/PRNG helpers (reuses `ef_commander_live_session::fnv1a_64` and `ef_mtg_deckbuilder::DecklistVisibility`).

## Deferred Notes

- `src/showcase.rs` contains two `.expect()` calls (lines 100 and 142) inside the infallible showcase builders (`run_format_ruleset_engine_showcase` and `run_format_ruleset_engine_showcase_json`) where inputs are hardcoded constants; left untouched to avoid breaking the public infallible return types.
