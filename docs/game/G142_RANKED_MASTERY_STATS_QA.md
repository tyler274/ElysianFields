# G142.36 Ranked Season Ops, Quests Mastery Pass, and Match Stats QA Report

## Scope

Offline adversarial QA suites added without runtime, `Cargo.toml`, or `Cargo.lock` modifications:

- `crates/ef-ranked-season-ops/tests/g142_ranked_season_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
- `crates/ef-quests-mastery-pass/tests/g142_mastery_pass_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
- `crates/ef-match-stats-profile-ux/tests/g142_match_stats_qa.rs` (`#![forbid(unsafe_code)]`, 2 tests)

## Verified Invariants

### `ef-ranked-season-ops` (28/28 tests passing)

- **Monotonic decay, floor safety, and idempotent reward ledger**: `apply_season_rating_decay_pure` enforces zero decay inside grace days (`7`), monotonic non-increasing decay across `inactive_days`, hard cap at `MAX_INACTIVE_DAYS_CAP` (`90`), clamping to `[MIN_RATING_FLOOR, MAX_RATING_CEIL]` (`100..=4_000`), and floor protection; `SeasonRewardClaimLedger` rejects invalid/unreached/duplicate tier claims and caps cumulative payouts inside `MAX_SEASON_REWARD_COINS` (`50_000`).
- **Glicko-2 validation, zero-sum pod deltas, and pod seat guards**: `RatingConfig::validate` rejects equal floor/ceiling, zero `min_rd`, inverted volatility bounds, and non-positive `k_base`; `update_1v1` moves winner rating up and loser rating down; `zero_sum_commander_delta` sums to exactly `0` across `4p`, `5p`, and `6p` pods; `apply_rd_inactivity_decay` respects `max_rd`; `update_commander_pod` rejects invalid seat counts and duplicate seats.
- **Season reset monotonicity and showcase determinism**: `reward_for_tier` shard payouts are monotonically non-decreasing across `ALL_RANK_TIERS`; `soft_reset_tier` stays within `ALL_RANK_TIERS`; `run_ranked_season_ops_showcase` and `run_ranked_season_ops_showcase_json` are deterministic and pure ASCII.

### `ef-quests-mastery-pass` (48/48 tests passing)

- **Quest progress clamping, mastery claim ledger, and lane isolation**: `clamp_quest_progress_pure` handles `target == 0`, `u32::MAX` saturation, and post-completion clamping; `try_claim_quest_pure` rejects incomplete and already-claimed records and matches `quest_claim_receipt_digest`; `MASTERY_VALID_TIER_MASK` holds exactly `50` bits; `unlocked_tier_for_xp_pure` maps `0 -> 1` and `u64::MAX -> 50`; `MasteryClaimLedger` and `try_claim_mastery_mask_pure` enforce `TierLocked`, `PremiumPassRequired`, and `TierAlreadyClaimed` with isolated `Free`/`Astral` masks.
- **Non-P2W lapidary/intaglio tracks**: across every tier returned by `default_intaglio_mastery_track()` and both `paid` flags (`false`, `true`), `competitive_power_bonus_bps` returns `0` and `reward_gates_starter_deck` returns `false`; `apply_xp_monotonic` saturates at `u64::MAX` and `mastery_level_for_xp(u64::MAX) <= MAX_INTAGLIO_MASTERY_LEVEL`.
- **Store envelope integrity and showcase determinism**: `ProgressionStore::new("", ...)` fails closed with `EmptyPlayerId`; `decode_and_verify_envelope` rejects tampered digests (`DigestMismatch`) and unknown schema versions (`UnsupportedSchemaVersion`); `showcase_quests_mastery_pass` and `showcase_quests_mastery_pass_json` are deterministic and pure ASCII.

### `ef-match-stats-profile-ux` (41/41 tests passing)

- **Elo/MMR bounds, win-rate safety, and history ring eviction**: `clamp_history_ring_capacity` clamps into `1..=64`; `win_rate_bps_safe_pure` returns `0` on `total_games == 0` and caps `wins <= total_games` at `10_000`; `compute_elo_delta_pure` and `apply_bounded_elo_update_pure` stay within `[-MAX_ELO_DELTA, MAX_ELO_DELTA]` and `[MIN_POD_RATING, MAX_POD_RATING]` across extreme inputs (`0`, `u32::MAX`, `u16::MAX`); `CommanderMatchHistoryRing` rejects invalid `pod_size` / `placement`, evicts FIFO entries cleanly, and emits deterministic digests.
- **Profile persistence, tamper rejection, and showcase determinism**: `PlayerProfileV1::from_json_verified` rejects tampered `display_name` payloads and malformed JSON; `MatchMode::Commander4p.as_tag()` is pure ASCII; `showcase_match_stats_profile()` is deterministic with non-zero `digest_fnv1a`.

## Non-Blocking Notes

1. **Local FNV-1a helper (`ef-match-stats-profile-ux`)**: `crates/ef-match-stats-profile-ux/src/lib.rs` keeps local `FNV1A_OFFSET_BASIS`/`FNV1A_PRIME` constants (Phase 2 consolidation candidate).
2. **Zero-based vs one-based mastery tier indexing (`ef-quests-mastery-pass`)**: `unlocked_tier_for_xp_pure(0)` returns `1` (1-indexed tiers `1..=50`), while `ef-ranked-season-ops::SeasonRewardClaimLedger` uses 0-indexed tier ordinals `0..=5`.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-ranked-season-ops -p ef-quests-mastery-pass -p ef-match-stats-profile-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-ranked-season-ops -p ef-quests-mastery-pass -p ef-match-stats-profile-ux --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-ranked-season-ops -p ef-quests-mastery-pass -p ef-match-stats-profile-ux --lib --tests`: PASS (`117/117`)
  - `ef-match-stats-profile-ux` (`41/41`): lib `26`, `commander_ratings_and_trophies_tests` `3`, `g140_match_stats_profile_ux_audit_tests` `4`, `g140_match_stats_profile_ux_qa_tests` `4`, `g142_match_stats_qa` `2`, `mmr_elo_and_history_ring_bounds_tests` `2`
  - `ef-quests-mastery-pass` (`48/48`): lib `0`, `g140_quests_mastery_pass_audit_tests` `3`, `g140_quests_mastery_pass_qa_tests` `4`, `g141_quests_mastery_qa` `4`, `g142_mastery_pass_qa` `3`, `lapidary_and_draft_tracks_tests` `3`, `progression_tests` `29`, `quest_progress_and_reward_claim_bounds_tests` `2`
  - `ef-ranked-season-ops` (`28/28`): lib `0`, `g140_ranked_season_ops_audit_tests` `3`, `g140_ranked_season_ops_qa_tests` `3`, `g142_ranked_season_qa` `3`, `rank_tier_decay_and_reward_bounds_tests` `2`, `ranked_season_ops_tests` `17`
- `python3 scripts/check_wall.py`: PASS (`3683 file(s) scanned, 0 violations`)
