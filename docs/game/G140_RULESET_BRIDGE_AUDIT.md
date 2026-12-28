# G140.296: `ruleset_bridge` Audit

## Findings & Hardening
- **Pure-ASCII Diagnostics**: Added `scrub_ascii_diagnostic` in `crates/ef-arena-bevy-gui/src/ruleset_bridge.rs` (mapping control characters and non-ASCII chars to `'?'`, identity on printable ASCII `0x20..=0x7E`) and applied it to error paths in `lobby_ruleset_override_from_config`, `apply_config_to_effective_ruleset_with_visibility`, `raw_decklist_to_deck_list`, and `validate_custom_deck_submission`.
- **Rule-0 Ban/Unban Parity**: Confirmed `annotations_from_effective_ruleset` intentionally exposes `base_banned_cards` and `restricted_cards` because `sync_ruleset_to_gui_and_deckbuilder` in `plugin.rs` separately mirrors `unbanned_cards`, `house_banned_cards`, and `house_restricted_cards` into `deckbuilder.rule0_editor.overrides` so rescued banned cards display as Rule-0 allowed.
- **Format Switching Resets**: Confirmed `baseline_config_for_format` clears `disable_banlist`, `unbanned_cards`, `house_banned_cards`, `house_restricted_cards`, and `diff_badges` for all 13 formats.
- **`DecklistVisibility` Enforcement**: Confirmed `apply_config_to_effective_ruleset` defaults to `DecklistVisibility::Closed`, `apply_config_to_effective_ruleset_with_visibility` propagates explicit `Open`/`Closed` policies, and `apply_ruleset_override` rejects non-admin seats fail-closed.

## Verification
- Added `crates/ef-arena-bevy-gui/tests/g140_ruleset_bridge_audit_tests.rs` (3 tests) covering all 13 format round-trips, baseline resets, `DecklistVisibility` badges and propagation, admin-seat authorization, Rule-0 ban/unban parity, slugification, and pure-ASCII error diagnostics.
