# Format Commander Singleton, Color Identity & Rule-0 Banlist Bounds

Module: `crates/ef-format-ruleset-engine/src/custom_banlist_and_color_identity_bounds.rs`
Tests: `crates/ef-format-ruleset-engine/tests/custom_banlist_and_color_identity_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guard module
with zero new local hash helpers and zero duplicate visibility enums.

## Invariants

1. **Commander 100-Card Singleton & 5-Bit WUBRG Color Identity**:
   - `validate_commander_100_singleton_and_ci` enforces exact `100` cards,
     `1` or `2` commanders, singleton uniqueness for non-basic cards, and
     5-bit WUBRG subset containment (`0x00..=0x1F`).
2. **Rule-0 Custom Banlist Allow/Deny Override Precedence**:
   - Simultaneous allowlist + denylist -> `ConflictFailClosed` (not playable).
   - Admin denylist -> `BannedAdminOverride`.
   - Admin allowlist -> `AllowedAdminOverride`.
   - Standard banlist -> `BannedStandard`.
   - Otherwise -> `Legal`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`CUSTOM_BANLIST_CI_KANI_HARNESS_COUNT == 2`):

1. `verify_wubrg_color_identity_subset_and_offending_bits`
2. `verify_rule0_banlist_override_precedence_and_fail_closed`
