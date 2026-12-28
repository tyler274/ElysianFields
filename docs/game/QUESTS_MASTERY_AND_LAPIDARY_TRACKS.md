# Lapidary Extraction Quests, Draft Milestones & Intaglio Mastery Tracks

This document specifies the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
progression tracks added to
`crates/ef-quests-mastery-pass/src/lapidary_and_draft_tracks.rs`.

## 1. Track Inventory

- **Daily Lapidary Extraction Quests** (`default_lapidary_daily_quests`):
  extract secured mineral lots, facet gemstones at the bench, and finish an
  extraction run keeping the soulbound starter floor intact.
- **Weekly Lapidary Extraction Quests** (`default_lapidary_weekly_quests`):
  forge Reverse Pavilion / Essex Crystal carvings and survive severe storm
  encounters.
- **Commander Draft, Sealed & 4p Milestones**
  (`default_draft_and_pod_milestones`): 20-card / 2-pick Commander Draft,
  6-pack Commander Sealed, HSR Planar Cube Draft, 4-player Commander pod win,
  and casting both Partner commanders in one match.
- **Weather / Thunder Spectacle Achievements**
  (`default_spectacle_achievements`): lethal Commander lightning-flash +
  `343 m/s` thunder sync, severe rain victory (`>= 7_500` BPS), Essex Crystal
  Masterwork finisher, and `ReducedMotion` accessible spectacle completion.

## 2. Cosmetic-Only Permanent Intaglio Mastery Track

`default_intaglio_mastery_track` defines 20 levels (`INTAGLIO_XP_PER_LEVEL = 500`,
`MAX_INTAGLIO_MASTERY_LEVEL = 20`) whose invariants hold unconditionally:

- `competitive_power_bonus_bps == 0` across every tier and pass state (zero
  competitive pay-to-win bonus).
- `gates_starter_deck == false` across every tier and pass state.
- Permanent carving schematics (`design-front-signet-crest`,
  `design-reverse-pavilion-profile`, and the free level-20 capstone
  `design-essex-crystal-master`) are stored in an append-only `BTreeSet` with
  `is_permanent == true`.

## 3. Deterministic State Machine & Digest

`LapidaryDraftProgressionState` performs zero wall-clock, filesystem, or
network calls and computes a deterministic 64-bit FNV-1a digest
(`deterministic_digest()`) via `ef_core::digest::fnv1a_64`. All claims fail
closed on missing IDs, incomplete progress, locked levels, missing cosmetic
pass ownership, or duplicate claims.

## 4. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `lapidary_and_draft_tracks.rs`:

1. `verify_xp_monotonic_and_level_bounded`: proves `apply_xp_monotonic` never
   decreases XP and `mastery_level_for_xp` stays monotonic inside `1..=20`.
2. `verify_no_competitive_pay_to_win_bonus`: proves zero competitive bonus and
   zero starter-deck gating across every reward kind and pass state, and that
   learned-design rewards are always permanent.

## 5. Offline Verification Commands

```bash
cargo fmt -p ef-quests-mastery-pass -- --check
cargo clippy --offline -j 2 -p ef-quests-mastery-pass --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-quests-mastery-pass
cargo test --offline -j 2 -p ef-quests-mastery-pass
python3 scripts/check_wall.py
```
