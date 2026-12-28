# 20-Card 2-Pick Commander Draft, 6-Pack Sealed, and HSR Planar Cube

This document specifies the pure-Rust, `wasm32`-clean Commander Limited formats
implemented in `crates/ef-draft-sealed-engine/src/commander_draft_cube.rs`.

## 1. Supported Formats (`CommanderDraftFormat`)

- `CommanderDraft20Card2Pick`: 4-player pod, 3 packs x 20 cards (`240` cards),
  **2 picks per turn**, `2` guaranteed legendary commander slots per pack,
  L-R-L pack passing, 60-card Limited deck target.
- `CommanderSealed6Pack`: 6 packs x 20 cards (`120` cards), `12` guaranteed
  legendary commander slots, color-identity playable filtering, and basic-land
  recommendations to reach 60 cards.
- `HsrPlanarCube`: 4-player strictly singleton Cube built from
  `CardPool::from_hsr_combined()`, zero duplicate non-basic `card_id`s across
  the entire 240-card pod.

## 2. Guaranteed Legendary Commander Slots

`generate_commander_packs` partitions the source pool via
`is_eligible_limited_commander` (legendary non-land creature, planeswalker, or
vehicle) and seeds `COMMANDER_LEGENDARY_SLOTS_PER_PACK = 2` distinct commander
slots at the front of every 20-card pack before filling the remaining 18 slots.

## 3. Color-Identity Draft Guidance & Bot Drafters

`CommanderDraftEngine::recommend_picks_for_seat` scores every card in a seat's
active pack using:

- Base `power_rating`
- Early legendary commander priority (up to `2` locked commanders)
- Multi-color openness bonus prior to locking a commander
- Strict CR 903.4 color-identity subset bonus/penalty after locking a commander
- HSR Path synergy bonus from `path_counts`
- Duplicate non-basic tie-break penalty

Four deterministic bot profiles are supported: `CommanderFirst`,
`ColorIdentityFocused`, `PathSynergy`, and `Balanced`.

## 4. Roguelike Extraction Gem-Shard Rewards

`compute_extraction_gem_rewards(format, placement, match_wins)` computes
pure-integer gem shards, bonus booster packs (`3`/`2`/`1`/`0` for placements
`1`..`4`), and rare wildcard progress shards scaled by event format and wins.

## 5. Formal Verification (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses live in
`crates/ef-draft-sealed-engine/src/commander_draft_cube.rs`:

1. `prove_pack_card_count_conservation`: proves 2-pick draining conserves every
   card across all turns and seats (`remaining + picked == initial`).
2. `prove_zero_duplicate_nonbasic_commander_picks`: proves pairwise disjointness
   across 4 seat pick bitmasks and exact pool bitmask conservation.
