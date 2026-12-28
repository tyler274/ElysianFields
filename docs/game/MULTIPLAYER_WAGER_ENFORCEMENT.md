# Multiplayer Wager Enforcement

## Overview

Module `crates/ef-mtg-politics/src/multiplayer_wager_enforcement.rs` adds
bounded, conserving multiplayer Ante escrow enforcement reusing
`ef_core::digest::fnv1a_64`, `crate::npc_escrow_and_consent_ledger::has_unanimous_consent`,
and `crate::wagers::WagerEnforcementKind`.

## Guarantees

1. **Hard Immunity**: Starter-deck cards (`is_starter_card = true`) and
   permanent learned GemCAD/Intaglio designs (`is_learned_design = true`) can
   never be wagered or forfeited.
2. **Unanimous Quorum**: Every participating seat (`>= 2` seats in `0..4`) must
   explicitly consent before an escrow deal can lock.
3. **Conservation & Enforcement Modes**:
   - `PlayerNegotiated` deducts zero broker fee.
   - `NpcEnforced` / `EnvironmentalEnforced` cap fees at `1_000` bps (`10%`)
     and strictly conserve `fee_units + payout_units == deposited_total`.
4. **Bounded Deterministic Ledger**: Capped at `MAX_WAGER_ESCROW_SLOTS = 32`
   with order-independent FNV-1a digest.
5. **Kani Proof Harnesses**:
   - `kani_starter_and_design_always_immune_and_quorum_unanimous` (zero assumption escapes).
   - `kani_settlement_strictly_conserves_deposited_total` (zero assumption escapes).
