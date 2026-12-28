# G140 Campaign Meta Audit

Scope: `crates/ef-campaign-meta/src/`

## Findings and Hardening Changes

1. **Subset retention check & safe casts in `lapidary_save_migration.rs`**:
   - `verify_monotonic_retention` previously checked only `learned_design_ids.len()` and `learned_design_mask`, allowing a same-length replacement of design IDs to pass. Fixed to enforce `previous.learned_design_ids.is_subset(&candidate.learned_design_ids)`.
   - Replaced silent `as u32` length casts with `u32::try_from(...).unwrap_or(u32::MAX)`.

2. **Bidi embedding scanner parity in `milestone_spoiler_and_starter_guard.rs`**:
   - Extended `chapter_contains_gated_spoiler` bidi reversal detection to include `U+202B` (RLE) alongside `U+202E` (RLO) and `U+2067` (RLI).

3. **Pure ASCII & saturating add in `progression.rs`**:
   - Replaced 3 non-ASCII `U+2013` en-dashes in doc comments with ASCII `-` so all 6 `src/*.rs` files are 100% pure ASCII.
   - Switched `state.total_stage3d_acts_unlocked += stage3d_acts_added` to `saturating_add`.

## Verified Clean

- Zero `.unwrap()`, `.expect()`, or `panic!` in production paths.
- `save.rs` fails closed on malformed JSON, unsupported schema versions, and checksum mismatches.
- Zero-escape Kani harnesses intact in `lapidary_save_migration.rs` and `milestone_spoiler_and_starter_guard.rs`.
- Zero new duplicate hash helpers added.

## Regression Tests

- `crates/ef-campaign-meta/tests/g140_campaign_meta_audit_tests.rs`:
  - `verify_monotonic_retention_rejects_same_length_design_id_replacement`
  - `lapidary_envelope_rejects_tampered_checksum_and_wrong_version`
  - `spoiler_firewall_catches_rle_reversed_gated_token_in_books_1_to_4b`
