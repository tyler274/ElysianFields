# G140.142 Meta Progression QA

## Scope

Adds integration QA coverage in
`crates/ef-meta-progression/tests/g140_meta_progression_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **XP bounds, level curve & unlock-tier monotonicity** (`xp_bounds_level_curve_and_unlock_tier_monotonicity_hold`):
  - Max progression level clamps cleanly to `[MIN_PROGRESSION_LEVEL, HARD_MAX_PROGRESSION_LEVEL]`.
  - Cumulative XP thresholds are monotonically non-decreasing; single awards clamp at `MAX_SINGLE_XP_AWARD` and saturate cleanly at `u64::MAX`.
  - `claim_unlock_tier_idempotent_pure` rejects out-of-range tiers and unmet level requirements, and stays idempotent on repeat claims.
- **Ascension monotonicity, cosmetic non-loss & ladder bounds** (`ascension_monotonicity_cosmetic_non_loss_and_ladder_bounds_hold`):
  - Cumulative Ascension modifiers scale monotonically across `A0..=A20`, clamp above `MAX_ASCENSION`, and expose pure-ASCII labels.
  - `unlock_next_ascension` never regresses on lower-tier clears.
  - Cosmetics fail closed when locked, already unlocked, missing, or under-funded; shards saturate at `u32::MAX`. (Starter-deck non-loss floor is enforced in `ef-deck-collection-manager`.)
  - Ladder `expected_win_bps` remains bounded within `[0, 10_000]` at `MIN_MMR`/`MAX_MMR`.
- **Save tamper guards, v1->v2 migration & showcase determinism** (`save_tamper_guards_v1_migration_and_showcase_digest_are_deterministic`):
  - Repeated `evaluate_meta_progression_showcase()` runs produce identical reports and non-zero FNV-1a save digests.
  - Tampered payloads (`SaveDigestMismatch`) and unsupported schema versions (`UnsupportedSchemaVersion`) fail closed.
  - Lossless `migrate_envelope_v1_to_v2` preserves shards, Ascension tier, and unlocked cosmetics.
