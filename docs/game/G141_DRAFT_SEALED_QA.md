# G141 Draft & Sealed QA (`ef-draft-sealed-engine`, `ef-draft-sealed-gui-ux`)

## Scope

Integration QA covering 8-player pod pack rotation, card-pool conservation,
pick timer and autopick fallback bounds, duplicate/out-of-range pick rejection,
sealed pool validation, and deterministic draft/GUI digests (zero runtime or
`Cargo.toml` / `Cargo.lock` edits).

## Verified Scenarios

### `crates/ef-draft-sealed-engine/tests/g141_draft_sealed_qa.rs`

1. **`pod_pack_rotation_lrl_duplicate_and_out_of_range_pick_rejection`**:
   - Verifies L-R-L pass directions across rounds `0..3` form exact 8-seat
     bijections and handles `seat_count == 0` safely.
   - Rejects duplicate cards across initial packs (`DuplicatePick`),
     out-of-bounds seat picks (`SeatOutOfBounds`), missing-pack cards
     (`CardNotInPack`), duplicate picks (`DuplicatePick`), and opening the next
     round while cards remain in packs (`UnpickedCardsRemaining`).
   - Verifies `step_draft_pick_pure` rejects empty-pack picks and `u32`
     overflow.

2. **`sealed_pool_conservation_and_showcase_determinism`**:
   - Rejects duplicate cards (`DuplicateSealedCard` on 40-card maindeck) and
     undersized decks (`DeckBelowMinimum` checked ahead of duplicate detection)
     at construction.
   - Atomically rejects `move_to_side` when maindeck would drop below
     `SEALED_MIN_DECK_SIZE`, rejects absent cards (`CardNotInSealedZone`), and
     preserves conservation across `side -> main -> side` moves.
   - Verifies `validate_sealed_pool_counts_pure` conservation and confirms
     repeated `try_run_draft_sealed_showcase()` calls produce identical digests
     with zero leftover pack cards.

### `crates/ef-draft-sealed-gui-ux/tests/g141_draft_gui_qa.rs`

1. **`timer_autopick_pack_balance_and_pass_seat_bounds_hold`**:
   - Verifies pick window clamping (`[MIN_PICK_WINDOW_MS, MAX_PICK_WINDOW_MS]`),
     monotonic countdown, and `u32::MAX` timeout saturation.
   - Verifies `DraftPackBalance` conservation through full pack exhaustion,
     `PackEmpty`, and `InvalidPackBalance` rejection on tampered counts.
   - Verifies `resolve_autopick_index_pure` prefers valid reserved indices,
     wraps invalid/absent ones deterministically, and rejects empty packs.
   - Verifies `next_pass_seat_bounded_pure` wraps safely for `seat_count == 0`
     and oversized seat indices.

2. **`gui_showcase_is_deterministic_and_conserves_pod_cards`**:
   - Confirms repeated `try_showcase_draft_sealed_gui_ux()` calls produce
     identical digests and conserve all `360` dealt/drafted cards (`0`
     remaining).

## Observations

- No blocking bugs were discovered during QA expansion.
