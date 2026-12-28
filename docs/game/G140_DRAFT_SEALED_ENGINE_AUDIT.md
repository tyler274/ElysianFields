# G140 Draft & Sealed Engine Audit

Hardening audit for `crates/ef-draft-sealed-engine/src/`:

## Findings & Fixes
1. **Non-atomic `CommanderDraftEngine::apply_turn_picks` (`commander_draft_cube.rs`)**: Added a full pre-validation pass over all 4 seats' card UIDs and pod-wide singleton non-basic `card_id`s before mutating any seat's `active_pack`, `drafted_cards`, `locked_commanders`, `path_counts`, `pod_picked_nonbasic_ids`, or `pick_log`.
2. **Overflow guards in `draft.rs`**: Switched `SeatSignalTracker::observe_pack` to `saturating_add` / `saturating_mul` and guarded `BotStrategy::PathSynergy` `count as i32 * 8` with `i32::try_from(count).unwrap_or(i32::MAX).saturating_mul(8)`.
3. **Checked/saturating conversions in `sealed.rs`**: Replaced `as u32` / `as usize` casts in `suggest_basic_lands`, `validate_sealed_deck`, and `assemble_build` with `try_from(...).unwrap_or(...)` and `saturating_add`, and switched `total_pips` summing to `fold(0_u32, u32::saturating_add)`.
4. **Verified invariants**: Zero non-ASCII bytes across `src/*.rs`, `PassDirection::for_round` L-R-L matches `BoosterDraftEngine` pack rotation and `pass_target_seat_pure`, `PackGenerator::generate_pod_packs` uses `checked_mul` and `saturating_add`, and zero-escape Kani harnesses in `pod_pick_and_pool_conservation.rs` and `commander_draft_cube.rs` remain intact.
5. **Regression tests (`tests/g140_draft_sealed_engine_audit_tests.rs`)**: 3 tests covering atomic rejection on invalid later-seat UID, pass direction / timer saturation / ring conservation, and saturating `BasicLandSuggestion` totals.
