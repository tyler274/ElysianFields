# NPC/Env Escrow Deals, Breach Reputation & Ante Consent Ledger

Module: `crates/ef-mtg-politics/src/npc_escrow_and_consent_ledger.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer (zero floating-point math), and strictly ASCII. Zero new crate dependencies added.

## 1. Escrow Modes

`DealEscrowMode` supports all three political enforcement authorities (mapping cleanly to `WagerEnforcementKind`):
- `DirectPlayer` (`0` bps broker fee, `+0` bps breach penalty modifier)
- `NpcEnforced` (`500` bps broker fee, `+250` bps breach penalty modifier)
- `EnvironmentEnforced` (`250` bps broker fee, `+500` bps breach penalty modifier)

## 2. Unanimous Consent & Protected Asset Gates

- `can_enter_escrow(asset_class)` unconditionally rejects `StakeAssetClass::StarterDeckProtected` and `StakeAssetClass::LearnedGemDesignPermanent`.
- `has_unanimous_consent(party_mask, consented_mask)` requires a non-empty 4-bit pod party mask with every party bit consented.
- `NpcEscrowConsentLedger::lock_deal` fails closed unless both asset safety and unanimous consent hold.

## 3. Breach Reputation & Deterministic Digest

- Each seat begins at `MAX_REPUTATION_BPS` (`10_000`).
- Honored deals increment `deals_honored` and gently restore reputation up to `10_000`.
- Breached deals increment `deals_breached`, apply `penalty_bps + mode_bonus` clamped to `[0, 10_000]`, and increase the seat's `escrow_surcharge_bps`.
- `ledger_digest_64()` seals the ledger using a deterministic 64-bit stream digest (`compute_ledger_digest_64`).

## 4. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `npc_escrow_and_consent_ledger.rs` (no assumption escapes):

1. `kani_no_ante_lock_without_unanimous_consent`: proves `can_lock_ante_wager` returns `false` whenever `party_mask` (masked to 4 seats) is empty or lacks any party's explicit consent.
2. `kani_starter_decks_never_enter_escrow`: proves `StarterDeckProtected` and `LearnedGemDesignPermanent` never enter escrow or lock under any consent mask.
