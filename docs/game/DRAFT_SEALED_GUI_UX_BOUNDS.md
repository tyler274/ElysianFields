# Draft & Sealed GUI UX Bounds

Pure-integer pick countdown clamping, exact booster pack-card conservation, and
deterministic autopick fallback bounds for `ef-draft-sealed-gui-ux`.

## Invariants

- **Pick countdown monotonic clamping**: `clamp_pick_window_ms_pure` clamps pick
  windows to `[MIN_PICK_WINDOW_MS (1_000), MAX_PICK_WINDOW_MS (300_000)]`.
  `tick_pick_countdown_pure` enforces
  `0 <= next_remaining_ms <= eff_remaining_ms <= eff_pick_window_ms` and sets
  `timed_out == (next_remaining_ms == 0)`.
- **Exact pack conservation**: `DraftPackBalance` enforces
  `1 <= pack_size <= MAX_DRAFT_PACK_SIZE (30)` and
  `picked + remaining == pack_size`. `record_pick_pure` fails closed on
  unconserved balances (`InvalidPackBalance`) or empty packs (`PackEmpty`).
- **Bounded deterministic autopick**: `resolve_autopick_index_pure` prefers an
  in-range `reserved_index` and otherwise falls back to
  `fallback_index % remaining_cards`, failing closed on empty packs
  (`NoCardsAvailable`).
- **Seat pass rotation reuse**: `next_pass_seat_bounded_pure` reuses
  `draft_ui::pass_target_seat` with bounded seat indexing.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_pick_countdown_monotonic_and_bounded`
- `kani_pack_conservation_and_autopick_bounds`
