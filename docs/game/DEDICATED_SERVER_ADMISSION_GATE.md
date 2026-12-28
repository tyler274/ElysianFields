# Authoritative 4-Player Commander Admission Gate

Module: `crates/ef-commander-dedicated-server/src/admission_gate.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure-integer (zero floating-point math), zero `std::time`/`rand`/`HashMap`, and strictly ASCII. Zero new crate dependencies added.

## 1. Guarantees

1. **Rule-0 Banlist Hash Parity**: `compute_admission_banlist_hash` hashes sorted, trimmed, lowercased ban/unban lists via `ef_core::digest::fnv1a_64`. Any seat mismatch fails closed with `AdmissionGateError::BanlistHashMismatch`.
2. **`DecklistVisibility::Closed` Redaction**: reuses `ef_mtg_deckbuilder::DecklistVisibility` directly (zero duplicate visibility enum). Only `AdmissionViewerRole::HostValidator` and the owning `Seat(id)` receive `visible_decklist_cards`.
3. **Unanimous Ante Opt-In Consensus**: `resolve_ante_consensus` activates Ante only when `ante_requested == true`, all 4 seats opted in (`0b1111`), and zero seats declined or missed votes. `starter_decks_at_risk` and `learned_designs_at_risk` are unconditionally `0`.
4. **64-Slot Anti-Replay Sequence Window**: `AntiReplaySeqWindow` rejects sequence `0`, duplicates/replays, stale packets outside `MAX_SEQ_WINDOW` (`64`), and out-of-window forward jumps.

## 2. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `admission_gate.rs` (no assumption escapes):

1. `kani_admission_ante_and_visibility_fail_closed`
2. `kani_anti_replay_window_rejects_dup_stale_and_jump`
