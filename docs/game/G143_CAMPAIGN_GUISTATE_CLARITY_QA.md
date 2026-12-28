# G143 Campaign Meta, Arena GUI State, and Board Clarity Governor QA

## Scope

Branch: `feat/g143-campaign-guistate-clarity-qa` (base `00a4f046`).
Crates verified: `ef-campaign-meta`, `ef-arena-gui-state`, and `ef-board-clarity-governor`.
No `Cargo.toml`, `Cargo.lock`, production, or rules files were modified.

## Stale Test Assertion Fixed

- `crates/ef-board-clarity-governor/tests/g142_board_clarity_qa.rs`: `four_player_arrow_declutter_preserves_lethal_and_respects_budget` asserted `hovered.visible_arrows.len() == 1` expecting unhighlighted lethal arrows to drop out while hovering another object. `ef-arena-table-ux::build_arrow_set` now deliberately preserves lethal threats alongside hovered arrows (`visible_arrows.len() == 2`, with `visible_arrows[0].is_lethal` and `visible_arrows[1].source_object_id == ObjectId(400)`). Updated the assertion and comment to match the intended safety behavior.

## Deliverables

1. `crates/ef-campaign-meta/tests/g143_campaign_meta_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - Checksummed `save_campaign_json` / `load_and_verify_campaign_json` round-trip plus malformed JSON, unsupported schema version, and FNV-1a checksum tamper rejection.
   - Lapidary v1/v2 -> v3 save migration, append-only design mask merging, `verify_monotonic_retention` blocking starter-vault and learned-design shrink, `recover_from_abrupt_exit` / `recover_stash_on_crash` isolation (dropping only pending raid-satchel shards), and envelope checksum/version tamper rejection.
   - `verify_campaign_spoiler_firewall(&canonical_campaign_chapters())` verification.

2. `crates/ef-arena-gui-state/tests/g143_arena_gui_state_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `BoundedNavHistory` cap validation (`0` and `MAX_NAV_HISTORY_CAP + 1`), oldest-entry eviction, duplicate-screen no-op, and LIFO `go_back()` unwinding.
   - Modal mutual exclusion bitmask invariants (`GuiModalKind` transitions, invalid multi-bit and out-of-range masks) and keyboard focus-ring wraparound safety (`0`, `1`, `usize::MAX`, forward/backward).
   - Deterministic `run_arena_gui_state_showcase()` verification.

3. `crates/ef-board-clarity-governor/tests/g143_board_clarity_governor_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests):
   - `group_token_stacks_bounded` zero-cap rejection, `split_visible_and_overflow_pure`, `clamp_badge_display_pure` (`MAX_DISPLAY_BADGE_MULTIPLICITY`), `u64` overflow-checked `check_stack_conservation_pure`, deterministic priority ordering, and exact conservation under swarm compression.
   - `plan_combo_storm` cap rejection (`MAX_COMBO_STORM_DURATION_MS + 1`) and deterministic `run_board_clarity_governor_showcase()` verification.

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-campaign-meta -p ef-arena-gui-state -p ef-board-clarity-governor -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-campaign-meta -p ef-arena-gui-state -p ef-board-clarity-governor --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-campaign-meta -p ef-arena-gui-state -p ef-board-clarity-governor --lib --tests`: PASS (`97/97`)
  - `ef-arena-gui-state`: `36/36` (`lib` 0, `arena_gui_state` 23, `g140_arena_gui_state_audit_tests` 4, `g140_arena_gui_state_qa_tests` 4, `g143_arena_gui_state_qa` 3, `gui_screen_transition_and_focus_bounds_tests` 2)
  - `ef-board-clarity-governor`: `35/35` (`lib` 0, `board_clarity_governor_tests` 21, `g140_board_clarity_governor_audit_tests` 3, `g140_board_clarity_governor_qa_tests` 3, `g142_board_clarity_qa` 4, `g143_board_clarity_governor_qa` 2, `token_stack_grouping_and_cap_bounds_tests` 2)
  - `ef-campaign-meta`: `26/26` (`lib` 0, `campaign_meta` 6, `g140_campaign_meta_audit_tests` 3, `g140_campaign_meta_qa_tests` 4, `g141_campaign_meta_qa` 2, `g142_ante_starter_floor_qa` 3, `g143_campaign_meta_qa` 3, `lapidary_save_migration_tests` 2, `milestone_spoiler_and_starter_guard_tests` 3)
- `python3 scripts/check_wall.py`: PASS (`3772 file(s) scanned, 0 violations`)
