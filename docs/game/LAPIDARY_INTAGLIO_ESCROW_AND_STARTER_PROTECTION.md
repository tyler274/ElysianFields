# Lapidary Intaglio Unlock Ledger, Ante Escrow & Starter Protection

Module: `crates/ef-lapidary-extraction/src/intaglio_escrow_and_starter_protection.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean guards for starter-deck
permanence, bounded multi-party Ante escrow conservation, and append-only
intaglio/reverse-intaglio design unlocks.

## Guarantees

1. **Starter-Deck Non-Losability**: Reuses `CardProvenance::SoulboundStarter`
   to block wagering or forfeiting starter cards and preserves
   `playable_starter_decks >= 1`.
2. **Ante Escrow Conservation**: `lock_ante_escrow_pool` and
   `settle_ante_escrow_pool` enforce `2..=4` unique seats, reject double
   settlements and overflow, and verify exact `u128` balance conservation on
   winner payouts, ties, and aborts.
3. **Permanent Intaglio Unlock Ledger**: `RaiderIntaglioLedger` tracks
   `StandardIntaglio` and `ReverseIntaglio` unlocks (`0..64`) monotonically;
   failed extraction or betrayal forfeits only `backpack_materials`.

## Formal Proof Harnesses

- `proof_starter_protected_and_two_seat_escrow_conserved` (zero escapes)
- `proof_failed_extraction_preserves_all_intaglio_unlocks` (zero escapes)
