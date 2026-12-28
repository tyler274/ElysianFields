# G140.115: Commander Politics HUD Bounds, Formatting & Digest QA

Scope: headless pure-Rust QA coverage for `crates/ef-commander-politics-hud`
verifying pod state bounds, deal/goad/crown edge cases, label formatting, threat
radar scoring invariants, and deterministic snapshot digests.

## Covered Invariants

1. **Pod Bounds, Labels & Fail-Closed Inputs** (`pod_state_bounds_formatting_and_invalid_inputs_fail_closed`)
   - Verifies `PoliticsHudController::new` rejects `0`, `1`, `9`, `u8::MAX` and accepts `2..=8`.
   - Verifies invalid seat, self-deal, zero-turn truce, whitespace Rule 0 summary, unknown
     deal ID, non-counterparty decline, and wrong-state accept all fail closed.
   - Verifies pure-ASCII formatting of `DealKind::label`, `DealKind::duration_turns`,
     `DealStatus::tag`, and `PoliticsActionKind::label`.

2. **Bounded Deal, Goad & Crown Edge Cases** (`bounded_deal_goad_and_crown_edge_cases_hold`)
   - Verifies `validate_deal_duration_pure` inclusive boundaries and `u32::MAX` saturation
     in `is_deal_expired_pure`.
   - Verifies out-of-bounds seat rejection on `BoundedDealRecord::new`, `GoadBinding::new`,
     `validate_goad_cast_pure`, and `assign_crown_exclusive_pure` (`seat_count == 0` / `9`),
     self-attack blocking in `is_goaded_attack_legal_pure`, and ASCII `DealBoundsError` output.

3. **Threat Radar Symmetry, Caps & Storm Reset** (`threat_radar_symmetry_life_cap_and_storm_turn_reset`)
   - Verifies symmetric starting pod scores, `breakdown.total_bps() == score_bps`,
     `life_bps` capping at `2_000`, `archenemy_seat` flag alignment, storm count reset
     on `advance_turn()`, and `verify_trackers_crown_conservation`.

4. **Deterministic Showcase Snapshot & Digests** (`showcase_snapshot_and_digests_are_deterministic_and_delimited`)
   - Verifies `showcase_commander_politics_hud()` produces byte-identical pure-ASCII JSON
     with matching non-zero `digest` and clean round-trip of `PoliticsHudSnapshot` and
     `TableThreatRadar`.
   - Verifies `hash_digest` delimiter separation and `compute_politics_bounds_digest`
     sensitivity to deal, goad, and crown mutations.

## Verification Files

- `crates/ef-commander-politics-hud/tests/g140_commander_politics_hud_qa_tests.rs`
- `docs/game/G140_COMMANDER_POLITICS_HUD_QA.md`
