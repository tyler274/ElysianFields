# G143 Lobby, Deckbuilder UI, and Deckbuilder Rule-0 QA

## Scope

Branch: `feat/g143-lobby-deckbuilder-overlay-qa` (base `bc682d0b`).
Crates verified: `ef-commander-lobby`, `ef-arena-deckbuilder-ui`, and `ef-mtg-deckbuilder`.
No `Cargo.toml`, `Cargo.lock`, production, or rules files were modified.

## Deliverables

1. `crates/ef-commander-lobby/tests/g143_commander_lobby_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - Privacy mask verification across `HostValidationOnly`, `RevealCommandersOnly`, and `FullOpenDecklists` for owner, host validator, opponent, and spectator roles.
   - Commander Bracket `1..=5` advisory bounds (unranked seats, spread, mismatches, invalid target, duplicate seat, out-of-range seat) and unanimous 4-seat Ante consensus keeping starters and learned designs unloseable.
   - `PriorityPassResolver` / `evaluate_priority_decision` across all 4 `AutoPassPolicy` modes including `YieldUntilEndOfTurn` stack interrupts.
   - Deterministic `simulate_commander_lobby_session()` parity, redaction verification, and delayed spectator frame gating.

2. `crates/ef-arena-deckbuilder-ui/tests/g143_arena_deckbuilder_ui_qa.rs` (`#![forbid(unsafe_code)]`, 5 tests):
   - Rule-0 privacy indicator (`Closed` vs `Open`) and all 6 `CustomBanlistBadgeKind` override pills.
   - Unconditional `SoulboundStarter` protection checks across all 4 `DestructiveCardAction` variants.
   - Pure-integer WUBRG color-identity violation explanations, banlist resolution precedence (`LobbyAdminExtraBanned` > `LobbyAdminUnbanned` > `StandardBanned` > `Legal`), and ASCII cleanliness.
   - Exact integer mana-curve bucketing and hypergeometric opening-hand odds bounds (`0..=10_000` bps), including `MAX_EXACT_DECK_SIZE` safety and deterministic 16-hex digests.
   - Deterministic `run_arena_deckbuilder_ui_showcase()` report verification.

3. `crates/ef-mtg-deckbuilder/tests/g143_mtg_deckbuilder_rule0_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `validate_canonical_rule0` across all 4 `DecklistViewerRole`s confirming zero canary leaks in `visible_card_names` and `visible_violation_names` for `Opponent` and `Spectator` under `Closed`, Partner CI union symmetry, and Ante starter exemption.
   - `validate_admin_override_config` bounds (`exact_deck_size` `40..=250`, `copy_limit` `1..=10`, `MAX_HOUSE_RULE_TAGS`, `MAX_HOUSE_RULE_TAG_BYTES`, ASCII tag enforcement) and `validate_commander_with_admin_overrides` honest `AdminOverrideLegal` / `Illegal` verdicts with hidden-viewer redaction and identical `override_digest`.
   - Panic-free `parse_decklist` errors (`ZeroQuantity`, `InvalidLine`) and `ascii_safe_display_text` checks.

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-lobby -p ef-arena-deckbuilder-ui -p ef-mtg-deckbuilder -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-lobby -p ef-arena-deckbuilder-ui -p ef-mtg-deckbuilder --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-commander-lobby -p ef-arena-deckbuilder-ui -p ef-mtg-deckbuilder --lib --tests`: PASS (`136/136`)
  - `ef-arena-deckbuilder-ui`: `53/53` (`lib` 0, `deckbuilder_ui` 25, `format_legality_explainer_tests` 2, `g140_arena_deckbuilder_ui_qa_tests` 3, `g140_deckbuilder_ui_audit_tests` 4, `g140_rule0_legality_parity_tests` 2, `g143_arena_deckbuilder_ui_qa` 5, `lapidary_upgrade_tests` 4, `rule0_privacy_and_protection_badges_tests` 4, `universal_import_export` 4)
  - `ef-commander-lobby`: `44/44` (`lib` 0, `ante_consensus_handshake_tests` 2, `auto_pass_and_visibility_tests` 5, `g140_commander_lobby_audit_tests` 3, `g140_hidden_info_and_autopass_qa_tests` 3, `g140_lobby_privacy_audit_tests` 3, `g141_lobby_qa` 4, `g143_commander_lobby_qa` 4, `lobby_privacy_bracket_and_ante_audit_tests` 2, `lobby_tests` 16, `lobby_visibility_rule0_and_ready_bounds_tests` 2)
  - `ef-mtg-deckbuilder`: `39/39` (`lib` 19, `canonical_rule0_validation_tests` 2, `commander_legality_and_admin_override_tests` 2, `g140_mtg_deckbuilder_audit_tests` 4, `g140_mtg_deckbuilder_qa_tests` 3, `g142_deckbuilder_analytics_qa` 3, `g143_mtg_deckbuilder_rule0_qa` 3, `rule0_diagnostics_tests` 3)
- `python3 scripts/check_wall.py`: PASS (`3736 file(s) scanned, 0 violations`)
