# Quests Progress Clamping and Mastery Pass Reward Bounds

Pure-integer, zero-Bevy module in
`crates/ef-quests-mastery-pass/src/quest_progress_and_reward_claim_bounds.rs`.

## Guarantees

1. **Quest progress clamping and single-claim (`QuestProgressRecord`)**:
   - Reuses `QuestCadence`, `ActiveQuest`, `fnv1a_64`, and `fnv1a_64_update`.
   - `clamp_quest_progress_pure` prevents `u32` overflow, clamps corrupted
     inputs above `target`, and enforces exact `0` progress when `target == 0`.
   - `try_claim_quest_pure` rejects zero targets, incomplete quests, and
     duplicate claims (`AlreadyClaimed`), emitting a deterministic FNV-1a
     receipt digest on the single valid claim.
2. **Mastery Pass double-claim prevention and track isolation (`MasteryClaimLedger`)**:
   - Reuses `MAX_MASTERY_LEVEL` (`50`), `XP_PER_LEVEL` (`1_000`),
     `MasteryLane::{Free, Astral}`, and `MasteryTrackState`.
   - Stores claimed Free and Astral tiers in disjoint `u64` bitmasks restricted
     to `MASTERY_VALID_TIER_MASK` (`bits 0..50`).
   - Blocks out-of-range tiers, locked tiers, unowned Astral claims
     (`PremiumPassRequired`), and duplicate `(tier, lane)` claims while keeping
     Free and Astral masks strictly isolated.
3. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_quest_progress_clamp_and_single_claim`
   - `prove_mastery_double_claim_rejected_and_tracks_isolated`
