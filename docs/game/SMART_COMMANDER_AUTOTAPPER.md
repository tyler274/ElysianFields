# Smart Commander Autotapper & Hold-Up Reservation

Module: `crates/ef-mana-autotapper-ux/src/commander_autotap_solver.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. Solver Overview

`solve_commander_autotap(request)` plans deterministic payment assignments for multi-color Commander boards while minimizing mana-type starvation and preserving instant-speed interaction mana:

- **Cost expansion**: orders requirements most-constrained first (`Colorless` -> `Colored` -> `Phyrexian` -> `Twobrid` -> `Hybrid` -> `Generic`).
- **2-brid (`{2/C}`)**: attempts 1 colored mana first, then explores the 2 generic mana fallback with a `TwobridGenericOverpay` caution badge.
- **Hybrid (`{A/B}`)**: explores both branches and ranks the option leaving fewer starved colors and more preserved hold-ups.
- **Phyrexian (`{C/P}`)**: prefers mana first and falls back to 2 life when `allow_phyrexian_life` is enabled and life suffices, emitting `PhyrexianLifeCost` and `LowLifeAlert` badges.
- **Bounded search**: caps backtracking nodes at `MAX_SOLVER_NODES` (`2_048`) to keep UI hover previews fast and deterministic on desktop and `wasm32`.

## 2. Hold-Up Interaction Reservation

Callers attach `HoldUpReservation` entries (for example `Counterspell (UU)`, `BW`, or `1R`) ordered by priority. After paying the primary cost, each candidate assignment is tested via DFS against remaining untapped sources and floating mana. If mana is tight, the solver preserves as many high-priority reservations as possible and degrades gracefully to `CommanderAutotapStatus::PaidWithBrokenHoldUps` with explicit `HoldUpBroken` warnings.

## 3. Manual Pin / Lock Overrides

- `force_tap_ids`: sources that MUST be included in the payment plan (fails closed with `LockConflict` if ineligible or missing).
- `force_hold_ids`: sources that MUST remain untapped.
- Putting the same source ID in both sets fails closed immediately with `PreviewWarningKind::ManualLockConflict`.

## 4. Ranked Preview Warnings

Up to `max_alternatives` distinct previews are returned, sorted by:
1. `CommanderAutotapStatus` (`OptimalWithHoldUps` before `PaidWithBrokenHoldUps`)
2. Preserved hold-up count (descending)
3. Total life cost (ascending)
4. Treasure sacrifices (ascending)
5. Starved color count (ascending)
6. Integer penalty score (ascending)
7. Canonical FNV-1a 64-bit `option_digest`

Each `CommanderAutotapPlan` is sealed with a deterministic FNV-1a 64-bit digest via `ef_core::digest::fnv1a_64`.

## 5. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `commander_autotap_solver.rs` (no assumption escapes):

1. `kani_never_double_tap_source`: proves `try_claim_source_bitmask` rejects any already-claimed source bit and monotonically increments claimed cardinality by `1` on free bits.
2. `kani_never_exceed_available_mana`: proves sequential source claims bounded by available mana never exceed `available`.
