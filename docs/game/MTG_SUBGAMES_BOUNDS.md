# MTG Subgame Nesting Depth and Return Bounds

Pure-integer, zero-Bevy module in
`crates/ef-mtg-subgames/src/subgame_stack_depth_and_return_bounds.rs`.

## Guarantees

1. **Bounded subgame nesting (`BoundedSubgameReturnStack`)**:
   - Enforces configured depth caps in `1..=8` (default `4`).
   - Rejects pushes past the depth cap (`DepthLimitReached`) and pops on an
     empty stack (`EmptySubgameStack`).
2. **Parent state return conservation & CR 727.4 penalties**:
   - `try_pop_subgame_pure` verifies both pre-subgame checksum and card count
     before unwinding on either resolution or concession.
   - `resolve_parent_life_after_subgame_pure` reuses `compute_life_loss` and
     leaves winner life unchanged.
3. **Bijective card ownership restoration (`verify_ownership_restoration`)**:
   - Uses `BTreeMap` to reject duplicate IDs, missing/extra cards, and any
     cross-seat ownership reassignment.
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_subgame_depth_cap_push_pop_conserved`
   - `prove_subgame_return_restores_owner_and_life_safe`
