# G140.180: Sideboard Bo3 Swap Conservation, Reset & Digest QA

Scope: headless pure-Rust QA coverage for `crates/ef-sideboard-bo3-ux`
verifying Bo3 swap conservation, 15-card sideboard ceiling, timer edge cases,
Game-1 reset invariants, and deterministic showcase digests.

## Covered Invariants

1. **Pool Ceiling & Swap Overflow Guards** (`bo3_pool_ceiling_and_swap_overflow_guards_fail_closed`)
   - Verifies `BO3_AUDIT_KANI_HARNESS_COUNT == 2` and `BO3_TOTAL_POOL_MAX_CARDS == 75`.
   - Verifies `validate_bo3_pool_counts_pure` rejects `main < 60`, `side > 15`,
     mismatched totals, and `u32::MAX` overflow, and verifies swap helpers reject
     excess quantities and unconserved inputs with clean `Bo3SwapCounts` round-trip.

2. **Timer Edge Cases & Post-Sideboard Verdicts** (`timer_edge_cases_and_post_sideboard_verdict_transitions`)
   - Verifies `new_clamped(0)` -> `1_000` ms, `new_clamped(u64::MAX)` -> `120_000` ms,
     zero-elapsed ticks, `u64::MAX` auto-lock timeout, and manual lock idempotence.
   - Verifies `audit_post_sideboard_deck` emits `IllegalNeedsFix` while active and
     `RevertOnTimeout` once expired with an illegal `59/16` split.

3. **Game-1 Reset Diff & Digest Sensitivity** (`game1_reset_diff_is_clean_and_digests_are_sensitive`)
   - Verifies `diff_against_registered` reports `is_exact_match == true`
     and empty deltas on an unchanged Game-1 list.
   - Verifies `bo3_counts_digest` distinguishes mutations to `main`, `side`, and
     `registered_total`.

4. **Showcase Reset, Lurrus Legality & Digest Determinism** (`showcase_game1_reset_lurrus_and_digest_determinism`)
   - Verifies `showcase_sideboard_bo3_ux()` and JSON output are byte-identical and
     pure ASCII, `reverted_cleanly == true`, `lurrus_still_legal == true`,
     `showcase_digest` matches recomputed `json_digest`, and lossless round-trip holds.

## Verification Files

- `crates/ef-sideboard-bo3-ux/tests/g140_sideboard_bo3_ux_qa_tests.rs`
- `docs/game/G140_SIDEBOARD_BO3_UX_QA.md`
