# G140 Commander Politics Integration QA

Integration QA suite added at
`crates/ef-mtg-politics/tests/g140_commander_politics_qa_tests.rs` reusing the
existing public API of `ef-mtg-politics`.

## Verified Invariants

1. **Single-Holder Monarch Crown (`CR 724`)**:
   - `MonarchState` maintains `<= 1` holder across initial unclaimed state, claims,
     ignored combat damage against non-monarch players, full 4-seat steal rotations,
     re-claims, and `clear()`.
2. **Goad Targeting Constraints (`CR 701.15`)**:
   - `GoadTracker` ignores self-goad obligations, deduplicates repeated entries,
     forces attacks away from all active goaders with 1v1 fallback when only goaders
     remain, and expires entries cleanly per turn owner.
3. **Truce Deal Lifecycle and Breach Tracking**:
   - `PoliticsBoard` rejects self-deals and unauthorized acceptances, transitions
     `Proposed -> Active -> Fulfilled` cleanly on truce expiry, and attributes breaches
     accurately via `breach_count`.
4. **Deterministic 4-Seat APNAP Voting (`CR 701.38`)**:
   - `VoteSession` enforces strict APNAP order and option bounds, reports exact
     `2-2` ties with ordered winners `[0, 1]`, returns `0` for out-of-range
     `count_for`, and breaks ties deterministically with `extra_votes`.
