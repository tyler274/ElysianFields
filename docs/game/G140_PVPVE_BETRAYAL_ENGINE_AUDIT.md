# G140 PvPvE Betrayal Engine Audit

Audit and hardening pass on `crates/ef-pvpve-betrayal-engine/src/`:

- **Strict gold and shard pool conservation**: Replaced `saturating_mul`/`saturating_add` in `PvPvERaidSession::new` and `contribute_to_vault` (`raid.rs`) with checked arithmetic returning `RaidError::EconomyConservationViolation` on `u32` overflow, preventing silent gold destruction or pool drift.
- **Fail-closed secret token check**: Tightened `betrayal.rs::arm_betrayal_plan` to reject whitespace-only secret tokens (`token.trim().is_empty()`).
- **Verified invariants**: Confirmed zero non-ASCII bytes across all `src/*.rs` files, constant-time token comparison in `betrayal.rs`, unanimous 4-seat Ante opt-in gate, and zero-escape Kani harnesses protecting starter decks, banked stash, and learned GemCAD/Intaglio designs in `betrayal_escrow_safety.rs`.
