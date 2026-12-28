# Lapidary Ante Escrow, Starter Safety, and Ledger Conservation

## Overview

Module `crates/ef-lapidary-extraction/src/escrow_conservation_guards.rs`
adds pure-integer, `wasm32`-clean verification guards complementing `ante.rs`
and `formal_proofs.rs`:

1. **Ante Negotiation & NPC-Escrow Enforcement**
   - `validate_ante_negotiation_consensus` enforces enabled policy, unique seat
     IDs, minimum 2 seats, unanimous opt-in, non-zero matching terms hashes, and
     non-zero matching seat signatures.
   - `compute_npc_escrow_split` caps broker fees at `MAX_NPC_BROKER_FEE_BPS`
     (`1_000` bps) and preserves `broker_fee + winner_payout == gross_pool`.
2. **Starter-Deck Unloseability & Permanent Learned Designs**
   - `is_asset_operation_permitted` unconditionally rejects all operations
     against `SoulboundStarterCard` and `PermanentLearnedDesign`.
   - `assert_starter_and_design_permanence` ensures starter count stays `>= 1`
     and non-decreasing, and zero learned-design bits are cleared.
3. **Material Extraction Raid Ledger Conservation (`RaidMaterialLedger`)**
   - Enforces `banked + pending + forfeited == initial + gathered` using `u128`
     intermediate sums across checked `record_gather`, `bank_pending`, and
     `forfeit_pending` transitions.
4. **Kani Proof Harnesses**
   - `kani_protected_assets_never_transferable_or_wagerable` (zero assumption escapes).
   - `kani_raid_ledger_transitions_preserve_conservation` (zero assumption escapes).
