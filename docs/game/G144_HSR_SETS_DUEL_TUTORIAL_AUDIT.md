# G144 HSR Sets, Interactive Duel, and Tutorial Flow Audit

Deep audit, targeted hardening fixes, and regression QA coverage across four crates:

- `crates/ef-hsr-set-luofu-penacony`
- `crates/ef-hsr-sets`
- `crates/ef-interactive-duel`
- `crates/ef-interactive-tutorial-flow`

## Scope and Security Findings

### Fixed Production Gaps

1. **`crates/ef-hsr-sets/src/lib.rs` (`ascii_safe_display_text`)**
   - Fast-path now verifies printable ASCII (allowing `\n` and `\t`) instead of returning raw ASCII control characters verbatim via `text.is_ascii()`.
   - Strips control characters (other than `\n` and `\t`) and invisible/bidi format characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`) rather than leaking controls or emitting `?` placeholders.
2. **`crates/ef-hsr-sets/src/catalog_integrity_and_spoiler_audit.rs` (`audit_all_hsr_sets`)**
   - Aligned `HSR_SETS_SPOILER_BOOK_5A_INDEX.saturating_sub(1)` with `audit_single_spec`.

### Verified Clean Areas

- `crates/ef-hsr-set-luofu-penacony`:
  - Unique sequential collector-number bounds (`1..=28`), strict ASCII digit parsing, rarity conservation (`sum == total_cards`), overflow-safe bucket increments, and clean pack merge validation.
- `crates/ef-hsr-sets`:
  - Zero spoiler hits, zero duplicate IDs, valid 5-bit WUBRG masks, bounded P/T (`0..=100`) and MV (`0..=25`), deterministic sorted-ID FNV-1a catalog digest, and canonical Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
- `crates/ef-interactive-duel`:
  - Bounded legal-action menu indexing, monotonic turn ceiling (`MAX_INTERACTIVE_TURN_NUMBER = 200`), fixed-cap replay log eviction invariants (`len + evicted == appended`), control/bidi action rejection, and deterministic session digests.
- `crates/ef-interactive-tutorial-flow`:
  - Monotonic 12-step onboarding bitmask latching, zero-penalty module/full-tutorial skipping preserving `starter_decks_intact` and `learned_designs_retained`, and deterministic 5-chapter showcase results.

## Added QA Suites

All added suites use `#![forbid(unsafe_code)]` and pure ASCII:

- `crates/ef-hsr-set-luofu-penacony/tests/g144_luofu_penacony_audit_qa.rs` (2 tests)
- `crates/ef-hsr-sets/tests/g144_hsr_sets_audit_qa.rs` (2 tests)
- `crates/ef-interactive-duel/tests/g144_interactive_duel_audit_qa.rs` (2 tests)
- `crates/ef-interactive-tutorial-flow/tests/g144_tutorial_flow_audit_qa.rs` (2 tests)

## Offline Verification Results

- `cargo fmt -p ef-hsr-set-luofu-penacony -p ef-hsr-sets -p ef-interactive-duel -p ef-interactive-tutorial-flow -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-hsr-set-luofu-penacony -p ef-hsr-sets -p ef-interactive-duel -p ef-interactive-tutorial-flow --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-hsr-set-luofu-penacony -p ef-hsr-sets -p ef-interactive-duel -p ef-interactive-tutorial-flow --lib --tests`: PASS (`155/155`)
  - `ef-hsr-set-luofu-penacony`: `31/31` (`lib` 0, `g140_hsr_set_luofu_penacony_audit_tests` 2, `g140_hsr_set_luofu_penacony_qa_tests` 3, `g144_luofu_penacony_audit_qa` 2, `luofu_penacony_tests` 22, `set_collector_number_and_rarity_bounds_tests` 2)
  - `ef-hsr-sets`: `37/37` (`lib` 0, `catalog_integrity_and_spoiler_audit_tests` 2, `g140_hsr_sets_audit_tests` 2, `g140_hsr_sets_qa_tests` 4, `g141_hsr_sets_qa` 4, `g143_hsr_sets_spoiler_qa` 3, `g144_hsr_sets_audit_qa` 2, `hsr_sets` 8, `penacony_full_set` 5, `planar_expansion` 7)
  - `ef-interactive-duel`: `46/46` (`lib` 24, `g140_interactive_duel_audit_tests` 3, `g140_interactive_duel_qa_tests` 8, `g141_duel_roguelike_qa` 3, `g141_interactive_duel_qa` 4, `g144_interactive_duel_audit_qa` 2, `interactive_turn_and_action_menu_bounds_tests` 2)
  - `ef-interactive-tutorial-flow`: `41/41` (`lib` 0, `commander_onboarding_lessons_tests` 3, `g140_interactive_tutorial_flow_audit_tests` 4, `g140_interactive_tutorial_flow_qa_tests` 3, `g141_tutorial_flow_qa` 3, `g144_tutorial_flow_audit_qa` 2, `tutorial_flow_tests` 26)
- `python3 scripts/check_wall.py`: PASS (`4059 file(s) scanned, 0 violations` prior to adding this doc; re-verified after adding this doc before commit).
