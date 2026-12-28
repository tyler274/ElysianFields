# G140.117 -- Format Ruleset Engine Legality, Rule-0, and Parity QA

Integration QA for `ef-format-ruleset-engine` verifying built-in format metadata,
card-name normalization, WUBRG color-identity bitmask invariants, exhaustive Rule-0
banlist override resolution, four-seat parity gating, and deterministic showcase
digests.

## Added Tests

File: `crates/ef-format-ruleset-engine/tests/g140_format_ruleset_engine_qa_tests.rs`

1. `builtin_formats_normalize_names_and_color_identity_bounds`: verifies built-in
   rulesets match lookup and emit pure-ASCII display names, normalizes card names, and
   checks `normalize_wubrg_mask_pure`, `is_color_identity_subset_pure`, and
   `offending_color_bits_pure` across all 32 WUBRG masks.
2. `admin_banlist_override_matrix_and_four_seat_parity_gate`: exhaustively verifies all
   8 `(standard_banned, admin_allowlisted, admin_denylisted)` outcomes, ban/unban pair
   conflict checks, order-independent pair hashing, and 4-seat parity hash mismatch
   rejection.
3. `ruleset_engine_showcase_and_json_roundtrip_determinism`: verifies deterministic
   `run_format_ruleset_engine_showcase()` hashes, distinct base vs Rule-0 Commander
   hashes, and pure-ASCII JSON round-trip.
