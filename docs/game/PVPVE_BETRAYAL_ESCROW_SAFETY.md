# PvPvE Betrayal Escrow Safety

Pure-Rust, zero-unsafe, `wasm32`-clean settlement gate in
`crates/ef-pvpve-betrayal-engine/src/betrayal_escrow_safety.rs` for 4-seat
PvPvE raids with betrayal and extraction rules.

## Guarantees

1. **Asset Isolation**: Only `EscrowSlotClass::RaidSatchelPending` loot may be
   lost or looted on failed extraction or betrayal. The following protected
   slots are strictly unloseable and block loot attempts completely:
   - `StarterDeckProtected` (soulbound starter decks)
   - `BankedStashProtected` (already-banked stash reserves)
   - `LearnedDesignProtected` (append-only permanent GemCAD/Intaglio designs)
2. **Unanimous Ante Opt-In Gate**: Requesting Ante wagering fails closed with
   `EscrowSettlementError::NonUnanimousAnteOptIn` unless all 4 seats opt in.
3. **Reputation Breach Penalty**: Betrayer outcomes deduct
   `BETRAYAL_REPUTATION_PENALTY` (`250`) with saturating subtraction at `0`.
4. **Deterministic Settlement Digest**: Seals each receipt via the existing
   `crate::betrayal::derive_secret_token` helper with zero duplicate local hash
   implementations.

## Verification

- `cargo fmt -p ef-pvpve-betrayal-engine -- --check`
- `cargo clippy --offline -j 2 -p ef-pvpve-betrayal-engine --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-pvpve-betrayal-engine`
- `cargo test --offline -j 2 -p ef-pvpve-betrayal-engine`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses verify that betrayal or
failed extraction never reduces protected assets and that protected slots can
never be looted.
