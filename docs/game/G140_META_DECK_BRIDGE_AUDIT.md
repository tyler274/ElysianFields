# G140.286 Audit Report: `g125_meta_deck_bridge`

Pure-ASCII audit and hardening report for `crates/ef-arena-bevy-gui/src/g125_meta_deck_bridge.rs` covering pure-ASCII safety, deck-switching state resets, empty-deck fail-closed guards, and stale diagnostic leak prevention.

## Scope

- Modified: `crates/ef-arena-bevy-gui/src/g125_meta_deck_bridge.rs`
- Added: `crates/ef-arena-bevy-gui/tests/g140_meta_deck_bridge_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Stale share-code / decoded export leak on error**:
   - Previously `refresh_privacy_share_export` only cleared `last_share_code` and `last_decoded_export` when `export_deck` was `None`. Any `PrivacyShareError` from `encode_privacy_share_code` or `decode_privacy_share_code` returned early via `?`, leaving the previous deck's share code and decoded projection active in state, `summary().has_privacy_share_code`, and `snapshot_digest`.
   - Fix: unconditionally clear `last_share_code`, `last_decoded_export`, and `last_export_error` at the start of `refresh_privacy_share_export`.
2. **Empty-deck fail-closed guard**:
   - Because `ef_deck_share_diff_ux::codec::canonicalize_deck` allows `cards.is_empty()`, switching `export_deck` to an empty `DeckSnapshot` previously emitted a share code.
   - Fix: treat `deck.cards.is_empty()` as fail-closed (`Ok(None)`) with cleared share outputs and diagnostics.
3. **Deck-switching state reset helper**:
   - Added `G125MetaDeckBridgeState::reset_for_deck_switch(&mut self)` to clear `search_result`, `tutor_result`, `active_partition_queue`, `advisor_report`, `pod_seating`, `last_share_code`, `last_decoded_export`, and `last_export_error`, immediately recompute `snapshot_digest`, and leave `dirty = true` for the next update tick.
4. **Pure-ASCII bounded export diagnostics**:
   - Added `MAX_EXPORT_ERROR_BYTES` (`256`), `sanitize_ascii_diagnostic(&str) -> String` (printable ASCII `0x20..=0x7E`, mapping non-ASCII and control bytes to `?`), and `last_export_error: Option<String>` (excluded from `snapshot_digest` so valid-state digests remain unchanged).
   - Verified `g125_meta_deck_bridge.rs` has zero non-ASCII bytes.

## Regression Coverage

`crates/ef-arena-bevy-gui/tests/g140_meta_deck_bridge_audit_tests.rs`:
1. `empty_deck_fails_closed_and_clears_stale_share_code_and_error`
2. `invalid_deck_clears_stale_share_code_and_recovers_without_stale_diagnostic`
3. `deck_switch_reset_clears_all_cached_outputs_and_resets_digest`
4. `sanitize_ascii_diagnostic_clamps_length_and_scrubs_controls_and_non_ascii`
5. `empty_state_plugin_update_is_deterministic_and_pure_ascii`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_meta_deck_bridge_audit_tests --offline --locked`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g125_meta_deck_bridge_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
