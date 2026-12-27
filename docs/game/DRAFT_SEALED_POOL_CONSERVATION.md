# Draft 8-Seat Pack Rotation & Sealed 40-Card Pool Conservation

Module: `crates/ef-draft-sealed-engine/src/pod_pick_and_pool_conservation.rs`
Tests: `crates/ef-draft-sealed-engine/tests/pod_pick_and_pool_conservation_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean guards
reusing `draft::{DEFAULT_DRAFT_SEATS, PassDirection}` and
`sealed::SEALED_MIN_DECK_SIZE`.

## Invariants

1. **8-Seat Booster Draft Passing Ring (`DraftRingGuard`)**:
   - Pack 1 Left, Pack 2 Right, Pack 3 Left via `PassDirection::for_round`.
   - Simultaneous pack rotation is a strict bijection over `0..8`.
   - Rejects duplicate picks globally and verifies exact conservation across
     all opened rounds (`sum(packs) + sum(picks) == total_opened`).
2. **Sealed 40-Card Deck & Sideboard Conservation (`SealedPoolGuard`)**:
   - Enforces `maindeck >= 40`, unique card instance IDs, and exact
     `maindeck + sideboard == total_opened` across every move.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`POD_POOL_CONSERVATION_KANI_HARNESS_COUNT == 2`):

1. `verify_draft_ring_bijection_and_pick_conservation`
2. `verify_sealed_pool_conservation_and_min_40`
