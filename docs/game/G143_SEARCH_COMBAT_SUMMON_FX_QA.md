# Wave G143 Search, Combat Choreography, and Summon FX QA (`DAB-3061`)

Targeted QA audit across `ef-card-search-filter`, `ef-combat-choreography-ux`,
and `ef-card-summon-3d-fx` on branch `feat/g143-search-combat-summon-fx-qa`
(base `00a4f046`). Zero `Cargo.toml`, `Cargo.lock`, production source, or rules
edits were made; zero blocking bugs were uncovered.

## New Test Suites

1. `crates/ef-card-search-filter/tests/g143_search_sanitization_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests; complements existing
   `g143_search_filter_qa.rs`):
   - `arena_query_caps_mana_values_and_rejects_malformed_clauses`: checks
     `MAX_QUERY_BYTES`, `MAX_ARENA_QUERY_CLAUSES`,
     `MAX_ARENA_CLAUSE_VALUE_BYTES`, `MAX_MANA_VALUE_FILTER`, invalid mana
     value, unsupported format/rarity, empty clause value, unterminated quote,
     and BiDi/non-ASCII rejection.
   - `arena_query_ci_and_mv_filtering_is_deterministic_across_catalog_orders`:
     verifies `check_ci_and_mv_pure` reserved-bit errors and catalog-order
     invariance for `evaluate_arena_query`.

2. `crates/ef-combat-choreography-ux/tests/g143_combat_choreography_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `combat_juice_reduced_motion_caps_hitstop_shake_and_flash_rate`: verifies
     hit-stop caps (`MAX_HIT_STOP_FRAMES_STANDARD`,
     `MAX_HIT_STOP_FRAMES_REDUCED_MOTION`), `MAX_SLASH_SAMPLES` clamping within
     `0..=10_000` BPS, `343 m/s` thunder delay clamping at
     `MAX_THUNDER_DISTANCE_M`, cooldown minimums, and reduced-motion flash cap.
   - `combat_damage_ordered_trample_bounds_and_showcase_determinism`: validates
     `lethal_damage_threshold_pure` (including Deathtouch),
     `assign_damage_pair_pure` conservation with/without Trample, and
     deterministic `showcase_combat_choreography_ux().prediction_digest`.

3. `crates/ef-card-summon-3d-fx/tests/g143_summon_fx_timeline_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `summon_timeline_duration_progress_and_flash_envelope_clamp_safely`:
     verifies duration clamping (`MIN_SUMMON_DURATION_MS..=MAX_SUMMON_DURATION_MS`),
     overflow-safe permille progress (including `duration_ms == 0` clamping to
     `MIN_SUMMON_DURATION_MS`), monotonic phase progression `Intro -> Complete`,
     and standard/reduced-motion flash envelope caps.
   - `emitter_budget_reservation_conserves_counts_and_showcase_is_deterministic`:
     validates emitter cap clamping, exact `granted + rejected == requested`
     conservation, underflow-safe release, budget mode demotion, and
     deterministic `showcase_card_summon_3d_fx().final_digest_fnv1a64`.

## Audit Note

- The three audited bounds modules (`arena_query_parser_and_filter_bounds`,
  `kinetic_combat_juice`, and `summon_timeline_and_fx_cap_bounds`) use pure
  integer arithmetic with zero floating-point math, so `NaN`/`Infinity` values
  cannot enter those APIs.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-card-search-filter -p ef-combat-choreography-ux -p ef-card-summon-3d-fx -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-card-search-filter -p ef-combat-choreography-ux -p ef-card-summon-3d-fx --all-targets -- -D warnings`: pass (`0` warnings)
- `cargo test -j 2 --offline --locked -p ef-card-search-filter -p ef-combat-choreography-ux -p ef-card-summon-3d-fx --lib --tests`: pass (`145/145` total, `0` failed, `0` ignored)
  - `ef-card-search-filter`: `58/58` (lib `0`, `arena_query_parser_and_filter_bounds_tests` `6`, `commander_lapidary_facets_tests` `2`, `g140_card_search_filter_audit_tests` `3`, `g140_card_search_filter_qa_tests` `3`, `g141_card_search_qa` `2`, `g143_search_filter_qa` `2`, `g143_search_sanitization_qa` `2`, `query_bounds_and_ci_soundness_tests` `2`, `search_filter` `36`)
  - `ef-card-summon-3d-fx`: `39/39` (lib `25`, `bevy_plugin_tests` `0`, `g140_card_summon_3d_fx_audit_tests` `4`, `g140_card_summon_3d_fx_qa_tests` `3`, `g143_summon_fx_timeline_qa` `2`, `governor_bounds_tests` `2`, `summon_timeline_and_fx_cap_bounds_tests` `3`)
  - `ef-combat-choreography-ux`: `48/48` (lib `0`, `bevy_plugin_tests` `0`, `combat_choreography_tests` `31`, `combat_damage_and_trample_bounds_tests` `2`, `g140_combat_choreography_ux_audit_tests` `3`, `g140_combat_choreography_ux_qa_tests` `3`, `g141_autotapper_combat_qa` `3`, `g143_combat_choreography_qa` `2`, `kinetic_combat_juice_tests` `4`)
- `python3 scripts/check_wall.py`: pass (`3772 file(s) scanned, 0 violations`)
