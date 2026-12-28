# G144 Lobby and Deck Import Audit

Scope: deep offline audit and targeted fixes across four crates:

- `crates/ef-commander-lobby`
- `crates/ef-decklist-import`
- `crates/ef-arena-deckbuilder-ui`
- `crates/ef-mtg-deckbuilder`

## Production Fix

- `crates/ef-decklist-import/src/normalize.rs` (`normalize_card_name`):
  - Previously mapped `\u{200b}` (ZWSP) to `' '`, allowing injected zero-width spaces such as `"So\u{200b}l Ring"` to fold into `"So l Ring"` and evade duplicate or banlist matching, while passing bidi/invisible and ASCII control characters straight through.
  - Now drops `ch.is_ascii_control()` and invisible/bidi format characters (`\u{00ad}`, `\u{061c}`, `\u{180e}`, `\u{200b}..=\u{200f}`, `\u{202a}..=\u{202e}`, `\u{2060}..=\u{2069}`, `\u{feff}`) before collapsing `ch.is_whitespace() || ch == '\u{00a0}'` to a single ASCII space.

## Audit-Clean Crates

- `crates/ef-commander-lobby`: closed/host-only privacy projections mask hidden decklists, launch guards enforce readiness and validation, brackets are bounded to `1..=5`, and unanimous 4-seat Ante consensus preserves unloseable starter cards and permanent designs.
- `crates/ef-arena-deckbuilder-ui`: `sanitize_ascii_diag` maps control and non-ASCII characters to `'?'` with bounded truncation; closed-by-default privacy badges, starter protection, permanent design retention, and color-identity conflict chips behave cleanly.
- `crates/ef-mtg-deckbuilder`: `validate_admin_override_config` rejects empty, non-ASCII, control, and over-48-byte house-rule tags; banlist precedence enforces `house-ban > unban > standard`; closed-decklist projections redact hidden lists for opponents and spectators.

## Added QA Suites

All new integration test files use `#![forbid(unsafe_code)]`, pure ASCII, and zero forbidden test prefixes:

- `crates/ef-decklist-import/tests/g144_decklist_sanitization_qa.rs` (2 tests)
- `crates/ef-commander-lobby/tests/g144_lobby_privacy_audit_qa.rs` (2 tests)
- `crates/ef-arena-deckbuilder-ui/tests/g144_deckbuilder_badges_qa.rs` (1 test)
- `crates/ef-mtg-deckbuilder/tests/g144_deckbuilder_override_qa.rs` (2 tests)

## Offline Verification Gates

Run under `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-lobby -p ef-decklist-import -p ef-arena-deckbuilder-ui -p ef-mtg-deckbuilder -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-lobby -p ef-decklist-import -p ef-arena-deckbuilder-ui -p ef-mtg-deckbuilder --all-targets -- -D warnings`: PASS (0 warnings, `5.35s`)
- `cargo test -j 2 --offline --locked -p ef-commander-lobby -p ef-decklist-import -p ef-arena-deckbuilder-ui -p ef-mtg-deckbuilder --lib --tests`: PASS (`201/201`, build `41.72s`)
  - `ef-arena-deckbuilder-ui`: `54/54` (`lib` 0, `deckbuilder_ui` 25, `format_legality_explainer_tests` 2, `g140_arena_deckbuilder_ui_qa_tests` 3, `g140_deckbuilder_ui_audit_tests` 4, `g140_rule0_legality_parity_tests` 2, `g143_arena_deckbuilder_ui_qa` 5, `g144_deckbuilder_badges_qa` 1, `lapidary_upgrade_tests` 4, `rule0_privacy_and_protection_badges_tests` 4, `universal_import_export` 4)
  - `ef-commander-lobby`: `46/46` (`lib` 0, `ante_consensus_handshake_tests` 2, `auto_pass_and_visibility_tests` 5, `g140_commander_lobby_audit_tests` 3, `g140_hidden_info_and_autopass_qa_tests` 3, `g140_lobby_privacy_audit_tests` 3, `g141_lobby_qa` 4, `g143_commander_lobby_qa` 4, `g144_lobby_privacy_audit_qa` 2, `lobby_privacy_bracket_and_ante_audit_tests` 2, `lobby_tests` 16, `lobby_visibility_rule0_and_ready_bounds_tests` 2)
  - `ef-decklist-import`: `60/60` (`lib` 0, `commander_partner_and_gem_tags_tests` 3, `decklist_import_tests` 34, `g140_decklist_import_audit_tests` 3, `g140_decklist_import_qa_tests` 3, `g141_deck_import_builder_qa` 3, `g142_universal_decklist_qa` 3, `g144_decklist_sanitization_qa` 2, `parser_bounds_and_preaudit_tests` 2, `universal_format_and_slots_tests` 7)
  - `ef-mtg-deckbuilder`: `41/41` (`lib` 19, `canonical_rule0_validation_tests` 2, `commander_legality_and_admin_override_tests` 2, `g140_mtg_deckbuilder_audit_tests` 4, `g140_mtg_deckbuilder_qa_tests` 3, `g142_deckbuilder_analytics_qa` 3, `g143_mtg_deckbuilder_rule0_qa` 3, `g144_deckbuilder_override_qa` 2, `rule0_diagnostics_tests` 3)
- `python3 scripts/check_wall.py`: PASS (`3901 file(s) scanned, 0 violations`)
