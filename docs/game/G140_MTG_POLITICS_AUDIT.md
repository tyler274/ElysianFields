# G140 Deep Audit: `ef-mtg-politics`

## Scope
Deep code, logic, security, arithmetic, and clean-room audit of all 10 source files under `crates/ef-mtg-politics/src/`.

## Findings and Fixes

1. **`src/voting.rs`** (High - CR 701.38 deadlock):
   - `VoteSession::new` accepted duplicate `PlayerId` entries in `apnap_order`. After the first ballot, subsequent turns for the duplicated player failed with `DuplicateBallot` and other players failed with `OutOfTurnOrder`, deadlocking the session permanently. Added `BTreeSet` uniqueness validation returning `VoteError::DuplicateBallot` without altering the public error enum.

2. **`src/ante_extraction.rs`** (High - anti-bait-and-switch & double-penalty guard):
   - `AnteEscrowSession::add_seat` replaced an existing seat's inventory without clearing `opted_in_seats`, allowing pledged gem-lot quantities to be swapped after other seats opted in. Now clears `opted_in_seats` when overwriting an existing seat.
   - `validate_outcome` for `PodSettlementOutcome::ExtractionRun` did not reject duplicate outcome entries for the same seat, which could double-penalize `betrayal_scores` and `betrayal_ledger`. Added a `BTreeSet` uniqueness check returning `AnteExtractionError::InvalidParticipant` before mutating state.

3. **`src/monarch.rs`** (Low - clean-room ASCII):
   - Replaced two literal `U+2014` em-dashes in `InitiativeState::venture_into_undercity` doc comment with ASCII `-`.

## Proof & Clean-Room Verification
- Crate root enforces `#![forbid(unsafe_code)]`; all 10 `src/*.rs` files are strictly pure ASCII.
- All 7 unconditional zero-escape proof harnesses remain intact (3 in `ante_extraction.rs`, 2 in `multiplayer_wager_enforcement.rs`, 2 in `npc_escrow_and_consent_ledger.rs`).
- Reuses `ef_core::digest::fnv1a_64` in `multiplayer_wager_enforcement.rs` and `npc_escrow_and_consent_ledger.rs`.
- Added regression tests in `crates/ef-mtg-politics/tests/g140_mtg_politics_audit_tests.rs`.
