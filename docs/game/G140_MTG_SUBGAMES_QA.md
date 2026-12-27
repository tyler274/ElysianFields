# G140.149: `ef-mtg-subgames` QA Verification

## Scope
Integration QA suite in `crates/ef-mtg-subgames/tests/g140_mtg_subgames_qa_tests.rs` exercising the public API of `ef-mtg-subgames` with zero source edits and zero new dependencies. Note: this crate implements recursive subgame isolation and resource handoff under CR 727 (alongside CR 613.8 dependencies and CR 614/616 replacement DAG bounds).

## Verified Invariants
- **Nested Subgame Depth Limits, Library Return, and Life Penalty Isolation**:
  - `SubgameSession` fails closed with `NoActiveSubgame` when resolving an empty stack and `MaxDepthExceeded` when pushing beyond `max_depth`.
  - Resolving nested frames deduplicates losers, returns parent library cards intact, and applies `FixedLifeLoss` and `HalveLifeRoundedUp` penalties strictly to the suspended parent state.
- **Bounded Return Stack, Boundary Isolation, and Ownership Guards**:
  - `BoundedSubgameReturnStack` rejects invalid depth caps (`0`, `HARD_SUBGAME_DEPTH_CAP + 1`), empty pops, and parent checksum mismatches; `verify_ownership_restoration` detects swapped card ownership.
  - `validate_subgame_boundary` preserves starter cards, learned designs, and Ante escrow across clean transitions and blocks unauthorized removals or cross-boundary Ante transfers.
- **Snapshot Determinism, Step Bounds, Tie-Break Order, and Life Loss**:
  - `SubgameSession::to_snapshot_json()` / `from_snapshot_json()` round-trips pure-ASCII JSON byte-identically for active nested subgame frames.
  - `advance_bounded_step_pure` terminates at the step ceiling, `canonical_tiebreak_cmp_pure` is strictly ordered, and `compute_life_loss` / `resolve_parent_life_after_subgame_pure` match exact penalty math.
