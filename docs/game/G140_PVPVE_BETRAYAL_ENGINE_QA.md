# G140.166 PvPvE Betrayal Engine QA

## Scope

Adds integration QA coverage in
`crates/ef-pvpve-betrayal-engine/tests/g140_pvpve_betrayal_engine_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **Unanimous ante gate & protected slot conservation** (`unanimous_ante_gate_and_protected_slot_conservation_hold`):
  - Exhaustively verifies `count_ante_opt_ins` and `check_unanimous_ante_gate` across all 16 opt-in bitmasks (`0b0000..=0b1111`).
  - Partial opt-ins fail closed with `NonUnanimousAnteOptIn`; out-of-range betrayer seats fail closed with `BetrayerOutOfRange`.
  - `StarterDeckProtected`, `BankedStashProtected`, and `LearnedDesignProtected` strictly block all looting attempts; only `RaidSatchelPending` transfers.
- **Terminal branches, loot conservation & starter immunity** (`betrayal_settlement_conserves_loot_and_preserves_starter_immunity`):
  - Covers `SurvivorsWin`, `ArchRaccoonWins`, and `BossWins` via `simulate_pvpve_raccoon_betrayal`, asserting economy conservation, 4-seat pods, and pure-ASCII cues.
  - Verifies `settle_pod_betrayal_escrow` preserves all starter cards, banked stash, and learned designs while applying `BETRAYAL_REPUTATION_PENALTY` solely to the betrayer.
- **Digest determinism & JSON round-trip** (`escrow_digest_determinism_sensitivity_and_json_roundtrip`):
  - Settlement digests are reproducible and sensitive to betrayer seat and ante flag changes.
  - Both `PodEscrowSettlementReceipt` and `PvPvEBatrayalReport` round-trip losslessly through pure-ASCII JSON.
