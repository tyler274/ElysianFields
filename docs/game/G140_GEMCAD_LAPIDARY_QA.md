# `ef-lapidary-extraction` GemCAD Upgrade Scaling and Ante Escrow QA

Integration QA summary for `crates/ef-lapidary-extraction/tests/g140_gemcad_lapidary_qa_tests.rs`.

## Verified Invariants

- **Optical performance to card upgrade scaling**: runs `evaluate_cut_optics` via `bevy-gemcut-core` on Diamond vs Quartz (`PresetCut::RoundBrilliant`), confirming Diamond fire BPS exceeds Quartz fire BPS, and asserts monotonic `compute_ascendancy_score` scaling across `MaterialTier` (`Common`..`Relic`), `carat_bonus_bps` (`25`..`700` centi-carats), and optical quality tiers. Tournament normalization (`normalize_for_format(card, false)`) strictly zeroes competitive bonuses while preserving `shimmer_tier` and `grade`.
- **Permanent learned designs across extraction failure**: verifies `PlayerVault::learn_design` is append-only/idempotent, `handle_raid_wipe(RaidLossReason::RaccoonBetrayal)` drops only unsecured satchel lots while preserving safe-pocket minerals, learned designs, and soulbound starter cards, and `RaiderIntaglioLedger` preserves `unlocked_design_mask` and refuses tier downgrades on failed extraction.
- **Ante escrow settlement and unanimous consent**: confirms `AntePolicy::default().enabled == false`, rejects disabled/non-unanimous consent via `validate_ante_negotiation_consensus`, checks `compute_npc_escrow_split` exact conservation and `MAX_NPC_BROKER_FEE_BPS` cap, and verifies `lock_ante_escrow_pool` / `settle_ante_escrow_pool` conservation across `Winner`, `TieRefund`, and `AbortRefund` plus double-settlement rejection.
- **Unconditional starter-deck protection**: rejects staking `CardProvenance::SoulboundStarter`, enforces `remaining_decks >= 1`, confirms `can_forfeit_deck_pure` blocks starter or last-deck forfeitures, and rejects all five settlement operations on `SoulboundStarterCard` and `PermanentLearnedDesign`.
