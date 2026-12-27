# Commander Ante and Extraction Politics

Pure-ASCII design specification for the `ef-mtg-politics` Ante extraction escrow
engine (`crates/ef-mtg-politics/src/ante_extraction.rs`). The crate enforces
`#![forbid(unsafe_code)]` and compiles cleanly for `wasm32-unknown-unknown` with
zero new dependencies.

## 1. Core Guarantees

1. **Starter-Deck Lock (`StarterDeckProtection`)**
   - Any card flagged `starter_protected`, registered in a starter deck, or
     belonging to a protected `deck_id` can never be wagered, traded, dropped on
     failed extraction, forfeited on betrayal, or surrendered to an environmental
     toll.
   - Protection is sticky: `StarterDeckProtection` exposes zero unprotect,
     remove, or clear APIs.
   - Guarantees players are never stripped below a playable starter deck.

2. **Monotonic Learned Design Vault (`LearnedDesignVault`)**
   - Acquired gem and intaglio faceting designs (`FacetingDesignRecord`) are
     stored per seat in an append-only vault with zero remove, clear, drain, or
     overwrite APIs.
   - Re-learning an existing `FacetingDesignId` returns `false` and preserves the
     original record intact.
   - Defeat, failed extraction, and betrayal never lose learned designs.
   - Only unextracted raw gem lots (`RawGemLot { extracted: false }`) and
     explicitly pledged non-starter Ante cards are riskable during extraction
     runs.

3. **4-Player Commander Pod Escrow (`AnteEscrowSession`)**
   - Supports up to `MAX_POD_SEATS = 4` seats and reuses the canonical
     `WagerEnforcementMode` from `wagers.rs`:
     - `PlayerNegotiated`: peer-to-peer escrow (`0` BPS broker fee).
     - `NpcEnforced { broker_id, fee_bps }`: broker-enforced escrow with
       clamped basis-point fee (`0..=10_000`) routed to `broker_treasury_units`
       using widened `u128` integer arithmetic (`fee + net == original`).
     - `EnvironmentalEnforced { hazard_id, toll_label }`: allows single-seat
       pledges; hazard forfeitures route to `environmental_card_sink` and
       `environmental_gem_sink` with `beneficiary: None`.
   - Anti-bait-and-switch: changing any seat's pledged stake clears all other
     seats' `opted_in` flags.
   - Unanimous consent is required before `lock()` transitions `Open -> Locked`.
   - `settle_atomic` pre-validates outcomes before mutating state and executes
     single-shot (`AlreadySettled` on replay).

## 2. Politics and Redaction Integration

- **`deals.rs`**: `propose_hidden_deal` registers a `DealProposal` on
  `PoliticsBoard` and stores private side-deal terms in `hidden_deals`.
  `TreatyBreach` settlement calls `PoliticsBoard::report_breach`, reveals the
  deal terms, records a `BetrayalPenaltyEntry`, and increments `betrayal_scores`.
- **`wagers.rs`**: `build_binding_treaty_wager` projects current pod pledges into
  a `BindingTreatyWager` backed by `EscrowStakeRef`.
- **`goad.rs`**: `valid_targets_respecting_goad_and_truces` composes
  `GoadTracker::valid_attack_targets` with active `DealTerms::NoAttackUntilTurn`
  truces (falling back to goad-legal targets when only truce partners remain).
- **`monarch.rs` & `redaction.rs`**: `redact_for_seat` attaches optional
  `MonarchState`, `InitiativeState`, `GoadTracker`, and `redact_for_seat`
  `RedactedGameView` projections into `RedactedEscrowPodView`.
- **Hidden-Deal Redaction**: non-participants receive
  `RedactedHiddenDealView::Hidden { deal_id, enforcement_kind, referenced_item_count }`
  until the deal is revealed; opponent asset and pledge IDs are reduced to counts
  only.

## 3. Formal Verification (`#[cfg(kani)]`)

Three bounded zero-escape `#[cfg(kani)]` proofs are provided in
`ante_extraction.rs`:

1. `verify_starter_protected_ownership_invariant` -- proves every
   starter-protected card stays with its original owner and never transfers to a
   counterparty or sink across wager and settlement transitions.
2. `verify_learned_design_count_strictly_monotonic` -- proves learned design sets
   never shrink on defeat/extraction and strictly grow whenever a new design is
   acquired.
3. `verify_escrow_settlement_conservation` -- proves total non-destroyed card
   count and total raw gem units (across 4 seats, environmental sink, and broker
   treasury) are conserved identically across refund, winner-takes-pot,
   environmental toll, and treaty-breach outcomes for all `fee_bps` values.

## 4. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-mtg-politics -- --check
cargo clippy --offline -j 2 -p ef-mtg-politics --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-mtg-politics
cargo test --offline -j 2 -p ef-mtg-politics
python3 scripts/check_wall.py
```
