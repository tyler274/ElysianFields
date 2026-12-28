# G141.43 Smart Bots & AI Playtest QA Report

Ticket: `DAB-2941` (`[G141.43]`)
Branch: `feat/g141-smart-bots-playtest-qa` (off `5ea84934`)

## Scope

Inspected and added integration QA suites for:

- `crates/ef-commander-smart-bots` (`bot.rs`, `lib.rs`, `privacy_odds_and_persona_policy.rs`, `probability_policy.rs`, `simulator.rs`, `swarm.rs`, `threat.rs`, `threat_eval_and_draw_odds_bounds.rs`)
- `crates/ef-commander-ai-playtest` (`complex_pod_qa_scenarios.rs`, `fairness.rs`, `lib.rs`, `playtest_invariants_soak.rs`, `pod_runner.rs`)

Zero edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or runtime source files.

## QA Suites Added

1. `crates/ef-commander-smart-bots/tests/g141_smart_bots_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - `hypergeom_draw_odds_bounds_monotonicity_and_checked_errors`: zero/empty/oversized/`u16::MAX` bounds for `hypergeom_at_least_one_bps` and `bounded_hypergeom_at_least_k_clamped_bps`, monotone non-increasing `P(X >= k)` across `k = 0..=4`, fail-closed `ThreatOddsError` variants (`ZeroPopulation`, `SuccessesExceedPopulation`, `TooManyDrawsForWindow`, `MinHitsUnsupported`), and exact `at_least_k_bps + miss_bps == 10_000`.
   - `four_player_threat_ranking_privacy_isolation_and_determinism`: invalid viewer/seat rejections, eliminated seat exclusion, urgent commander damage (`>= 15`) overriding truce discount, deterministic ascending-seat tie-breaking, and `estimate_public_only_threat_bps` zero leakage when `decklists_visible == false` (even with `u32::MAX` private/hand hints).
   - `deal_proposal_protection_and_spoiler_scrubbing`: unconditional rejection of `DealRiskScope::StarterDeck`, `DealRiskScope::LearnedDesign`, and non-opted-in Ante deals across all 5 `BotPersonality` variants; spoiler-firewall redaction before Book 5A (`SPOILER_UNLOCK_BOOK_INDEX`) without embedding literal gated tokens.
   - `smart_autopass_under_swarm_and_seeded_pod_determinism`: 100,000-token collapse (`bucket_count == 1`, `operations_executed == 1`), `SwarmError::CountOverflow` beyond `u64::MAX`, `evaluate_smart_autopass_under_swarm` safe auto-pass during Mulligan, and deterministic `run_four_personality_match_bounded` with `rejected_commands == 0` and `redaction_verified == true`.
2. `crates/ef-commander-ai-playtest/tests/g141_ai_playtest_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `playtest_config_validation_and_hypergeom_bps_bounds`: fail-closed zero `pods_count` / `max_turns_per_pod` / `max_actions_per_turn` rejections, `hypergeom_at_least_one_bps` across zero/certain/`u32::MAX` inputs, `clamp_bps(u16::MAX)`, `compute_commander_tax`, and `is_lethal_commander_damage` (`20` safe vs `21` lethal vs `u32::MAX`).
   - `playtest_invariants_soak_autopass_privacy_and_asset_retention`: fail-closed zero `matches_count` / `cycles_per_match`, `step_autopass_cycle_passes` saturation at `POD_SEAT_COUNT` (`4`), unconditional `StarterDeck` and `LearnedDesign` retention, zero hidden-decklist leaks, and deterministic soak digests.
   - `seeded_pod_fairness_and_complex_pod_qa_determinism`: identical seed equality and different seed divergence in `run_commander_ai_playtest`, exact `TOTAL_BASIS_POINTS` (`10_000`) conservation when winners exist, zero hidden-info leaks, and deterministic `run_complex_pod_qa_suite`.

## Cross-Crate Observations (Non-Blocking)

- Both crates define separate `hypergeom_at_least_one_bps` helpers with different signatures:
  - `ef_commander_smart_bots::privacy_odds_and_persona_policy::hypergeom_at_least_one_bps(u16, u16, u8) -> u32`
  - `ef_commander_ai_playtest::complex_pod_qa_scenarios::hypergeom_at_least_one_bps(u32, u32, u32) -> u16`
- `ef_commander_ai_playtest::playtest_invariants_soak::mix_soak_checksum64` uses an inline checksum helper because `ef-core` is not a direct dependency of `ef-commander-ai-playtest`.

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-smart-bots -p ef-commander-ai-playtest -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-smart-bots -p ef-commander-ai-playtest --all-targets -- -D warnings`: PASS (0 warnings, 2.99s)
- `cargo test -j 2 --offline --locked -p ef-commander-smart-bots -p ef-commander-ai-playtest --lib --tests`: PASS (`95/95`: `ef-commander-smart-bots` `60/60` [0, 3, 4, 4, 5, 3, 6, 3, 29, 3]; `ef-commander-ai-playtest` `35/35` [18, 5, 3, 3, 3, 3])
- `python3 scripts/check_wall.py`: PASS (`3551 file(s) scanned, 0 violations`)
