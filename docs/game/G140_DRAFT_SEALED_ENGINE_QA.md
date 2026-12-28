# G140.125 Draft & Sealed Engine QA

## Scope

Adds integration QA coverage in
`crates/ef-draft-sealed-engine/tests/g140_draft_sealed_engine_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Pack generation determinism & collation** (`pack_generation_is_deterministic_seed_sensitive_and_properly_collated`):
  - Identical seeds produce identical 15-card collated packs passing `verify_collation()` with unique UIDs.
  - Distinct seeds diverge deterministically.
- **Draft ring bounds & L-R-L wrap** (`draft_ring_bounds_lrl_pass_wrap_and_fail_closed_guards_hold`):
  - `pass_target_seat_pure` wraps cleanly across an 8-seat pod in both directions; `step_draft_pick_pure` rejects zero-remaining and mismatched totals.
  - Full 8-seat draft conserves all `360` unique UIDs, passes `[Left, Right, Left]`, builds 8 legal 40-card decks, and rejects out-of-range seats.
  - `DraftRingGuard` rejects duplicate cross-seat picks fail-closed.
- **Sealed pool legality & showcase determinism** (`sealed_pool_legality_deck_bounds_and_showcase_determinism_hold`):
  - Zero-pack sealed requests fail closed with `InvalidPackCount`.
  - Standard 6-pack (`90`-card) sealed pools are deterministic with `90` unique UIDs.
  - `validate_sealed_deck` rejects under-40 decks, foreign UIDs, and duplicate UIDs fail-closed; `build_recommended_sealed_deck` passes `Limited40` validation.
  - `SealedPoolGuard` verifies exact conservation; repeated `run_draft_sealed_showcase()` reports match identically with pure-ASCII JSON.
