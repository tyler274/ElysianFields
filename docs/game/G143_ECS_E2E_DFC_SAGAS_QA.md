# G143.48 ECS Tabletop, Arena GUI E2E, and HSR DFC/Sagas QA

## Summary

Audited and added targeted regression suites across:

- `crates/ef-bevy-ecs-tabletop` (`tests/g143_ecs_tabletop_qa.rs`, 2 tests)
- `crates/ef-arena-gui-e2e` (`tests/g143_arena_gui_e2e_qa.rs`, 2 tests)
- `crates/ef-hsr-set-dfc-sagas` (`tests/g143_dfc_sagas_qa.rs`, 2 tests)

Zero blocking production defects required modification in these three crates.

## Coverage Added

- **`ef-bevy-ecs-tabletop`**: `TabletopEntityPoolState` capacity clamping, exhaustion, and underflow; `plan_batch_sync_pure` extreme-count conservation and `validate_sync_accounting_pure` mismatch rejection; `sample_cubic_bezier_arc` zero/max sample clamping and finiteness; deterministic `ecs_snapshot_digest` across two headless apps.
- **`ef-arena-gui-e2e`**: `clamp_e2e_step_cap_pure` clamping, `advance_e2e_step_pure` strict monotonicity and cap exhaustion, `E2eAssertionAccounting::record_checked` conservation/mismatch/`u64::MAX` overflow guards, wire seat/deck adapter round-trips and saturation/rejection, and deterministic `run_arena_gui_e2e_showcase()`.
- **`ef-hsr-set-dfc-sagas`**: `DfcFace` involution and `DfcCardState` parity consistency, `SagaProgressState` bounds/completion/tampered-deserialization rejection, `efx_dfc_sagas_pack()` completeness (48 cards, 2 precons, 2 encounters, 6 relics), pure-ASCII `efx_metadata_index()` with `min_spoiler_book` in `1..=4`, and deterministic exports/showcase.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-bevy-ecs-tabletop -p ef-arena-gui-e2e -p ef-hsr-set-dfc-sagas -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-bevy-ecs-tabletop -p ef-arena-gui-e2e -p ef-hsr-set-dfc-sagas --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-bevy-ecs-tabletop -p ef-arena-gui-e2e -p ef-hsr-set-dfc-sagas --lib --tests`: PASS (`150/150`)
  - `ef-arena-gui-e2e` (`66/66`): `lib` 0, `commander_e2e_tests` 18, `complex_board_e2e_qa_tests` 1, `e2e_step_and_assertion_bounds_tests` 2, `g100_full_commander_e2e_parity` 5, `g101_decklist_visibility_gui_e2e` 3, `g140_arena_gui_e2e_audit_tests` 4, `g140_arena_gui_e2e_qa_tests` 3, `g143_arena_gui_e2e_qa` 2, `g95_multiplayer_qa` 4, `qa_deckbuilder_rule0_playtest` 7, `qa_rules_adversary` 17
  - `ef-bevy-ecs-tabletop` (`46/46`): `lib` 0, `ecs_tabletop_tests` 30, `g140_bevy_ecs_tabletop_audit_tests` 4, `g140_bevy_ecs_tabletop_qa_tests` 4, `g141_bevy_ecs_tabletop_qa` 4, `g143_ecs_tabletop_qa` 2, `tabletop_pool_and_batch_sync_bounds_tests` 2
  - `ef-hsr-set-dfc-sagas` (`38/38`): `lib` 0, `cross_set_balance_qa` 6, `dfc_sagas_tests` 22, `dfc_transform_and_saga_chapter_bounds_tests` 2, `g140_hsr_set_dfc_sagas_audit_tests` 2, `g140_hsr_set_dfc_sagas_qa_tests` 4, `g143_dfc_sagas_qa` 2
- `python3 scripts/check_wall.py`: PASS (`3817 file(s) scanned, 0 violations`)
