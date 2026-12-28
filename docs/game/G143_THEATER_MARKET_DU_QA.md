# G143.13 Stage3D Theater Player, Currency Wars Market, and DU Equations QA Report

Scope: targeted regression QA audit across `crates/ef-stage3d-theater-player`, `crates/ef-currency-wars-market`, and `crates/ef-divergent-universe-equations`, with zero `Cargo.toml` / `Cargo.lock` edits and zero production code changes required (no blocking defects uncovered in the audited code paths).

## New Regression Test Suites

- `crates/ef-stage3d-theater-player/tests/g143_theater_player_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `timeline_validation_act_counts_and_weather_bounds_hold` -- verifies `MainBook` (5 acts) / `Novella` (1 act) rules, `format_act_id`, monotonic `validate_cue_timeline`, regressive `frame_ms` and `end_ms < frame_ms` rejections, `SkipInstant` rejecting non-zero timings, deterministic `compute_frames_digest`, `clamp_stage_flash_bps` reduced-motion cap (`REDUCED_MOTION_MAX_FLASH_BPS == 0`), and `stage_thunder_delay_ms(u32::MAX)` clamping.
  - `spoiler_firewall_and_commercial_narrator_fallback_hold` -- verifies Book 1-4B Spoiler Firewall blocking and Book 5A+ unlock, `scrub_stage_caption_ascii` pure-ASCII redaction, and `map_theater_frame_to_destination_cue` pinning Commercial output to narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
  - `theater_showcase_is_deterministic_and_uses_commercial_narrator` -- verifies `run_stage3d_theater_showcase()` determinism with non-empty `frame_count`.

- `crates/ef-currency-wars-market/tests/g143_currency_wars_market_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `order_validation_overflow_and_trade_fee_conservation_hold` -- verifies zero/cap rejections in `validate_order_gross_pure`, `MAX_MARKET_FEE_BPS` fee clamping, and exact `seller_net + fee == gross` conservation up to `u64::MAX`.
  - `interest_caps_auction_burn_split_and_invalid_market_config` -- verifies `interest_for_gold`, `split_burn_amount` exact conservation up to `u64::MAX`, and fail-closed `MarketConfig` rejections for `seat_count == 0` and `auction_burn_bps > BPS_DENOMINATOR`.
  - `market_showcase_is_deterministic_and_conserves_gold_ledger` -- verifies repeatable `run_currency_wars_market_showcase()` and JSON serialization with `cascade_merge_verified == true`.

- `crates/ef-divergent-universe-equations/tests/g143_du_equations_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `equation_thresholds_blessing_caps_and_synergy_bounds_hold` -- verifies `HARD_PATH_BLESSING_CAP`, `add_blessing_clamped_pure`, `2/1` / `4/2` / `6/3` equation activation tiers, bounded `compute_equation_synergy_bps_pure`, and deterministic `evaluate_equation_bounds` digest.
  - `extraction_scaling_clamps_extremes_and_preserves_starters_on_failure` -- verifies `compute_extraction_scaling` clamps at `MAX_REWARD_MULTIPLIER_BPS` / `MAX_HAZARD_MULTIPLIER_BPS` under `u8::MAX`/`u16::MAX`/`u64::MAX`, and `settle_extraction_outcome` retains starter decks, learned design masks, and banked balances across `Failed` and `Extracted` runs.
  - `du_equations_showcase_is_deterministic` -- verifies repeatable `run_divergent_universe_showcase()` and JSON output.

## Audit Notes

- No blocking defects uncovered in any of the three crates.
- Non-blocking note: `ef_stage3d_theater_player::timeline::validate_cue_timeline` checks monotonicity (`frame_ms >= prev_ms` and `end_ms >= frame_ms`) and does not reject `end_ms > frame_ms + duration_ms`.

## Verification Results

- `cargo fmt -p ef-stage3d-theater-player -p ef-currency-wars-market -p ef-divergent-universe-equations -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-stage3d-theater-player -p ef-currency-wars-market -p ef-divergent-universe-equations --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-stage3d-theater-player -p ef-currency-wars-market -p ef-divergent-universe-equations --lib --tests`:
  - `ef-currency-wars-market`: **38 passed, 0 failed, 0 ignored** (`lib`: 0, `g140_currency_wars_market_audit_tests`: 4, `g140_currency_wars_market_qa_tests`: 4, `g143_currency_wars_market_qa`: 3, `market_order_book_and_fee_bounds_tests`: 2, `market_tests`: 25)
  - `ef-divergent-universe-equations`: **36 passed, 0 failed, 0 ignored** (`lib`: 0, `divergent_equations`: 22, `equation_activation_and_blessing_cap_bounds_tests`: 2, `extraction_scaling_and_retention_tests`: 2, `g140_divergent_universe_equations_audit_tests`: 3, `g140_divergent_universe_equations_qa_tests`: 4, `g143_du_equations_qa`: 3)
  - `ef-stage3d-theater-player`: **39 passed, 0 failed, 0 ignored** (`lib`: 26, `bevy_plugin_tests`: 0, `g100_stage3d_pmx_physics_tests`: 0, `g140_stage3d_theater_player_audit_tests`: 4, `g140_stage3d_theater_player_qa_tests`: 3, `g143_theater_player_qa`: 3, `weather_lighting_and_act_sync_tests`: 3)
  - Combined total: **113 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3726 file(s) scanned, 0 violations.`
