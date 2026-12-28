# G140 Divergent Universe Equations QA

Clean-room QA verification summary for `crates/ef-divergent-universe-equations`.

## Scope

New integration suite:
- `crates/ef-divergent-universe-equations/tests/g140_divergent_universe_equations_qa_tests.rs`

Zero changes were made to crate source files, `Cargo.toml`, or `Cargo.lock`.

## Verified Invariants

1. **Equation Activation Thresholds and Transitions** (`qa_equation_activation_thresholds_and_dormant_active_expanded_transitions`)
   - `EquationBonus::new` clamps `expanded_bps >= base_bps`.
   - Exhaustive check over `Tier1` (`2/1`), `Tier2` (`4/2`), and `Tier3` (`6/3`): verifies `Dormant`, `Active`, single-axis surplus staying `Active`, dual-axis expansion (`extra_stacks == 0`), asymmetric surplus (`min(primary_extra, secondary_extra)`), and `u32::MAX` overflow safety.
   - Verifies same-path `Tier2` (`6`/`8`) and `Tier3` (`9`/`11`) totals plus `u32::MAX` safety.
   - Verifies `is_equation_active_pure` fails closed when `primary_required == 0` and checks `highest_equation_tier_pure` single-axis regressions.

2. **Synergy Stacking Caps and Blessing Clamping** (`qa_synergy_stacking_caps_and_blessing_overflow_clamping`)
   - `effective_blessing_cap_pure` and `add_blessing_clamped_pure` enforce `0..=HARD_PATH_BLESSING_CAP` clamping and saturating delta accounting.
   - `compute_equation_synergy_bps_pure` returns `BASE_BPS` at cap `0`, caps per-axis bonus contribution at `16`, and stays within `[BASE_BPS, MAX_REWARD_MULTIPLIER_BPS]`.
   - `compute_path_counts` omits zero curio bonuses and saturates at `u32::MAX`.
   - `ResonanceStage::from_weight` enforces `0..=2`, `3..=5`, `6..=8`, `9+` boundaries with strictly increasing `bonus_bps()`.

3. **Extraction Scaling Caps and Design Retention** (`qa_extraction_scaling_caps_and_permanent_design_retention`)
   - `compute_extraction_scaling` clamps Ascension, equation stacks, and depth to hard ceilings (`MAX_REWARD_MULTIPLIER_BPS`, `MAX_HAZARD_MULTIPLIER_BPS`) and saturates `base_shards = u64::MAX`.
   - `ExtractionCarryoverLedger::with_learned_design` ignores slots `>= 64`, is idempotent, and never shrinks `learned_design_count()`.
   - `settle_extraction_outcome` isolates starter decks, learned designs, and banked stash across `Extracted`, `Failed`, and `Betrayed`, and saturates `u64::MAX` / `u32::MAX` counters.

4. **Deterministic Digests and Run-State Clamping** (`qa_deterministic_digests_and_run_state_clamping`)
   - `evaluate_equation_bounds` digest and `ExtractionCarryoverLedger::digest_hex` are deterministic, non-zero/16-hex, and mutation-sensitive.
   - `DivergentRunState` rejects duplicate equations and unknown blessing IDs, and floors `effective_max_hp()` at `1` and `net_player_damage_bps` at `1_000` under extreme negative curio deltas.
   - `run_divergent_universe_showcase` and `run_divergent_universe_showcase_json` are deterministic with `replay_parity_verified == true` and lossless JSON round-trip.
