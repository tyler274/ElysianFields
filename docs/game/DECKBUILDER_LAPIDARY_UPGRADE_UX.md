# Deckbuilder Lapidary Gem Slotter & Intaglio Upgrade Preview

This document describes the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean
lapidary upgrade preview layer added in
`crates/ef-arena-deckbuilder-ui/src/lapidary_upgrade.rs`.

## 1. Cut Quality, Optical Metrics & Intaglio Tier Mapping

`OpticalMetricsBps` captures fixed-point lapidary bench readings in basis points
(`0..=10_000` BPS): `iso_bps`, `cos_bps`, `fire_bps`, `scintillation_bps`, and
`windowing_penalty_bps`. Its deterministic `composite_score_bps()` computes a
weighted score minus half the windowing penalty.

`resolve_intaglio_tier(quality, optics, has_master_intaglio_schematic)` maps:

| `GemCutQuality` | Extra Conditions | `IntaglioTier` |
| --- | --- | --- |
| `Raw` .. `Radiant` | Any | `None` (`STANDARD FACETED`) |
| `Prismatic` | Any | `FrontSignet` (`FRONT SIGNET INTAGLIO`) |
| `Flawless` | No schematic or below peak optics | `ReversePavilion` (`REVERSE PAVILION INTAGLIO`) |
| `Flawless` | Master schematic owned + `iso >= 9000`, `cos >= 9000`, `fire >= 8500`, `windowing_penalty <= 500` | `EssexCrystalMasterwork` (`ESSEX CRYSTAL MASTERWORK`) |

## 2. Strict Competitive vs Roguelike Separation

`FormatLegalityMode` guarantees slotted gems never corrupt sanctioned or
competitive Commander play:

- `CompetitiveStrict` (default): `compute_card_variant_bonus_bps` **always**
  returns `0` and marks every slot `cosmetic_only = true`.
- `RoguelikeExtraction`: maps `composite_score_bps()`, `GemCutQuality`, and
  `IntaglioTier` monotonically to a bounded card-variant bonus capped strictly
  at `MAX_ROGUELIKE_BONUS_BPS = 1_500` (`+15.00%`).

`build_deck_lapidary_summary` re-enforces the active `FormatLegalityMode` on
every slot so pre-computed roguelike bonuses cannot leak into competitive views.

## 3. Starter-Deck Lock Badges

`StarterDeckLockBadge` marks `CardProvenance::SoulboundStarter` cards with
`SOULBOUND STARTER` and blocks all destructive actions fail-closed:

- `DestructiveCardAction::AnteWager`
- `DestructiveCardAction::Salvage`
- `DestructiveCardAction::RaidDrop`
- `DestructiveCardAction::ReplaceWithUnsecured`

Cosmetic gem previewing remains permitted on starter cards without unlocking
them for wagering, loss, or destruction.

## 4. Learned-Design Picker vs Consumable Raw Materials

`LapidaryPickerView::from_inventory` cleanly splits:

- `permanent_designs`: append-only grimoire schematics forced `is_permanent = true`
  (surviving raid wipe, betrayal, and ante loss).
- `usable_materials`: `SecuredVault` lots with `quantity > 0`.
- `locked_materials`: unsecured `RaidSatchel` / `SafePocket` lots or empty lots.

`DeckCardUpgradeSlot::build_validated` fails closed with typed
`LapidaryUpgradeError` variants on unlearned designs, unsecured materials,
depleted lots, missing Master Intaglio Schematics, or sub-tolerance Essex optics.

## 5. Live Deck Summary Integration

`build_deck_lapidary_summary(state, raw_slots, legality_mode, legal_starter_deck_count)`
joins live deck analytics from `DeckbuilderState::view()` with lapidary slot
previews:

- `mana_curve: [u32; 8]` and `avg_mv_x100`
- `color_pips: ColorPipCounts` and `commander_identity: ColorIdentity`
- `banlist_badges: BanlistBadgeSummary` (banned, house-banned, restricted,
  Rule-0 allowed, color-identity violations, overall `BadgeTone`)
- Aggregate slotted count, Essex masterworks, locked starter count, starter
  floor health, total bonus BPS, and peak single-card bonus BPS.

## 6. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `lapidary_upgrade.rs`:

1. `verify_roguelike_bonus_bounded_and_competitive_zero`: proves `0` bonus under
   `CompetitiveStrict`, strict `<= MAX_ROGUELIKE_BONUS_BPS` bound under
   `RoguelikeExtraction`, and monotonicity in `optical_score_bps`.
2. `verify_soulbound_starter_lock_fail_closed`: proves `SoulboundStarter` cards
   remain locked and reject every `DestructiveCardAction`.

## 7. Offline Verification Commands

```bash
cargo fmt -p ef-arena-deckbuilder-ui -- --check
cargo clippy --offline -j 2 -p ef-arena-deckbuilder-ui --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-deckbuilder-ui
cargo test --offline -j 2 -p ef-arena-deckbuilder-ui
python3 scripts/check_wall.py
```
