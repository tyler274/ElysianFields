# G140.167: Raccoon Betrayal Director Bounds, Alignment & Digest QA

Scope: headless pure-Rust QA coverage for `crates/ef-raccoon-betrayal-director`
verifying bounty-pool conservation, truce cooldown clamping, betrayal target
guards, 1v3 faction alignment invariants, pre-reveal zero-leak redaction,
fairness soak determinism, and showcase JSON round-trips.

## Covered Invariants

1. **Bounty Split, Truce Cooldown & Betrayal Target Extremes** (`bounty_split_truce_cooldown_and_betrayal_target_extremes`)
   - Verifies exact `accounted_total() == pool_total` and `remainder < recipient_count`
     across `1..=MAX_RAID_SEATS` and pools `[0, 1, 99, 1_000, u64::MAX]`, plus `BountyPoolSplit`
     JSON round-trip.
   - Verifies `clamp_truce_turns_pure`, monotonic `tick_truce_cooldown_pure`,
     `validate_truce_protection_pure`, fail-closed `validate_betrayal_target_pure`
     guards, and pure-ASCII `BetrayalBoundsError` output.

2. **Faction Alignment, Heel-Turn Threshold & Redaction** (`faction_alignment_threshold_and_heel_turn_reveal_invariants`)
   - Verifies `DEFAULT_HEEL_TURN_HP_PCT` in `1..=99` and exact 1-traitor / 3-loyalist
     partition of `PlayerId(1..=4)`.
   - Verifies zero redaction leaks before reveal and after covert skim, then verifies
     `trigger_mid_boss_heel_turn(true)` reveals the traitor and emits `CUE_HEEL_TURN_SHIFT`.

3. **Audio Cues & Fairness Soak Determinism** (`audio_cues_and_fairness_soak_determinism`)
   - Verifies `SOAK_RAID_COUNT == 200` and distinct pure-ASCII stem cue identifiers.
   - Verifies repeated `run_fairness_soak` runs produce identical non-zero digests with
     zero conservation and zero redaction violations.

4. **Showcase Report Determinism & JSON Round-Trip** (`showcase_report_determinism_conservation_and_json_roundtrip`)
   - Verifies `run_raccoon_betrayal_director_showcase()` and JSON output are byte-identical
     and pure ASCII, all invariants pass, and `RaccoonBetrayalShowcaseReport` round-trips cleanly.

## Verification Files

- `crates/ef-raccoon-betrayal-director/tests/g140_raccoon_betrayal_director_qa_tests.rs`
- `docs/game/G140_RACCOON_BETRAYAL_DIRECTOR_QA.md`
