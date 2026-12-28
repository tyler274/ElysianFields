# Commander Onboarding Feature Quests

Pure-integer, non-pay-to-win, `wasm32`-clean feature onboarding quest track in
`crates/ef-arena-onboarding-quests/src/commander_feature_quests.rs`.

## Quest Track (4 Modules)

1. `SmartAutoPassAndStackHold`: smart auto-pass and hold-priority interrupts (`design.clockwork_compass_signet`, `150` XP, `2` shards).
2. `LapidaryGemAndIntaglio`: gem cutting and Front-Table / Reverse-Pavilion Intaglio tiers (`design.reverse_intaglio_rosette`, `200` XP, `3` shards).
3. `AnteStarterSafetyAndRaid`: starter-deck Ante protection and raid-satchel extraction (`design.aegis_vault_bezel`, `200` XP, `3` shards).
4. `Rule0DecklistPrivacy`: Closed vs Open decklist privacy toggle in Commander lobbies (`design.veil_shutter_lattice`, `150` XP, `2` shards).

## Invariants

- **Strictly non-pay-to-win**: `pay_to_win_stat_bonus == 0` for every quest; `pay_to_win_bonus_total == 0`.
- **Permanent learned gem designs**: `permanent_learned_designs` is append-only with no removal API.
- **Starter-deck protection**: `preserves_starter_decks == true` and `starter_decks_intact == true`.
- **Commercial narrator fallback**: references `FRAME_NARRATOR_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`).
- **Deterministic FNV-1a digest**: reuses `ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update}`.

## Formal Verification (`#[cfg(kani)]`)

Two unconditional harnesses (zero assumption-escape primitives):

- `verify_quest_completion_counter_monotonic`: proves completion count is monotonically
  non-decreasing and never clears prior completion bits.
- `verify_claim_reward_idempotent_no_double_award`: proves claiming a quest reward is
  strictly idempotent and never double-awards XP, raw shards, or permanent designs.
